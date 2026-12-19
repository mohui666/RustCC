#[path = "independent/optimization.rs"]
mod optimization;
#[path = "independent/translation.rs"]
mod translation;
use rustcc::{Target, analyze, compile};
use std::{fs, process::Command};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const CASES: [(&str, &str, i32); 8] = [
    (include_str!("values.c"), "values OK\nsecond\nfirst\n", 0),
    (
        include_str!("runtime.c"),
        if cfg!(windows) {
            "shell-ok\r\nISO runtime OK\n"
        } else {
            "shell-ok\nISO runtime OK\n"
        },
        0,
    ),
    (include_str!("symbols.c"), "140 functions linked\n", 0),
    (
        include_str!("../examples/hello.c"),
        "Hello from RustCC! fib(20) = 6765\n",
        0,
    ),
    (include_str!("../examples/sort.c"), "0 1 2 3 4 5 6 7\n", 0),
    (
        include_str!("../examples/sieve.c"),
        "Primes below 1000: count=168 sum=76127\n",
        0,
    ),
    (
        include_str!("ops.c"),
        "30 6 -4 -3 -2147483648 -1 1 A %\nOK\n",
        37,
    ),
    (
        r#"#include <stdlib.h>
int main(void){
#ifdef _WIN32
    return system("exit /b 7")!=7;
#else
    return system("exit 7")!=7*256;
#endif
}"#,
        "",
        0,
    ),
];

#[test]
fn consuming_and_reusable_images_agree() -> Result {
    let source = include_str!("symbols.c");
    for target in [Target::RustLinux, Target::DEFAULT] {
        let mut program = rustcc::analyze_for_target(source, target)
            .map_err(|e| e.render("symbols.c", source))?;
        program.optimize_size_and_calls();
        let expected = program.executable(target).map_err(|e| e.message)?;
        let actual = program.into_executable(target).map_err(|e| e.message)?;
        assert!(
            expected == actual,
            "encoder changed the image for {target:?}"
        );
    }
    Ok(())
}

#[test]
fn compare_vm_and_machine_code() -> Result {
    for (src, expected, status) in CASES {
        let mut program = analyze(src).map_err(|e| e.render("test.c", src))?;
        for level in 0..=2 {
            if level == 2 {
                program.optimize_size_and_calls();
            } else if level == 1 {
                program.optimize();
            }
            let (exit, output) = program.run().map_err(|e| e.render("test.c", src))?;
            assert_eq!(exit, status);
            assert_eq!(output, expected.as_bytes());
            let elf = program.executable(Target::Linux).map_err(|e| e.message)?;
            assert_eq!(&elf[..7], b"\x7fELF\x02\x01\x01");
            assert_eq!(
                elf,
                program.executable(Target::Linux).map_err(|e| e.message)?
            );
            if Target::NATIVE.is_some() {
                let image = program.executable(Target::DEFAULT).map_err(|e| e.message)?;
                let actual = run_native("native", &image, &[])?;
                assert_eq!(actual.status.code(), Some(status));
                assert_eq!(actual.stdout, output);
            }
        }
    }
    Ok(())
}
#[cfg(unix)]
#[test]
fn native_system_inherits_environment() -> Result {
    let src = r#"#include <stdlib.h>
int main(void){return system("test \"$RCC_SHELL_TEST\" = ok") != 0;}"#;
    if let Some(target) = Target::NATIVE {
        let image = compile(src, target).map_err(|e| e.render("shell.c", src))?;
        assert!(run_native("env", &image, &[])?.status.success());
    }
    Ok(())
}

#[test]
fn interpreter_clock_has_per_run_epoch_and_propagates_failure() -> Result {
    use std::sync::atomic::{AtomicI64, Ordering};
    static T: AtomicI64 = AtomicI64::new(7_000_000);
    let src = "#include <time.h>\nint main(void){clock_t a=clock(); if(a==-1)return 7; clock_t b=clock();return a!=120||b!=240;}";
    let program = analyze(src).map_err(|e| e.render("clock.c", src))?;
    let argv = [String::from("clock")];
    for _ in 0..2 {
        let exit = program
            .run_interactive_with_clock(&argv, || T.fetch_add(120, Ordering::Relaxed))
            .map_err(|e| e.message)?;
        assert_eq!(exit, 0);
    }
    let exit = program
        .run_interactive_with_clock(&argv, || -1)
        .map_err(|e| e.message)?;
    assert_eq!(exit, 7);
    Ok(())
}

#[test]
fn reject_invalid_sources() {
    for src in [
        "int main(void){break;}",
        "int main(){int x,x;return x;}",
        "int main(){ int *p; p=5;return 0;}",
        "int f(int n){return n;}int main(){return f();}",
        "int main(){return unknown();}",
        "int main(){return 2=5;}",
        "int main(){int a[0];return 1;}",
        "int main(){printf(\"%d\");}",
        "#include <missing.h>\nint main(){return 0;}",
        "int main(){return 0;} /*",
        "int main(){return 1.5 & 3;}",
        "int main(){return u8'中';}",
        "int main(){ return 0;",
    ] {
        assert!(analyze(src).is_err(), "accepted {src}");
    }
    let prefix = "!".repeat(500);
    assert!(analyze(&format!("int main(){{return {prefix};}}")).is_err());
    let deep = format!("int main(){{return {prefix}1;}}");
    assert_eq!(analyze(&deep).unwrap().run().unwrap().0, 1);
}
#[test]
fn driver_needs_no_external_tools() -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-cli-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let input = dir.join("in.c");
    let out = dir.join("out");
    fs::write(&input, CASES[4].0)?;
    let rcc = || {
        let mut cmd = Command::new(
            std::env::var_os("RUSTCC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_rcc").into()),
        );
        cmd.env_clear().env("PATH", "/no-tools").arg(&input);
        cmd
    };
    assert!(rcc().arg("-o").arg(&out).status()?.success());
    let original = fs::read(&out)?;
    assert_eq!(
        original,
        compile(CASES[4].0, Target::DEFAULT).map_err(|e| e.message)?
    );
    assert!(rcc().args(["-O2", "-o"]).arg(&out).status()?.success());
    assert_eq!(fs::read(&out)?, original);
    assert!(!rcc().arg("-o").arg(&input).output()?.status.success());
    assert_eq!(fs::read_to_string(&input)?, CASES[4].0);
    fs::write(&input, include_str!("error.c"))?;
    let failed = rcc().arg("-o").arg(&out).output()?;
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("in.c:2:12: error:"));
    assert_eq!(fs::read(&out)?, original);
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn separate_compilation_and_linking() -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-link-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let rcc = |args: &[&str]| {
        Command::new(
            std::env::var_os("RUSTCC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_rcc").into()),
        )
        .args(args)
        .current_dir(&dir)
        .env_clear()
        .env("PATH", "/no-tools")
        .env("SOURCE_DATE_EPOCH", "0")
        .output()
    };
    fs::write(
        dir.join("common.h"),
        "extern int value;\nint sum(int,int);\nfloat invert(float);\n",
    )?;
    fs::write(
        dir.join("main.c"),
        r#"#include <common.h>
#define NUM 4\
2
#include <stdio.h>
#include <stdlib.h>
static int local=8;
int main(int argc,char **argv) {
    union {unsigned u;float value;} bits;
    bits.u=0x7f812345U;
    bits.value=invert(bits.value);
    if(bits.u!=0xff812345U || invert(2.25f)!=-2.25f)return 1;
    if(sum(1,4)!=8)return 2;
    printf("%s %s %d %d %s\n",__DATE__,__TIME__,sum(NUM,DELTA)+value+local,argc,argv[1]);
    return 0;
}"#,
    )?;
    fs::write(
        dir.join("lib.c"),
        "float invert(float x){return -x;}int value=5;static int local=3;int sum(int a,int b) {int x=a;for(int i=0;i<b;i++)x++;return x+local;} int only_here(void){return sum(98,1);}\n",
    )?;
    let expected = b"Jan  1 1970 00:00:00 60 2 hello\n";
    let vm = rcc(&[
        "--run",
        "-O2",
        "-I.",
        "-DDELTA=2",
        "main.c",
        "lib.c",
        "--",
        "hello",
    ])?;
    assert_eq!(
        vm.stdout,
        expected,
        "{}",
        String::from_utf8_lossy(&vm.stderr)
    );
    for (flag, file) in [("-E", "main.i"), ("-S", "main.s"), ("-c", "main.o")] {
        let out = rcc(&[flag, "-I", ".", "-DDELTA=2", "main.c", "-o", file])?;
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(fs::metadata(dir.join(file))?.len() > 0);
    }
    let obj = fs::read(dir.join("main.o"))?;
    assert!(obj.len() > 64);
    assert!(rcc(&["-c", "lib.c"])?.status.success());
    // The literal pair in the library is not representative of other units.
    let lib = fs::read(dir.join("lib.o"))?;
    assert!(rcc(&["-O2", "-c", "lib.c"])?.status.success());
    assert_eq!(fs::read(dir.join("lib.o"))?, lib);
    fs::remove_file(dir.join("main.c"))?;
    assert!(!rcc(&["main.o"])?.status.success());
    assert!(
        !rcc(&["main.o", "lib.o", "--target", "rustlinux"])?
            .status
            .success()
    );
    for extra in ["lib.o", "lib.c"] {
        let linked = rcc(&["main.o", extra])?;
        assert!(
            linked.status.success(),
            "{}",
            String::from_utf8_lossy(&linked.stderr)
        );
        if Target::NATIVE.is_some() {
            let out = Command::new(dir.join(Target::DEFAULT.executable_name()))
                .arg("hello")
                .output()?;
            assert!(out.status.success());
            assert_eq!(out.stdout, expected);
        }
    }
    fs::write(dir.join("bad.o"), &obj[..64])?;
    assert!(!rcc(&["bad.o"])?.status.success());
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn large_static_storage_stays_virtual() -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-bss-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let compiler =
        std::env::var_os("RUSTCC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_rcc").into());
    let run = |args: &[&str]| {
        Command::new(&compiler)
            .current_dir(&dir)
            .args(args)
            .env_clear()
            .env("PATH", "/no-tools")
            .output()
    };
    fs::write(
        dir.join("a.c"),
        format!(
            "alignas(4096) unsigned char buffer[201326592]={{[47000000]=19}};int n=42;
        alignas(4096) unsigned short table[]={{{}}};unsigned short *p=table+1023;",
            (0..2048)
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(",")
        ),
    )?;
    fs::write(
        dir.join("b.c"),
        r#"extern unsigned char buffer[];extern int n;static alignas(256) int v[8192];
        extern unsigned short table[], *p;
        int main(){ if (buffer[47000000]!=19 || buffer[201326591] || v[8191] || (unsigned long)buffer%4096 || (unsigned long)v%256) return 1;
        if((unsigned long)table%4096||p!=table+1023||*p!=1023||table[2047]!=2047)return 2;
        table[1023]=42; if(*p!=42)return 3;
        buffer[201326591]=n;v[8191]=buffer[201326591];return v[8191]-42;}"#,
    )?;
    for args in [
        &["-c", "a.c"][..],
        &["-c", "b.c"],
        &["b.o", "a.o", "-o", "linked.exe"],
        &["a.c", "b.c", "-o", "direct.exe"],
        &["--run", "a.c", "b.c"],
    ] {
        let out = run(args)?;
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    for file in ["a.o", "b.o", "linked.exe", "direct.exe"] {
        assert!(
            fs::metadata(dir.join(file))?.len() < 65536,
            "file padded with zeros: {file}"
        );
    }
    if Target::NATIVE.is_some() {
        for file in ["linked.exe", "direct.exe"] {
            assert!(Command::new(dir.join(file)).status()?.success());
        }
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn vm_sparse_files_and_independent_mappings() {
    let p = analyze(
        r#"#include <stdlib.h>
#include <stdio.h>
#include <string.h>
int main(void){
    size_t n=134217744;
    char *a=malloc(n),*b=malloc(200000);
    if(!a||!b)return 1;
    strcpy(a+n-4,"abc");memcpy(b,a+n-4,4);free(a);
    if(strcmp(b,"abc"))return 2;
    free(b);
    FILE *f=fopen("sparse","w+b");
    if(!f||fseek(f,5000000000L,SEEK_SET)||fputc(7,f)!=7||ftell(f)!=5000000001L)return 3;
    if(rename("sparse","moved")||remove("moved"))return 4;
    if(fseek(f,-2,SEEK_END)||fgetc(f)||fgetc(f)!=7)return 5;
    return fclose(f);
}"#,
    )
    .unwrap();
    assert_eq!(p.run().unwrap().0, 0);
}

#[test]
fn attribute_diagnostics() -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-attributes-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let compiler =
        std::env::var_os("RUSTCC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_rcc").into());
    fs::write(
        dir.join("old.c"),
        r#"[[deprecated("use new")]] int old(){return 2;}
[[nodiscard("check status")]] int check(){return 1;}
int main(){(void)check();check();return old()-2;}
"#,
    )?;
    for flags in [
        &[][..],
        &["-fsyntax-only"],
        &["-c"],
        &["-S"],
        &["--run", "-O2"],
    ] {
        let out = Command::new(&compiler)
            .current_dir(&dir)
            .args(flags)
            .arg("old.c")
            .env_clear()
            .env("PATH", "/no-tools")
            .output()?;
        let msg = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success()
                && msg.matches("warning:").count() == 2
                && msg.contains(
                    "old.c:3:26: warning: discarded result of nodiscard call: check status"
                )
                && msg.contains("old.c:3:41: warning: 'old' is deprecated: use new"),
            "{flags:?} {msg}"
        );
    }
    fs::write(dir.join("first.c"), "[[nodiscard]] int f(void){return 0;}")?;
    fs::write(
        dir.join("second.c"),
        "int f(void);int main(){f();return 0;}",
    )?;
    let out = Command::new(&compiler)
        .current_dir(&dir)
        .args(["--run", "first.c", "second.c"])
        .output()?;
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn diagnostics_preserve_outputs() -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-diagnostics-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let compiler =
        std::env::var_os("RUSTCC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_rcc").into());
    fs::write(dir.join("previous"), b"old")?;
    for source in [
        "int strlen(int);int main(void){return 0;}",
        "int f(int);long f(int);int main(void){return 0;}",
        "int f(char *);int f(int);int main(void){return 0;}",
        "#define F(...)\nint main(void){return missing;}",
        "#define F(a,...,b) a\nint main(void){return 0;}",
        "#define F(a,a) a\nint main(void){return 0;}",
        "int main(void){long long long x;return 0;}",
        "int main(void){unsigned float x;return 0;}",
    ] {
        fs::write(dir.join("case.c"), source)?;
        for flags in [&[][..], &["-c"], &["-S"], &["-pedantic-errors", "-std=c23"]] {
            let out = Command::new(&compiler)
                .current_dir(&dir)
                .args(flags)
                .args(["case.c", "-o", "previous"])
                .env_clear()
                .env("PATH", "/no-tools")
                .output()?;
            let diagnostic = String::from_utf8_lossy(&out.stderr);
            assert!(
                !out.status.success() && diagnostic.contains("error:"),
                "{source} {flags:?} {diagnostic}"
            );
            assert_eq!(fs::read(dir.join("previous"))?, b"old");
        }
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn format_selection_and_segment_layout() -> Result {
    let simple = r#"#include <stdio.h>
    int main(){return printf("%i %s %% %d %lu %llX %c %b %o", -1, "ok", -42, 7UL, 31ULL, 'x', 3u, 10u) != 24;}"#;
    let mixed = r#"#include <stdio.h>
    int main(){int (*p)(const char *,...) = printf; printf("%s", "m");return p("%.2f", 3.5)!=4;}"#;
    let escaped = r#"#include <stdio.h>
    int main(){printf("\045.1f", 3.5);return 0;}"#;
    let mut sizes = Vec::new();
    for (source, expected) in [
        (simple, "-1 ok % -42 7 1F x 11 12"),
        (mixed, "m3.50"),
        (escaped, "3.5"),
    ] {
        let mut program = analyze(source).map_err(|e| e.render("format.c", source))?;
        program.optimize_size_and_calls();
        let (exit, bytes) = program.run().map_err(|e| e.message)?;
        assert_eq!(bytes, expected.as_bytes());
        assert_eq!(exit, 0);
        let elf = program.executable(Target::Linux).map_err(|e| e.message)?;
        let field = |i: usize| u64::from_le_bytes(elf[i..i + 8].try_into().unwrap());
        let page = field(168);
        assert_eq!(field(128) % page, field(136) % page);
        assert!((field(80) + field(104)).next_multiple_of(page) <= field(136) / page * page);
        assert_eq!(elf[68], 5);
        assert_eq!(elf[124], 6);
        sizes.push(elf.len());
    }
    assert!(sizes[0] < sizes[1] && sizes[0] < sizes[2]);
    Ok(())
}

// Compare exact cancellation, large exponent gaps, gradual underflow and
// overflow against the host's single-rounding operation, bit for bit.
#[test]
fn fused_oracle() -> Result {
    use std::fmt::Write;
    let mut state = 0xa5b3c9fde1452371u64;
    let mut bits = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        if state & 0x7ff0000000000000 == 0x7ff0000000000000 {
            state ^ (1 << 52)
        } else {
            state
        }
    };
    let mut c = String::from(
        "#include <math.h>\nunion D {double x;unsigned long u;};\nunsigned long v[][4]={\n",
    );
    for i in 0..64 {
        let a = f64::from_bits(bits());
        let b = f64::from_bits(bits());
        let p = a * b;
        let z = if i % 2 == 0 && p.is_finite() {
            -p
        } else {
            f64::from_bits(bits())
        };
        // A nonzero exact product rounded to zero keeps its sign when
        // adding zero. Some software mul_add implementations lose it.
        let expected = if z == 0. && p == 0. && a != 0. && b != 0. {
            (a.to_bits() ^ b.to_bits()) & (1 << 63)
        } else {
            a.mul_add(b, z).to_bits()
        };
        writeln!(
            c,
            "{{{}UL,{}UL,{}UL,{}UL}},",
            a.to_bits(),
            b.to_bits(),
            z.to_bits(),
            expected
        )?;
    }
    c.push_str("};int main(void){union D a,b,c,r;for(int i=0;i<64;i++){a.u=v[i][0];b.u=v[i][1];c.u=v[i][2];r.x=fma(a.x,b.x,c.x);if(r.u!=v[i][3])return i+1;}return 0;}");
    let mut program = analyze(&c).map_err(|e| e.render("fma.c", &c))?;
    program.optimize_size_and_calls();
    let exit = program.run().map_err(|e| e.message)?.0;
    assert_eq!(exit, 0, "first mismatch in vector {exit}");
    Ok(())
}

#[test]
fn literals_in_alignment_padding() -> Result {
    let mut expected = 1u32;
    for _ in 0..1000 {
        expected ^= expected << 13;
        expected ^= expected >> 17;
        expected ^= expected << 5;
    }
    let source = format!(
        "alignas(4096) int guard; int main(int argc,char **argv){{
        unsigned x=argc;for(unsigned i=0;i<1000;++i){{x^=x<<13;x^=x>>17;x^=x<<5;}}
        return x!={expected}u||guard;
    }}"
    );
    let mut program = analyze(&source).map_err(|e| e.message)?;
    program.optimize_size_and_calls();
    assert_eq!(program.run().map_err(|e| e.message)?.0, 0);
    Ok(())
}

#[test]
fn discard_unreachable_code_and_keep_callbacks() -> Result {
    let baseline = compile("int main(){return 0;}", Target::Linux).map_err(|e| e.message)?;
    let with_dead = compile(
        "int unused(int x){return x?x*unused(x-1):1;}
        int main(){if(0)return unused(3);return 0;}",
        Target::Linux,
    )
    .map_err(|e| e.message)?;
    assert_eq!(baseline, with_dead);
    let source = "static int f(int i){return i-4;} int (*callback)(int)=f;
        int main(int argc,char **argv){int n=argc+3;goto start;again:return callback(n);start:goto again;}";
    let mut program = analyze(source).map_err(|e| e.message)?;
    program.optimize_size_and_calls();
    // Alignment padding can hide a retained function. Exercise the callback
    // with different run-time arguments in the same executable.
    let native = Target::NATIVE
        .map(|target| program.executable(target))
        .transpose()
        .map_err(|e| e.message)?;
    for args in [&[][..], &["extra", "arguments"][..]] {
        let argv = std::iter::once("callback")
            .chain(args.iter().copied())
            .map(String::from)
            .collect::<Vec<_>>();
        let expected = args.len() as i32;
        assert_eq!(
            program.run_with_args(&argv).map_err(|e| e.message)?.0,
            expected
        );
        if let Some(image) = &native {
            let out = run_native("callback", image, args)?;
            assert_eq!(out.status.code(), Some(expected));
        }
    }
    Ok(())
}

#[test]
fn static_relocations_and_overrides() -> Result {
    cross_unit_test(
        "initialized",
        r#"int next(int n){return n+1;}
        int z=12;
        struct Entry { int x; int *ref; int (*op)(int); unsigned char key[6]; };
        struct Entry items[]={{5,&z,next,"first"},{-12,&z,next,"last"}};
        struct Entry overwrite={.x=1,.ref=&z,.op=next,.ref=nullptr,.x=3};"#,
        r#"extern int z;
        struct Entry { int x; int *ref; int (*op)(int); unsigned char key[6]; };
        extern struct Entry items[],overwrite;
        int main(){
            if(overwrite.ref || overwrite.op(overwrite.x)!=4)return 1;
            if(items[1].x!=-12||items[0].x!=5||items[1].key[2]!='s'||items[0].key[4]!='t')return 2;
            *items[1].ref=items[0].op(z);
            return z!=13||items[0].ref!=&z;
        }"#,
    )
}

fn cross_unit_test(tag: &str, a: &str, b: &str) -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-{tag}-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let compiler =
        std::env::var_os("RUSTCC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_rcc").into());
    fs::write(dir.join("a.c"), a)?;
    fs::write(dir.join("b.c"), b)?;
    for args in [
        &["--run", "a.c", "b.c"][..],
        &["-O2", "-c", "a.c"],
        &["-c", "b.c"],
        &["a.o", "b.o", "-o", "linked.exe"],
        &["-O2", "a.c", "b.c", "-o", "whole.exe"],
        &["--target", "rustlinux", "-c", "a.c", "-o", "guest.o"],
        &["--target", "rustlinux", "guest.o", "b.c", "-o", "guest"],
    ] {
        let result = Command::new(&compiler)
            .current_dir(&dir)
            .env_clear()
            .env("PATH", "/no-tools")
            .args(args)
            .output()?;
        assert!(
            result.status.success(),
            "{args:?} {:?} {}",
            result.status.code(),
            String::from_utf8_lossy(&result.stderr)
        );
    }
    if Target::NATIVE.is_some() {
        for file in ["whole.exe", "linked.exe"] {
            let status = Command::new(dir.join(file)).status()?;
            assert!(status.success(), "{file} {status}");
        }
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn allocation_and_fragmentation() -> Result {
    let source = include_str!("allocator.c");
    let mut p = analyze(source).map_err(|e| e.render("allocator.c", source))?;
    for level in [0, 2] {
        if level == 2 {
            p.optimize_size_and_calls();
        }
        assert_eq!(
            p.run().map_err(|e| e.message)?,
            (0, b"heap pass\n".to_vec())
        );
        if Target::NATIVE.is_some() {
            let elf = p.executable(Target::DEFAULT).map_err(|e| e.message)?;
            let out = run_native("allocator", &elf, &["full"])?;
            assert_eq!(out.status.code(), Some(0), "{out:?}");
            assert_eq!(out.stdout, b"heap pass\n");
        }
    }
    Ok(())
}

#[test]
fn external_inline_linkage() -> Result {
    let a = r#"
        inline int increment(int a) {return a+1;}
        int (*address(void))(int){return increment;}
        int use_it(void) {return increment(6);}
    "#;
    let b = r#"
        int increment(int a){return a+1;}
        int (*address(void))(int);
        int use_it(void);
        int main(void){return address()!=increment || use_it()!=7 || increment(8)!=9;}
    "#;
    cross_unit_test("inline-first", a, b)?;
    cross_unit_test("inline-last", b, a)?;
    cross_unit_test(
        "inline-export",
        a,
        &b.replace("int increment(int a)", "extern inline int increment(int a)"),
    )
}

#[test]
fn composite_types_follow_visible_declarations() -> Result {
    let definition = "int a[3]={2,4,6};int sum(int (*x)[3]){return (*x)[0]+(*x)[1]+(*x)[2];}";
    let caller = "extern int a[];int sum(int (*)[]);int main(){return sum(&a)!=12;}";
    cross_unit_test("bound-first", definition, caller)?;
    cross_unit_test("bound-last", caller, definition)?;
    // Like the value and tag pair in Lua, a declaration from a shared
    // header may be followed by the definition in the second unit.
    let header = "typedef union{int n;} Value;struct V{Value data;};extern const struct V v;";
    let body = format!("{header} const struct V v={{{{42}}}};int main(){{return v.data.n-42;}}");
    cross_unit_test("anonymous-first", header, &body)?;
    cross_unit_test("anonymous-last", &body, header)?;
    for (first, second) in [
        (definition, "extern int a[];int main(){return sizeof a;}"),
        (
            definition,
            "int sum(int (*)[]);int main(){extern int a[];return sizeof a;}",
        ),
        (
            "int (*array(void))[3]{return 0;}",
            "int (*array(void))[];int main(){return sizeof *array();}",
        ),
    ] {
        let mut units = Vec::new();
        for source in [first, second] {
            let mut pp = rustcc::Preprocessor::new().map_err(|e| e.message)?;
            units.push(pp.process(source, "bound.c").map_err(|e| e.message)?);
        }
        let err = rustcc::build_units(units, false)
            .err()
            .ok_or("array bound leaked to another unit")?;
        assert!(err.message.contains("sizeof incomplete type"), "{err:?}");
    }
    Ok(())
}

#[test]
fn compatible_tags_across_units() -> Result {
    cross_unit_test("tags",
        "enum E{A,B};union U{int v;long n;};typedef struct{int a;} T;struct S{struct S *p;T x;};
         int f(struct S *s,union U u,enum E e){return s->p->x.a+u.v+e;}",
        "enum E{B=1,A=0};union U{long n;int v;};typedef struct{int a;} T;struct S{struct S *p;T x;};
         int f(struct S*,union U,enum E);
         int main(){struct S s={};s.p=&s;s.x.a=36;union U u={.v=5};return f(&s,u,B)-42;}"
    )
}

#[test]
fn atomic_record_linkage() -> Result {
    let types = "#include <stdatomic.h>\nstruct S{long n,total;};\n";
    cross_unit_test(
        "records",
        &format!(
            "{}{}",
            types,
            "_Atomic(struct S) data={1,7};atomic_uint visits;
        long check(){struct S v=atomic_load(&data);return visits==2&&v.n==3&&v.total==21;}"
        ),
        &format!(
            "{}{}",
            types,
            "extern _Atomic(struct S) data;extern atomic_uint visits;long check();
        int main(){for(int i=0;i<2;i++){struct S v=data,w={v.n+1,v.total+7};
            if(!atomic_compare_exchange_strong(&data,&v,w))return 1;
            ++visits;}return !check();}"
        ),
    )
}

#[test]
fn inferred_object_linkage() -> Result {
    cross_unit_test(
        "inferred-linkage",
        "auto shared = 42L; static auto local = 7;
         thread_local auto counter = 4;
         int array[] = {[sizeof(int)+1]=3,8};
         int value(){return shared+local+counter+array[6];}",
        "extern long shared; extern thread_local int counter;
         extern int array[]; int value(); static auto local=1;
         int main(){if(value()!=61||shared!=42||counter!=4||array[5]!=3)return 1;
                    shared+=local; counter++; array[6]=9; return value()!=64;}",
    )
}

#[test]
fn thread_local_linkage() -> Result {
    cross_unit_test(
        "thread-local",
        "#include <threads.h>\nthread_local int value=8;
        int worker(void *p){if(&value==p||value!=8)return 1;value++;thrd_yield();return value;}",
        "#include <threads.h>\nextern thread_local int value; int worker(void *);
        int main(){thrd_t t;int r;value=42;
            return thrd_create(&t,worker,&value)||thrd_join(t,&r)||r!=9||value!=42;}",
    )
}

#[test]
fn bit_precise_linkage() -> Result {
    let types = "typedef unsigned _BitInt(257) U;struct Pair{U x,y;};";
    let a = r#"
        #include <stdarg.h>
        U sum(int n,...){
            va_list ap;
            va_start(ap);
            U total=0;
            for(int i=0;i<n;i++)total+=va_arg(ap,U);
            va_end(ap);
            return total;
        }
        U product(U x,U y){x*=y;return x;}
        U apply(U (*f)(U,U),struct Pair p){return f(p.x,p.y);}
    "#;
    let b = r#"
        U sum(int,...);
        U product(U,U);
        U apply(U (*)(U,U),struct Pair);
        int main(){
            U high=(U)1<<179, low=(U)1<<66;
            struct Pair p={high,low};
            if(apply(product,p)!=((U)1<<245)||p.x!=high)return 1;
            return sum(3,p.x,p.y,(U)15)!=high+low+15;
        }
    "#;
    cross_unit_test(
        "bit-precise",
        &format!("{types}\n{a}"),
        &format!("{types}\n{b}"),
    )
}

#[test]
fn complex_linkage() -> Result {
    cross_unit_test(
        "complex",
        "#include <complex.h>\ndouble complex f(float complex x,double complex y){x+=I;return x*conj(y);}",
        "#include <complex.h>\ndouble complex f(float complex,double complex);
        int main(){float complex x=I;double complex y=3+4*I;
        double complex (*p)(float complex,double complex)=f;
        return p(x,y)!=CMPLX(8,6)||x!=I||y!=CMPLX(3,4);}",
    )
}

#[test]
fn reduction_across_binary64_exponents() -> Result {
    let code = "#include <math.h>\n#include <stdio.h>\n
        int main(void){
            unsigned long seed=0x91c9f53e7ad646fdUL;
            union {double x;unsigned long bits;} v;
            for(unsigned long e=0;e<2047;e++){
                seed=6364136223846793005UL*seed+1;
                v.bits=(seed&0x800fffffffffffffUL)|(e<<52);
                double a[4]={v.x,sin(v.x),cos(v.x),tan(v.x)};
                if(fwrite(a,8,4,stdout)!=4)return 1;
            }
            return 0;
        }";
    let mut program = analyze(code).map_err(|e| e.message)?;
    program.optimize_size_and_calls();
    let (status, out) = program.run().map_err(|e| e.message)?;
    assert_eq!(status, 0);
    assert_eq!(out.len(), 2047 * 32);
    for (e, chunk) in out.as_chunks::<32>().0.iter().enumerate() {
        let [x, s, c, t] = core::array::from_fn(|i| {
            f64::from_le_bytes(chunk[i * 8..i * 8 + 8].try_into().unwrap())
        });
        assert_eq!((x.to_bits() >> 52) & 2047, e as u64);
        for (got, expected) in [(s, x.sin()), (c, x.cos()), (t, x.tan())] {
            assert!(
                got.to_bits().abs_diff(expected.to_bits()) <= 6,
                "input {x:e}, computed {got:e}, reference {expected:e}"
            );
        }
    }
    Ok(())
}

// This inventory is maintained against Annex B, independently of the
// compiler's import table. A second include must also be harmless.
#[test]
fn isolated_standard_headers() {
    use std::{collections::BTreeMap, fmt::Write};
    let mut units = BTreeMap::new();
    let mut signatures = BTreeMap::new();
    let mut functions = std::collections::BTreeSet::new();
    for line in include_str!("headers.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
    {
        let mut fields = line.split('\t');
        let [header, kind, names] = std::array::from_fn(|_| fields.next().unwrap());
        let ty = fields.next();
        assert_eq!(ty.is_some(), kind == "function", "{line}");
        assert!(fields.next().is_none(), "{line}");
        let src = units.entry(header).or_insert_with(|| {
            format!("#include <{header}.h>\n#include <{header}.h>\nint main(void){{\n")
        });
        for name in names.split_ascii_whitespace() {
            match kind {
                "empty" => assert_eq!(name, "-"),
                "type" => writeln!(src, "(void)sizeof({name});").unwrap(),
                "struct" => writeln!(src, "(void)sizeof(struct {name} *);").unwrap(),
                "constant" => writeln!(src, "static_assert(({name})==({name}));").unwrap(),
                "macro" => writeln!(src, "#ifndef {name}\n#error missing {name}\n#endif").unwrap(),
                "function" => {
                    assert!(
                        functions.insert((header, name)),
                        "duplicate {header}.{name}"
                    );
                    writeln!(src, "(void)&{name};").unwrap();
                    let checks = signatures.entry(header).or_insert_with(String::new);
                    writeln!(
                        checks,
                        "static_assert(_Generic(&{name}, {}:1, default:0), \"{header}.{name}\");",
                        ty.unwrap()
                    )
                    .unwrap();
                }
                _ => panic!("bad header check {kind}"),
            }
        }
    }
    assert_eq!(units.len(), 31);
    let mut errors = Vec::new();
    for (header, mut src) in units {
        src.push_str("return 0;}\n");
        // Check the header alone before introducing names needed only to
        // spell the independent function pointer types, such as va_list.
        if let Some(checks) = signatures.remove(header) {
            if checks.contains("va_list") {
                src.push_str("#include <stdarg.h>\n");
            }
            if checks.contains("wchar_t") && header == "inttypes" {
                src.push_str("#include <stddef.h>\n");
            }
            src.push_str(&checks);
        }
        match analyze(&src) {
            Ok(program) => {
                for &target in Target::ALL {
                    if let Err(e) = program.executable(target) {
                        errors.push(format!("{header}.h: {}", e.message));
                    }
                }
            }
            Err(e) => errors.push(e.render(&format!("{header}.c"), &src)),
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

fn run_native(name: &str, elf: &[u8], args: &[&str]) -> Result<std::process::Output> {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::temp_dir().join(format!("rustcc-{}-{name}.exe", std::process::id()));
    fs::File::create_new(&path)?;
    let output = (|| {
        fs::write(&path, elf)?;
        #[cfg(unix)]
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
        Command::new(&path)
            .args(args)
            .env_clear()
            .env("RCC_SHELL_TEST", "ok")
            .output()
    })();
    fs::remove_file(&path)?;
    Ok(output?)
}

#[test]
fn fixed_objects_and_nested_arguments() -> Result {
    use std::fmt::Write;
    let mut source = String::from(
        r#"
        int next(int n){return n+1;}
        int mix(int a,int b,int c,int d,int e,int f){
            int *p=&d;
            *p+=a;
            return a + b*2 + c*3 + d*4 + e*5 + f*6;
        }
        int call(int (*op)(int),int n){
            return 1+mix(n,2,3,next(3),op(4),mix(n,0,0,0,0,0));
        }
    "#,
    );
    for n in 1..=130 {
        writeln!(
            source,
            r#"
            struct B{n}{{unsigned char v[{n}];}};
            static struct B{n} copy{n}(struct B{n} x){{return x;}}
            static int check{n}(){{
                struct {{unsigned char before;struct B{n} data;unsigned char after;}} s={{55,{{{{}}}},93}};
                struct B{n} a={{}};
                for(int i=0;i<{n};++i){{if(a.v[i])return 1;a.v[i]=i*17+11;}}
                s.data=copy{n}(a); s.data=s.data;
                for(int i=0;i<{n};++i)if(s.data.v[i]!=((i*17+11)&255))return 1;
                return s.before!=55||s.after!=93;
            }}"#
        )?;
    }
    source.push_str("int main(){if(call(next,1)!=90||call(next,2)!=125)return 200;");
    for n in 1..=130 {
        writeln!(source, "if(check{n}())return {n};")?;
    }
    source.push_str("return 0;}");
    let mut p = analyze(&source).map_err(|e| e.render("copies.c", &source))?;
    for level in [0, 2] {
        if level == 2 {
            p.optimize_size_and_calls();
        }
        assert_eq!(p.run().map_err(|e| e.message)?.0, 0);
        if let Some(t) = Target::NATIVE {
            let bin = p.executable(t).map_err(|e| e.message)?;
            let out = run_native("fixed", &bin, &[])?;
            assert_eq!(out.status.code(), Some(0), "-O{level}: {out:?}");
        }
    }
    Ok(())
}

#[test]
fn native_byte_vectors() -> Result {
    let Some(target) = Target::NATIVE else {
        return Ok(());
    };
    let src = include_str!("byte_vectors.c");
    let mut program = analyze(src).map_err(|e| e.render("byte_vectors.c", src))?;
    for level in [0, 2] {
        if level == 2 {
            program.optimize_size_and_calls();
        }
        let binary = program.executable(target).map_err(|e| e.message)?;
        let output = run_native("bytes", &binary, &[])?;
        assert!(output.status.success(), "-O{level}: {output:?}");
    }
    Ok(())
}

#[test]
fn unicode_scalar_conversions() -> Result {
    fn expected(step: usize) -> String {
        let mut count = 0u32;
        let mut digest = 2166136261u32;
        for scalar in (0..0x110000).step_by(step).filter_map(char::from_u32) {
            for b in scalar.encode_utf8(&mut [0; 4]).bytes() {
                digest = (digest ^ u32::from(b)).wrapping_mul(16777619);
            }
            count += 1;
        }
        format!("{count} {digest}\n")
    }
    let src = include_str!("utf8.c");
    let mut program = analyze(src).map_err(|e| e.render("utf8.c", src))?;
    for level in [0, 2] {
        if level == 2 {
            program.optimize_size_and_calls();
        }
        let (status, output) = program.run().map_err(|e| e.render("utf8.c", src))?;
        assert_eq!(status, 0);
        assert_eq!(output, expected(997).as_bytes());
        if Target::NATIVE.is_some() {
            let elf = program.executable(Target::DEFAULT).map_err(|e| e.message)?;
            let actual = run_native("utf8", &elf, &["all"])?;
            assert_eq!(actual.status.code(), Some(0));
            assert_eq!(actual.stdout, expected(1).as_bytes());
        }
    }
    Ok(())
}

#[test]
fn cross_compile_architectures() -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-arch-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let rcc = |args: &[&str]| {
        Command::new(
            std::env::var_os("RUSTCC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_rcc").into()),
        )
        .args(args)
        .current_dir(&dir)
        .env_clear()
        .env("PATH", "/no-tools")
        .output()
    };
    for (target, cpu, os, machine) in [
        ("x86_64-linux", "__x86_64__", "__linux__", 62),
        ("aarch64-linux", "__aarch64__", "__linux__", 183),
        ("riscv64-linux", "__riscv", "__linux__", 243),
        ("x86_64-rustlinux", "__x86_64__", "__rustlinux__", 62),
    ] {
        let source = format!(
            "#if !defined({cpu}) || !defined({os}) || __linux__ == __rustlinux__ || (__x86_64__ + __aarch64__ + __riscv) != 1\n#error wrong platform\n#endif\nint k=42;int f(void);int main(){{return f()-k;}}\n"
        );
        // Keep the call relocation observable even when local calls inline.
        let callee = "extern int k;int f(void){return k;}\n";
        fs::write(dir.join("test.c"), &source)?;
        fs::write(dir.join("callee.c"), callee)?;
        let flag = format!("--target={target}");
        for action in ["-S", "-c"] {
            let out = rcc(&[&flag, action, "test.c"])?;
            assert!(out.status.success(), "{target} {out:?}");
        }
        let out = rcc(&[&flag, "-c", "callee.c"])?;
        assert!(out.status.success(), "{target} {out:?}");
        let assembly = fs::read_to_string(dir.join("test.s"))?;
        if machine == 243 {
            assert!(assembly.contains("%pcrel_hi(") && assembly.contains("call f"));
        }
        if machine == 183 {
            assert!(assembly.contains("adrp x") && assembly.contains("bl f"));
        }
        let obj = fs::read(dir.join("test.o"))?;
        assert_eq!(&obj[16..20], &[1, 0, machine, 0]);
        for &link in Target::ALL {
            let out = rcc(&["--target", link.name(), "test.o", "callee.o", "-o", "app"])?;
            assert_eq!(
                out.status.success(),
                target == link.name(),
                "{target} {link:?} {out:?}"
            );
            if out.status.success() {
                let bytes = fs::read(dir.join("app"))?;
                assert_eq!(&bytes[16..20], &[2, 0, machine, 0]);
            }
        }
        let t = Target::parse(target).unwrap();
        assert_eq!(
            compile(&format!("{source}{callee}"), t).unwrap()[18],
            machine
        );
    }
    assert!(!rcc(&["--target", "unknown-os", "test.c"])?.status.success());
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn physical_locations_after_translation() {
    for newline in ["\n", "\r\n"] {
        for source in [
            "int main(){\n    return missing + 1;\n}",
            "int main(){return \\\n           missing + 1;\n}",
        ] {
            let source = source.replace('\n', newline);
            let diagnostic = analyze(&source).err().unwrap();
            assert_eq!(diagnostic.offset, source.find("missing").unwrap());
            let message = diagnostic.render("input.c", &source);
            assert!(message.starts_with("input.c:2:12: error:"), "{message}");
        }
        let src = "int main(){return __LINE__ + \\\n    __LINE__ - 3;}".replace('\n', newline);
        assert_eq!(analyze(&src).unwrap().run().unwrap().0, 0);
    }
}

#[test]
fn mach_images_and_relocations() -> Result {
    for (t, cpu, other_cpu) in [
        (Target::AARCH64_MACOS, 0x0100000c, "__x86_64__"),
        (Target::X86_64_MACOS, 0x01000007, "__arm64__"),
    ] {
        let source = format!(
            "#if !defined(__APPLE__) || defined({other_cpu})\n#error target mismatch\n#endif\n"
        );
        let src = source
            + "#ifndef __APPLE__\n#error wrong platform\n#endif\nint n=17; int f(){return n;} int main(){return f()-17;}";
        let mut pp = rustcc::Preprocessor::for_target(t).unwrap();
        let unit = pp.process(&src, "mac.c").unwrap();
        let obj = rustcc::relocatable(vec![unit], t, true, false).unwrap();
        let word = |b: &[u8], i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        assert_eq!(word(&obj, 0), 0xfeedfacf);
        assert_eq!(word(&obj, 4), cpu);
        assert_eq!(word(&obj, 12), 1);
        let exe = rustcc::link(std::slice::from_ref(&obj), vec![], t, true).unwrap();
        assert_eq!(word(&exe, 12), 2);
        assert_eq!(word(&exe, 4), cpu);
        let mut p = 32;
        let mut signed = false;
        for _ in 0..word(&exe, 16) {
            if word(&exe, p) == 0x1d {
                let start = word(&exe, p + 8) as usize;
                assert_eq!(start + word(&exe, p + 12) as usize, exe.len());
                assert_eq!(word(&exe, start), 0xc00cdefa);
                signed = true;
            }
            p += word(&exe, p + 4) as usize;
        }
        assert!(signed);
        for &other in Target::ALL {
            if other != t {
                assert!(rustcc::link(std::slice::from_ref(&obj), vec![], other, true).is_err());
            }
        }
        for cut in [0, 31, 200, 480, obj.len() - 1] {
            assert!(rustcc::link(&[obj[..cut].to_vec()], vec![], t, true).is_err());
        }
        let mut corrupt = obj;
        let reloc = word(&corrupt, 32 + 72 + 56) as usize;
        corrupt[reloc + 7] ^= 0x40;
        assert!(rustcc::link(&[corrupt], vec![], t, true).is_err());
    }
    Ok(())
}

#[test]
fn windows_image_and_objects() -> Result {
    for (target, cpu, arch) in [
        (Target::X86_64_WINDOWS, 0x8664u16, "_M_X64"),
        (Target::AARCH64_WINDOWS, 0xaa64u16, "_M_ARM64"),
    ] {
        let src = format!("#ifndef {arch}\n#error wrong processor\n#endif\n")
            + "#if !defined(_WIN64)||defined(__linux__)\n#error wrong OS\n#endif\nint x=42; int f(){return x;} int main(){return f()-42;}";
        let unit = rustcc::Preprocessor::for_target(target)
            .unwrap()
            .process(&src, "app.c")
            .unwrap();
        let obj = rustcc::relocatable(vec![unit], target, true, false).unwrap();
        assert_eq!(obj[..2], cpu.to_le_bytes());
        assert_eq!(&obj[2..4], &[4, 0]);
        let exe = rustcc::link(std::slice::from_ref(&obj), vec![], target, true).unwrap();
        assert_eq!(&exe[..2], b"MZ");
        assert_eq!(&exe[128..132], b"PE\0\0");
        assert_eq!(exe[132..134], cpu.to_le_bytes());
        assert_eq!(&exe[152..154], &[11, 2]);
        assert!(exe.windows(13).any(|w| w == b"KERNEL32.dll\0"));
        for &other in Target::ALL {
            if other != target {
                assert!(rustcc::link(std::slice::from_ref(&obj), vec![], other, true).is_err());
            }
        }
        for cut in [0, 32, 192, obj.len() - 1] {
            assert!(rustcc::link(&[obj[..cut].to_vec()], vec![], target, true).is_err());
        }
        let mut corrupt = obj;
        let offset = u32::from_le_bytes(corrupt[44..48].try_into().unwrap()) as usize;
        corrupt[offset + 8] = 0;
        assert!(rustcc::link(&[corrupt], vec![], target, true).is_err());
    }
    Ok(())
}

#[test]
fn assertion_reports_function_and_preserves_stderr() -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-assert-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let compiler =
        std::env::var_os("RUSTCC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_rcc").into());
    let src = "#include <assert.h>\nvoid check_answer(void){ assert(6 * 7 == 43); }\nint main(void){check_answer();}";
    fs::write(dir.join("answer.c"), src)?;
    let check = |out: std::process::Output| {
        let text = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        for field in ["answer.c:2", "check_answer", "6 * 7 == 43"] {
            assert!(text.contains(field), "{text}");
        }
    };
    check(
        Command::new(&compiler)
            .current_dir(&dir)
            .args(["--run", "answer.c"])
            .output()?,
    );
    if Target::NATIVE.is_some() {
        let result = Command::new(&compiler)
            .current_dir(&dir)
            .args(["-O2", "answer.c", "-o", "answer.exe"])
            .output()?;
        assert!(result.status.success(), "{result:?}");
        check(
            Command::new(dir.join("answer.exe"))
                .current_dir(&dir)
                .output()?,
        );
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn stream_termination_and_literal_formats() -> Result {
    let source = r#"#include <stdio.h>
#include <stdlib.h>
static char buf[80];
void done(){printf("last:%d",42);}
int main(){
    if(setvbuf(stdout,buf,_IOFBF,sizeof buf)||atexit(done))return 1;
    printf("first:");
    END
}"#;
    let checked = |src: &str, expected: &[u8], status: i32| -> Result {
        let mut p = analyze(src).map_err(|e| e.render("stream.c", src))?;
        for level in [0, 2] {
            if level == 2 {
                p.optimize_size_and_calls();
            }
            let (rc, bytes) = p.run().map_err(|e| e.message)?;
            assert_eq!((rc, bytes.as_slice()), (status, expected));
            if let Some(t) = Target::NATIVE {
                let binary = p.executable(t).map_err(|e| e.message)?;
                let out = run_native("streams", &binary, &[])?;
                assert_eq!(out.status.code(), Some(status), "{out:?}");
                assert_eq!(out.stdout, expected);
            }
        }
        Ok(())
    };
    for end in ["return 7;", "exit(7);"] {
        checked(&source.replace("END", end), b"first:last:42", 7)?;
    }
    for end in ["_Exit(6);", "quick_exit(6);"] {
        checked(&source.replace("END", end), b"", 6)?;
    }
    let cases = [
        (
            r#"printf("中%%\t%llu\\%c\n",18446744073709551615ULL,65)"#,
            "中%\t18446744073709551615\\A\n",
        ),
        (
            r#"printf("(%lld) %X\n",(-9223372036854775807LL-1),0xabcU)"#,
            "(-9223372036854775808) ABC\n",
        ),
        (r#"printf("%% %s %% %b", "hi", 15U)"#, "% hi % 1111"),
        (r#"printf("%c%%%c",0,0)"#, "\0%\0"),
        (r#"printf("100%%")"#, "100%"),
    ];
    for (call, expected) in cases {
        let src = format!(
            "#include <stdio.h>\nint main(){{return {call}!={};}}",
            expected.len()
        );
        checked(&src, expected.as_bytes(), 0)?;
    }
    let stream = r#"#include <stdio.h>
int main(){for(int i=0;i<301;i++)if(printf("%s:%i\n","abc",i)<0)return 1;}"#;
    let expected = (0..301).map(|i| format!("abc:{i}\n")).collect::<String>();
    checked(stream, expected.as_bytes(), 0)
}

#[test]
fn native_paths_arguments_and_environment() -> Result {
    if Target::NATIVE.is_none() {
        return Ok(());
    }
    let root = std::env::temp_dir().join(format!("rustcc 目录 {}", std::process::id()));
    fs::create_dir(&root)?;
    let source = r#"#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc,char **argv){
    if(argc!=6||strcmp(argv[1],"")||strcmp(argv[2],"a b")||
       strcmp(argv[3],"c\\")||strcmp(argv[4],"q\"uote")||strcmp(argv[5],"中文🌍"))return 1;
    const char *e=getenv("RUSTCC_CHECK");
    if(!e||strcmp(e,"ok 🌍"))return 2;
    FILE *f=fopen("原件 名.txt","wbx");
    if(!f||fputs("42",f)<0||fclose(f))return 3;
    if(fopen("原件 名.txt","wbx"))return 4;
    if(rename("原件 名.txt","新名.txt"))return 5;
    f=fopen("新名.txt","rb");
    if(!f||fgetc(f)!='4'||fgetc(f)!='2'||fclose(f))return 6;
    if(remove("新名.txt"))return 7;
    f=fopen("result.txt","wb");
    FILE *temp=tmpfile();
    if(!f||!temp||fputs("keep",f)||fputs("discard",temp))return 8;
    return 0;
}"#;
    fs::write(root.join("程序 x.c"), source)?;
    let cmd =
        std::env::var_os("RUSTCC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_rcc").into());
    for args in [
        &["-O2", "-c", "程序 x.c", "-o", "临时.obj"][..],
        &["临时.obj", "-o", "测试.exe"],
    ] {
        let out = Command::new(&cmd)
            .args(args)
            .env_clear()
            .current_dir(&root)
            .output()?;
        assert!(out.status.success(), "{out:?}");
    }
    let out = Command::new(root.join("测试.exe"))
        .current_dir(&root)
        .args(["", "a b", "c\\", "q\"uote", "中文🌍"])
        .env("RUSTCC_CHECK", "ok 🌍")
        .env("TMPDIR", &root)
        .output()?;
    assert!(out.status.success(), "{out:?}");
    assert!(!root.join("新名.txt").exists());
    assert_eq!(fs::read(root.join("result.txt"))?, b"keep");
    for file in fs::read_dir(&root)? {
        assert!(!file?.file_name().to_string_lossy().starts_with("rcc-"));
    }
    fs::remove_dir_all(root)?;
    Ok(())
}
