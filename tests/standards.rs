//! Test expectations live outside the compiler's feature table. A shared
//! mistake there must not make the corresponding test pass automatically.
use rustcc::{Target, analyze};
use std::{fmt::Write, fs, process::Command};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[test]
fn language_matrix() -> Result {
    let mut failures = Vec::new();
    let mut checks = 0;
    let mut table = format!(
        "## RustCC ISO {} checks\n\n| Feature | Clause | Expected | Result |\n|---|---|---|---|\n",
        rustcc::STANDARD.to_uppercase()
    );
    let mut names = std::collections::BTreeSet::new();
    for row in include_str!("standards.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
    {
        let fields: Vec<_> = row.split('\t').collect();
        let (feature, clause, expected, source, diagnostic) = match *fields.as_slice() {
            [f, c, "run", src] => (f, c, "run", src, None),
            [f, c, mode @ ("reject" | "warn"), src, d] if !d.is_empty() => {
                (f, c, mode, src, Some(d))
            }
            _ => return Err(format!("bad row {row}").into()),
        };
        assert!(names.insert(feature), "duplicate {feature}");
        let expect = expected != "reject";
        let source = source.replace("\\n", "\n");
        let outcome =
            diagnostic.map_or_else(|| expected.to_string(), |d| format!("{expected} `{d}`"));
        write!(table, "| {feature} | {clause} | {outcome} |")?;
        checks += 1;
        let mut result = "PASS";
        let issue = match analyze(&source) {
            Ok(_) if !expect => Some("unexpected acceptance".into()),
            Err(e) if expect => Some(e.render(feature, &source)),
            Err(e) if !e.message.contains(diagnostic.unwrap()) => {
                Some(format!("wrong diagnostic: {}", e.message))
            }
            Err(_) => None,
            Ok(mut program) => {
                let mut issue = None;
                let warnings = program.take_warnings();
                match (diagnostic, warnings.as_slice()) {
                    (None, []) => {}
                    (Some(msg), [w]) if w.message.contains(msg) => {}
                    _ => {
                        issue = Some(format!(
                            "expected {diagnostic:?}, got warnings {warnings:?}"
                        ))
                    }
                }
                for level in 0..=2 {
                    if level == 1 {
                        program.optimize();
                    } else if level == 2 {
                        program.optimize_size_and_calls();
                    }
                    match program.run() {
                        Ok((0, output)) if output.is_empty() => {}
                        other => issue = Some(format!("VM execution {other:?}")),
                    }
                    let image = program.executable(Target::DEFAULT).map_err(|e| e.message)?;
                    assert!(image.len() > 64);
                    #[cfg(any(
                        all(
                            target_os = "linux",
                            any(target_arch = "x86_64", target_arch = "aarch64")
                        ),
                        all(target_os = "macos", target_arch = "aarch64")
                    ))]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let path = std::env::temp_dir()
                            .join(format!("rcc-matrix-{}-{checks}", std::process::id()));
                        fs::File::create_new(&path)?;
                        fs::write(&path, image)?;
                        fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
                        let run = Command::new(&path).output();
                        fs::remove_file(path)?;
                        let out = run?;
                        if !out.status.success() || !out.stdout.is_empty() {
                            issue = Some(format!("native execution {out:?}"));
                        }
                    }
                }
                issue
            }
        };
        if let Some(reason) = issue {
            failures.push(format!("{feature} {reason}"));
            result = "FAIL";
        }
        write!(table, " {result} |")?;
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
fn cli_current_and_objects() -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-current-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let run = |args: &[&str]| {
        Command::new(
            std::env::var_os("RUSTCC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_rcc").into()),
        )
        .current_dir(&dir)
        .args(args)
        .env_clear()
        .env("PATH", "/no-tools")
        .output()
    };
    let nested = dir.join("nested");
    fs::create_dir(&nested)?;
    fs::write(nested.join("resource.c"), include_str!("resource.c"))?;
    fs::write(nested.join("resource.h"), include_str!("resource.h"))?;
    fs::write(nested.join("bytes.bin"), [0, 255, 128, 42])?;
    let resource_path = nested.join("resource.c");
    let resource = run(&["-O2", "--run", resource_path.to_str().unwrap()])?;
    assert!(resource.status.success(), "{resource:?}");
    assert_eq!(resource.stdout, b"Resource OK\n");
    fs::write(dir.join("test.c"), include_str!("current.c"))?;
    for mode in ["-pedantic-errors", "-std=c23"] {
        let version = rustcc::VERSION.trim_end_matches('L');
        let flag = mode;
        let out = run(&[flag, "-O2", "--run", "test.c"])?;
        assert!(out.status.success(), "{mode} {out:?}");
        assert!(out.stderr.is_empty(), "{mode} {out:?}");
        assert_eq!(out.stdout, format!("{version} OK\n").as_bytes());
        let obj = run(&[flag, "-c", "test.c"])?;
        assert!(obj.status.success(), "{mode} {obj:?}");
        let link = run(&["test.o", "-o", "result"])?;
        assert!(link.status.success(), "{mode} {link:?}");
        #[cfg(any(
            all(
                target_os = "linux",
                any(target_arch = "x86_64", target_arch = "aarch64")
            ),
            all(target_os = "macos", target_arch = "aarch64")
        ))]
        {
            let native = run_native(&dir)?;
            assert!(native.status.success());
            assert_eq!(native.stdout, out.stdout);
        }
    }
    for flag in [
        "-std=c89",
        "-std=c99",
        "-std=c11",
        "-std=c17",
        "-std=gnu23",
        "-ansi",
        "-std=c42",
    ] {
        assert!(!run(&[flag, "-E", "test.c"])?.status.success());
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}
#[cfg(any(
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ),
    all(target_os = "macos", target_arch = "aarch64")
))]
fn run_native(dir: &std::path::Path) -> std::io::Result<std::process::Output> {
    Command::new(dir.join("result")).output()
}
