//! Test expectations live outside the compiler's feature table. A shared
//! mistake there must not make the corresponding test pass automatically.
use rustcc::{Dialect, Standard, Target, analyze_with};
use std::{fmt::Write, fs, process::Command};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn edition(name: &str) -> Result<Standard> {
    Standard::ALL
        .into_iter()
        .find(|s| s.name() == name)
        .ok_or_else(|| format!("unknown edition {name}").into())
}

#[test]
fn language_matrix() -> Result {
    let mut failures = Vec::new();
    let mut checks = 0;
    let mut table = String::from(
        "## RustCC language matrix\n\nOK means compiled and ran. Reject means a required rejection. FAIL means a mismatch.\n\n| Feature | Clause |",
    );
    for std in Standard::ALL {
        write!(table, " {} |", std.name())?;
    }
    write!(table, "\n|---|---|{}\n", "---|".repeat(Standard::ALL.len()))?;
    for row in include_str!("standards.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
    {
        let fields: Vec<_> = row.split('\t').collect();
        let &[feature, clause, first, end, source] = fields.as_slice() else {
            return Err(format!("bad row {row}").into());
        };
        let first = (first != "never").then(|| edition(first)).transpose()?;
        let end = (!end.is_empty()).then(|| edition(end)).transpose()?;
        let source = source.replace("\\n", "\n");
        write!(table, "| {feature} | {clause} |")?;
        for std in Standard::ALL {
            checks += 1;
            let expect = first.is_some_and(|s| std >= s) && end.is_none_or(|s| std < s);
            let mut result = if expect { "OK" } else { "Reject" };
            let issue = match analyze_with(&source, Dialect::strict(std)) {
                Ok(_) if !expect => Some("unexpected acceptance".into()),
                Err(e) if expect => Some(e.render(feature, &source)),
                Err(_) => None,
                Ok(mut program) => {
                    let mut issue = None;
                    let warnings = program.take_warnings();
                    if !warnings.is_empty() {
                        issue = Some(format!("unexpected warnings {warnings:?}"));
                    }
                    for optimized in [false, true] {
                        if optimized {
                            program.optimize_size_and_calls();
                        }
                        match program.run() {
                            Ok((0, output)) if output.is_empty() => {}
                            other => issue = Some(format!("VM execution {other:?}")),
                        }
                        let elf = program.executable(Target::Linux).map_err(|e| e.message)?;
                        assert_eq!(&elf[..4], b"\x7fELF");
                        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
                        {
                            use std::os::unix::fs::PermissionsExt;
                            let path = std::env::temp_dir()
                                .join(format!("rcc-matrix-{}-{checks}", std::process::id()));
                            fs::File::create_new(&path)?;
                            fs::write(&path, elf)?;
                            fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
                            let run = Command::new(&path).output();
                            fs::remove_file(path)?;
                            let out = run?;
                            if !out.status.success() || !out.stdout.is_empty() {
                                issue = Some(format!("ELF execution {out:?}"));
                            }
                        }
                    }
                    issue
                }
            };
            if let Some(reason) = issue {
                failures.push(format!("{feature} {std:?} {reason}"));
                result = "FAIL";
            }
            write!(table, " {result} |")?;
        }
        table.push('\n');
    }
    writeln!(
        table,
        "\n{} / {checks} matched expectations.",
        checks - failures.len()
    )?;
    if let Some(path) = std::env::var_os("RUSTCC_MATRIX_REPORT") {
        fs::write(path, table)?;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

#[test]
fn cli_editions_and_objects() -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-editions-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rcc"))
            .current_dir(&dir)
            .args(args)
            .env_clear()
            .env("PATH", "/no-tools")
            .output()
    };
    fs::write(dir.join("test.c"), include_str!("editions.c"))?;
    for (mode, version) in [
        ("c89", "C89"),
        ("c99", "199901"),
        ("c11", "201112"),
        ("c17", "201710"),
        ("c23", "202311"),
    ] {
        let flag = format!("-std={mode}");
        let out = run(&["-pedantic-errors", &flag, "-O2", "--run", "test.c"])?;
        assert!(out.status.success(), "{mode} {out:?}");
        assert!(out.stderr.is_empty(), "{mode} {out:?}");
        assert_eq!(out.stdout, format!("{version} OK\n").as_bytes());
        let obj = run(&[&flag, "-pedantic-errors", "-c", "test.c"])?;
        assert!(obj.status.success(), "{mode} {obj:?}");
        let link = run(&["test.o", "-o", "result"])?;
        assert!(link.status.success(), "{mode} {link:?}");
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            let native = run_native(&dir)?;
            assert!(native.status.success());
            assert_eq!(native.stdout, out.stdout);
        }
    }
    fs::write(
        dir.join("legacy.c"),
        "#include <stdio.h>\nint legacy(void){return &gets==0;}",
    )?;
    fs::write(
        dir.join("current.c"),
        "#include <string.h>\n#include <stdlib.h>\nint legacy(void);int main(void){char *s=strdup(\"x\");free(s);return legacy();}",
    )?;
    for args in [
        ["-std=c89", "-pedantic-errors", "-c", "legacy.c"],
        ["-std=c23", "-pedantic-errors", "-c", "current.c"],
        ["current.o", "legacy.o", "-o", "result"],
    ] {
        let out = run(&args)?;
        assert!(out.status.success(), "{args:?} {out:?}");
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    assert!(run_native(&dir)?.status.success());
    assert!(!run(&["-std=c42", "-E", "test.c"])?.status.success());
    fs::remove_dir_all(dir)?;
    Ok(())
}
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn run_native(dir: &std::path::Path) -> std::io::Result<std::process::Output> {
    Command::new(dir.join("result")).output()
}
