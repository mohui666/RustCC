//! Test expectations live outside the compiler's feature table. A shared
//! mistake there must not make the corresponding test pass automatically.
use rustcc::{Target, analyze};
use std::{fmt::Write, fs, io::Write as _, process::Command};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

struct Check {
    index: usize,
    line: String,
    issue: Option<String>,
}

// A concurrent fork can briefly inherit an open writer until exec closes
// CLOEXEC descriptors. Retry only an ETXTBSY from process creation. A child
// that started and failed must never be executed again.
fn run_image(cmd: &mut Command) -> std::io::Result<std::process::Output> {
    for shift in 0..8 {
        match cmd.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(1 << shift));
            }
            result => return result,
        }
    }
    cmd.output()
}

fn check(case: usize, row: &str, root: &std::path::Path) -> Result<Check> {
    let fields: Vec<_> = row.split('\t').collect();
    let (feature, clause, expected, source, diagnostic) = match *fields.as_slice() {
        [f, c, "run", src] => (f, c, "run", src, None),
        [f, c, mode @ ("reject" | "warn"), src, d] if !d.is_empty() => (f, c, mode, src, Some(d)),
        _ => return Err(format!("bad row {row}").into()),
    };
    let expect = expected != "reject";
    let source = source.replace("\\n", "\n");
    let outcome = diagnostic.map_or_else(|| expected.to_string(), |d| format!("{expected} `{d}`"));
    let mut table = format!("| {feature} | {clause} | {outcome} |");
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
                    other => issue = Some(format!("-O{level} VM execution {other:?}")),
                }
                let image = program.executable(Target::DEFAULT).map_err(|e| e.message)?;
                assert!(image.len() > 64);
                if Target::NATIVE.is_some() {
                    #[cfg(unix)]
                    use std::os::unix::fs::PermissionsExt;
                    let path = root.join(format!("case-{case}-{level}.exe"));
                    fs::File::create_new(&path)?.write_all(&image)?;
                    #[cfg(unix)]
                    fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
                    let run = run_image(Command::new(&path).current_dir(root).env("TMPDIR", root));
                    fs::remove_file(path)?;
                    let out = run?;
                    if !out.status.success() || !out.stdout.is_empty() {
                        issue = Some(format!("-O{level} native execution {out:?}"));
                    }
                }
            }
            issue
        }
    };

    let result = if issue.is_some() { "FAIL" } else { "PASS" };
    writeln!(table, " {result} |")?;
    Ok(Check {
        index: case,
        line: table,
        issue: issue.map(|reason| format!("{feature} {reason}")),
    })
}

// The two annexes enumerate documentation requirements. Check that each
// number is accounted for once and record a line index, not a pass rate for
// the semantics of those choices. Keep the counts independent of the guide.
#[test]
fn implementation_index() -> Result {
    use std::collections::BTreeMap;
    let mut sections = BTreeMap::new();
    for (i, n) in [2, 12, 2, 14, 4, 13, 2, 2, 7, 1, 11, 55, 6]
        .into_iter()
        .enumerate()
    {
        sections.insert(format!("J.3.{}", i + 2), n);
    }
    sections.insert("J.4".to_owned(), 15);
    let mut items = BTreeMap::new();
    let mut section = "";
    for (i, line) in include_str!("../docs/implementation.md")
        .lines()
        .enumerate()
    {
        if line.starts_with("## ") || line.starts_with("### ") {
            section = line.split_whitespace().nth(1).unwrap_or("");
        }
        let Some(&last) = sections.get(section) else {
            continue;
        };
        let Some(row) = line.strip_prefix("| ") else {
            continue;
        };
        let Some((ids, choice)) = row.split_once(" | ") else {
            continue;
        };
        if !ids.as_bytes()[0].is_ascii_digit() {
            continue;
        }
        assert!(
            !choice.trim_end_matches('|').trim().is_empty(),
            "empty item on line {}",
            i + 1
        );
        for range in ids.split('、') {
            let (a, b) = range.split_once(" 至 ").unwrap_or((range, range));
            let (a, b) = (a.parse::<usize>()?, b.parse::<usize>()?);
            assert!(a >= 1 && a <= b && b <= last, "invalid {section} {range}");
            for k in a..=b {
                assert!(
                    items.insert((section, k), i + 1).is_none(),
                    "duplicate {section} {k}"
                );
            }
        }
    }
    let mut index = String::from("section\titem\tline\n");
    for (section, last) in sections {
        for k in 1..=last {
            let line = items
                .get(&(section.as_str(), k))
                .ok_or_else(|| format!("missing {section} {k}"))?;
            writeln!(index, "{section}\t{k}\t{line}")?;
        }
    }
    if let Some(path) = std::env::var_os("RUSTCC_IMPLEMENTATION_REPORT") {
        fs::write(path, index)?;
    }
    Ok(())
}

#[test]
fn language_matrix() -> Result {
    // Executing a newly signed native image can be much slower than
    // compilation. Use isolated directories for tests that create files
    // and sort the results back into the order of the standard matrix.
    let mut names = std::collections::BTreeSet::new();
    let rows: Vec<_> = include_str!("standards.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    for row in &rows {
        let name = row.split('\t').next().unwrap();
        assert!(names.insert(name), "duplicate {name}");
    }
    let checks = rows.len();
    let workers = std::env::var("RUSTCC_TEST_JOBS")
        .ok()
        .and_then(|s| s.parse::<std::num::NonZeroUsize>().ok())
        .map_or_else(
            || {
                std::thread::available_parallelism()
                    .map_or(1, usize::from)
                    .min(8)
            },
            usize::from,
        )
        .min(checks);
    let queue = std::sync::Mutex::new(rows.into_iter().enumerate());
    let mut results = std::thread::scope(|scope| -> Result<Vec<Check>> {
        let handles: Vec<_> = (0..workers)
            .map(|id| {
                let queue = &queue;
                scope.spawn(move || -> Result<Vec<Check>> {
                    let dir = std::env::temp_dir()
                        .join(format!("rcc-matrix-{}-{id}", std::process::id()));
                    fs::create_dir(&dir)?;
                    let mut results = Vec::new();
                    loop {
                        let next = queue.lock().unwrap().next();
                        let Some((n, row)) = next else { break };
                        results.push(check(n, row, &dir)?);
                    }
                    // A failing file case may leave output behind. Preserve
                    // the actual failure instead of masking it with ENOTEMPTY.
                    if results.iter().any(|c| c.issue.is_some()) {
                        fs::remove_dir_all(dir)?;
                    } else {
                        fs::remove_dir(dir)?;
                    }
                    Ok(results)
                })
            })
            .collect();
        let mut out = Vec::with_capacity(checks);
        for worker in handles {
            out.extend(worker.join().unwrap()?);
        }
        Ok(out)
    })?;
    assert_eq!(checks, results.len());
    results.sort_unstable_by_key(|r| r.index);
    let mut failures = Vec::new();
    let mut table = format!(
        "## RustCC ISO {} checks\n\n| Feature | Clause | Expected | Result |\n|---|---|---|---|\n",
        rustcc::STANDARD.to_uppercase()
    );
    for result in results {
        table.push_str(&result.line);
        if let Some(issue) = result.issue {
            failures.push(issue);
        }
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
        let link = run(&["test.o", "-o", "result.exe"])?;
        assert!(link.status.success(), "{mode} {link:?}");
        if Target::NATIVE.is_some() {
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
fn run_native(dir: &std::path::Path) -> std::io::Result<std::process::Output> {
    run_image(&mut Command::new(dir.join("result.exe")))
}
