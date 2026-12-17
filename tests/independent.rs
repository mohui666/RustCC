use rustcc::{Target, analyze, compile};
use std::{fs, process::Command};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const CASES: [(&str, &str, i32); 4] = [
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
        for optimize in [false, true] {
            if optimize {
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
        "int main(){int x,x;return x;}",
        "int main(){ int *p; p=5;return 0;}",
        "int f(int n){return n;}int main(){return f();}",
        "int main(){return unknown();}",
        "int main(){return 2=5;}",
        "int main(){int a[0];return 1;}",
        "int main(){printf(\"%d\");}",
        "#include <stdlib.h>\nint main(){return 0;}",
        "int main(){return 0;} /*",
        "int main(){int n=1;n++;int j;return 0;}",
        "int main(){return 1.5;}",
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
    fs::write(&input, CASES[1].0)?;
    let rcc = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rcc"));
        cmd.env_clear().env("PATH", "/no-tools").arg(&input);
        cmd
    };
    assert!(rcc().arg("-o").arg(&out).status()?.success());
    let original = fs::read(&out)?;
    assert_eq!(
        original,
        compile(CASES[1].0, Target::Linux).map_err(|e| e.message)?
    );
    assert!(!rcc().arg("-o").arg(&input).output()?.status.success());
    assert_eq!(fs::read_to_string(&input)?, CASES[1].0);
    fs::write(&input, include_str!("error.c"))?;
    let failed = rcc().arg("-o").arg(&out).output()?;
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("in.c:2:12: error:"));
    assert_eq!(fs::read(&out)?, original);
    fs::remove_dir_all(dir)?;
    Ok(())
}
