use std::{fs, process::Command};
type Result = std::result::Result<(), Box<dyn std::error::Error>>;
fn rcc() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rcc"))
}

#[test]
fn hosted_c89_runtime() -> Result {
    let dir = tempfile::tempdir()?;
    let exe = dir.path().join("test");
    assert!(
        rcc()
            .args(["-std=c89", "-O2", "tests/c89.c", "-o"])
            .arg(&exe)
            .status()?
            .success()
    );
    let output = Command::new(exe).output()?;
    assert_eq!(output.stdout, b"shell-ok\nC89 runtime OK\n");
    assert!(output.status.success());
    Ok(())
}

#[test]
fn translation_phases_and_separate_objects() -> Result {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::write(root.join("common.h"), "int sum(int, int);\n")?;
    fs::write(
        root.join("lib.c"),
        "int sum(a,b) int a; int b; {return a+b;}\n",
    )?;
    fs::write(
        root.join("main.c"),
        "??=include <common.h>\n??=define NUM 4??/\n2\nmain(){return sum(NUM,DELTA)-44;}\n",
    )?;
    for stage in ["-E", "-S", "-c"] {
        let out = if stage == "-c" { "main.o" } else { "out" };
        assert!(
            rcc()
                .current_dir(root)
                .args([stage, "-I", ".", "-DDELTA=2", "main.c", "-o", out])
                .status()?
                .success()
        );
        assert!(root.join(out).metadata()?.len() > 0);
    }
    assert!(
        rcc()
            .current_dir(root)
            .args(["main.o", "lib.c"])
            .status()?
            .success()
    );
    assert!(Command::new(root.join("a.out")).status()?.success());
    Ok(())
}

#[test]
fn reject_extensions_without_overwriting_files() -> Result {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let src = root.join("a.c");
    let out = root.join("a.out");
    fs::write(&out, b"previous")?;
    for stmt in [
        "int n=3;int a[n];",
        "int i=0;i++;int j=1;",
        "// no\n",
        "for(int i=0;i<1;i++){}",
        "long long x;",
        "int a[]={ [2]=5 };",
        "return missing_variable;",
    ] {
        fs::write(&src, format!("int main(void){{{stmt}return 0;}}\n"))?;
        let result = rcc().current_dir(root).arg("a.c").output()?;
        assert!(!result.status.success(), "{stmt}");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("a.c:1:"),
            "{stmt}"
        );
        assert_eq!(fs::read(&out)?, b"previous");
    }
    let original = "int main(void){return 0;}\n";
    fs::write(&src, original)?;
    assert!(
        !rcc()
            .current_dir(root)
            .args(["a.c", "-o", "./a.c"])
            .output()?
            .status
            .success()
    );
    assert_eq!(fs::read_to_string(src)?, original);
    Ok(())
}
