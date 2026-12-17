use rustcc::{Target, analyze, compile};
use std::{fs, process::Command};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const CASES: [(&str, &str, i32); 7] = [
    (include_str!("values.c"), "values OK\nsecond\nfirst\n", 0),
    (
        include_str!("../reference/tests/c89.c"),
        "shell-ok\nC89 runtime OK\n",
        0,
    ),
    (
        include_str!("../reference/tests/symbols.c"),
        "140 functions linked\n",
        0,
    ),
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
];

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
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            {
                use std::os::unix::fs::PermissionsExt;
                let path =
                    std::env::temp_dir().join(format!("rustcc-{}-native", std::process::id()));
                fs::File::create_new(&path)?;
                fs::write(&path, &elf)?;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
                let result = Command::new(&path).env_clear().output();
                fs::remove_file(&path)?;
                let actual = result?;
                assert_eq!(actual.status.code(), Some(status));
                assert_eq!(actual.stdout, output);
            }
        }
    }
    Ok(())
}
#[test]
fn reject_invalid_sources() {
    for src in [
        "int main(void){break;}",
        "int main(){long long x;return 0;}",
        "int main(){int n=3; int a[n];return 0;}",
        "int main(){for(int i=0;i<2;i++){}return 0;}",
        "int main(){//comment\nreturn 0;}",
        "int main(){int x,x;return x;}",
        "int main(){ int *p; p=5;return 0;}",
        "int f(int n){return n;}int main(){return f();}",
        "int main(){return unknown();}",
        "int main(){return 2=5;}",
        "int main(){int a[0];return 1;}",
        "int main(){printf(\"%d\");}",
        "#include <missing.h>\nint main(){return 0;}",
        "int main(){return 0;} /*",
        "int main(){int n=1;n++;int j;return 0;}",
        "int main(){return 1.5 & 3;}",
        "int main(){return '中';}",
        "int main(){ return 0;",
    ] {
        assert!(analyze(src).is_err(), "accepted {src}");
    }
    let deep = format!("int main(){{return {}1;}}", "!".repeat(500));
    assert!(analyze(&deep).is_err());
}
#[test]
fn driver_needs_no_external_tools() -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-cli-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let input = dir.join("in.c");
    let out = dir.join("out");
    fs::write(&input, CASES[4].0)?;
    let rcc = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rcc"));
        cmd.env_clear().env("PATH", "/no-tools").arg(&input);
        cmd
    };
    assert!(rcc().arg("-o").arg(&out).status()?.success());
    let original = fs::read(&out)?;
    assert_eq!(
        original,
        compile(CASES[4].0, Target::Linux).map_err(|e| e.message)?
    );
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
        Command::new(env!("CARGO_BIN_EXE_rcc"))
            .args(args)
            .current_dir(&dir)
            .env_clear()
            .env("PATH", "/no-tools")
            .env("SOURCE_DATE_EPOCH", "0")
            .output()
    };
    fs::write(
        dir.join("common.h"),
        "extern int value;\nint sum(int,int);\n",
    )?;
    fs::write(
        dir.join("main.c"),
        r#"??=include <common.h>
??=define NUM 4??/
2
#include <stdio.h>
#include <stdlib.h>
static int local=8;
int main(int argc,char **argv) {
    printf("%s %s %d %d %s\n",__DATE__,__TIME__,sum(NUM,DELTA)+value+local,argc,argv[1]);
    return 0;
}"#,
    )?;
    fs::write(
        dir.join("lib.c"),
        "int value=5;static int local=3;int sum(a,b) int a; int b; {return a+b+local;}\n",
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
    assert_eq!(&obj[..7], b"\x7fELF\x02\x01\x01");
    assert_eq!(&obj[16..20], &[1, 0, 62, 0]);
    assert!(rcc(&["-c", "lib.c"])?.status.success());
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
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            let out = Command::new(dir.join("a.out")).arg("hello").output()?;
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
fn extension_warnings_and_strict_diagnostics() -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-diagnostics-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let rcc = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rcc"))
            .args(args)
            .arg("case.c")
            .current_dir(&dir)
            .env_clear()
            .env("PATH", "/no-tools")
            .output()
    };
    for (src, expected) in [
        (
            "int strlen(char *); int main(void){return strlen(\"test\")-4;}",
            "library return type",
        ),
        (
            "#define SUM(x,...) ((x)+(__VA_ARGS__))\nint main(void){return SUM(1,2)-3;}",
            "variadic macro",
        ),
        (
            "int main(void){int a=3; a++; int b=a; return b-4;}",
            "declaration after",
        ),
        ("int main(void){long long x=7;return x-7;}", "long long"),
        (
            "int main(void){int n=3; int a[n]; a[2]=5; return a[2]+sizeof a-17;}",
            "variable length",
        ),
        (
            "int main(void){return _Generic(42, int: 0, default: 1);}",
            "_Generic",
        ),
        (
            "int main(void){return ({ int x=3; x-3; });}",
            "statement expression",
        ),
        ("int main(void){ // extension\nreturn 0;}", "// comment"),
    ] {
        fs::write(dir.join("case.c"), src)?;
        for args in [
            &["--run"][..],
            &["-std=c89", "-c"],
            &["-S"],
            &["-fsyntax-only"],
        ] {
            let output = rcc(args)?;
            let diagnostic = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{src}: {diagnostic}");
            assert!(
                diagnostic.contains("warning:") && diagnostic.contains(expected),
                "{src}: {diagnostic}"
            );
        }
        let strict = rcc(&["-pedantic-errors", "-std=c89", "-fsyntax-only"])?;
        assert!(
            !strict.status.success(),
            "accepted {src} without a diagnostic"
        );
        assert!(String::from_utf8_lossy(&strict.stderr).contains("error:"));
    }
    fs::write(dir.join("a.out"), b"old")?;
    for src in [
        "int strlen(int);int main(void){return 0;}",
        "int f(int);long f(int);int main(void){return 0;}",
        "int f(char *);int f(int);int main(void){return 0;}",
        "#define F(...)\nint main(void){return missing;}",
        "#define F(a,...,b) a\nint main(void){return 0;}",
        "#define F(a,a) a\nint main(void){return 0;}",
        "int main(void){long long long x;return 0;}",
        "int main(void){unsigned float x;return 0;}",
    ] {
        fs::write(dir.join("case.c"), src)?;
        for mode in ["-std=c89", "-std=gnu89"] {
            let out = rcc(&[mode])?;
            assert!(!out.status.success(), "accepted {src} in {mode}");
            assert_eq!(fs::read(dir.join("a.out"))?, b"old");
        }
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}
