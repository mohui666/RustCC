//! Offline tuning for deterministic, trusted, non-interactive workloads.
use super::{Options, Result, run};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

struct Candidate {
    path: PathBuf,
    name: &'static str,
    samples: Vec<Duration>,
}
#[derive(PartialEq)]
struct Answer {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn measure(path: &Path, args: &[String], profile: Option<&Path>) -> Result<(Answer, Duration)> {
    let mut cmd = Command::new(path);
    cmd.args(args).stdin(Stdio::null());
    if let Some(raw) = profile {
        cmd.env("LLVM_PROFILE_FILE", raw);
    }
    let start = Instant::now();
    let output = cmd.output()?;
    let elapsed = start.elapsed();
    if !output.status.success() {
        return Err(format!("trial exited with {}", output.status).into());
    }
    Ok((
        Answer {
            stdout: output.stdout,
            stderr: output.stderr,
        },
        elapsed,
    ))
}
fn median(times: &mut [Duration]) -> Duration {
    times.sort_unstable();
    times[times.len() / 2]
}
fn cpu() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "-mcpu=native"
    } else {
        "-march=native"
    }
}

fn train(opts: &Options, args: &[String], dir: &Path, reference: &Answer) -> Result<String> {
    let exe = dir.join("training");
    let raw = dir.join("training.profraw");
    let data = dir.join("training.profdata");
    opts.native(
        &opts.inputs,
        &exe,
        &["-O3", cpu(), "-fprofile-instr-generate"],
    )?;
    if &measure(&exe, args, Some(&raw))?.0 != reference {
        return Err("training output differs".into());
    }
    let mut tool =
        Command::new(env::var_os("RCC_PROFDATA").unwrap_or_else(|| "llvm-profdata".into()));
    run(tool.arg("merge").arg(&raw).arg("-o").arg(&data))?;
    Ok(format!("-fprofile-instr-use={}", data.display()))
}

pub(super) fn select(opts: &Options, args: &[String], out: &Path, dir: &Path) -> Result<()> {
    let start = Instant::now();
    let baseline = dir.join("baseline");
    opts.native(&opts.inputs, &baseline, &["-O3", cpu()])?;
    let (reference, _) = measure(&baseline, args, None)?;
    if measure(&baseline, args, None)?.0 != reference {
        return Err("baseline output is not deterministic".into());
    }
    let mut pool = vec![Candidate {
        path: baseline,
        name: "O3-native",
        samples: vec![],
    }];
    let mut variants: Vec<(&str, Vec<&str>)> = vec![
        ("O2", vec!["-O2", cpu()]),
        ("compact", vec!["-Os", cpu()]),
        (
            "unroll",
            vec!["-O3", cpu(), "-mllvm", "-unroll-threshold=1024"],
        ),
        (
            "scalar",
            vec!["-O3", cpu(), "-fno-vectorize", "-fno-slp-vectorize"],
        ),
        (
            "interleave",
            vec!["-O3", cpu(), "-mllvm", "-force-vector-interleave=4"],
        ),
        (
            "wide-unroll",
            vec!["-O3", cpu(), "-mllvm", "-unroll-threshold=2048"],
        ),
        (
            "interleave8",
            vec!["-O3", cpu(), "-mllvm", "-force-vector-interleave=8"],
        ),
        ("no-unroll", vec!["-O3", cpu(), "-fno-unroll-loops"]),
        ("thin-lto", vec!["-O3", cpu(), "-flto=thin"]),
    ];
    // Probe the installed LLVM build. Only exercise supported loop passes.
    let mut probe = opts.clang();
    let features = probe
        .args([
            "-O3",
            "-mllvm",
            "--help-hidden",
            "-x",
            "c",
            "-c",
            "-",
            "-o",
            "/dev/null",
        ])
        .stdin(Stdio::null())
        .output()?;
    let help = String::from_utf8_lossy(&features.stdout);
    if help.contains("--enable-unroll-and-jam") {
        variants.push((
            "jam",
            vec![
                "-O3",
                cpu(),
                "-mllvm",
                "-enable-unroll-and-jam",
                "-mllvm",
                "-unroll-and-jam-count=4",
            ],
        ));
    }
    let prof = train(opts, args, dir, &reference);
    match &prof {
        Ok(flag) => {
            variants.push(("PGO", vec!["-O3", cpu(), flag]));
            variants.push((
                "PGO-unroll",
                vec!["-O3", cpu(), flag, "-mllvm", "-unroll-threshold=1024"],
            ));
        }
        Err(e) => eprintln!("rcc: skipping PGO: {e}"),
    }
    let gcc = env::var_os("RCC_GCC").unwrap_or_else(|| "gcc".into());
    if Command::new(&gcc)
        .arg("--version")
        .output()
        .is_ok_and(|version| {
            version.status.success() && !String::from_utf8_lossy(&version.stdout).contains("clang")
        })
    {
        variants.extend([
            ("gcc-native", vec!["-O3", cpu()]),
            ("gcc-unroll", vec!["-O3", cpu(), "-funroll-loops"]),
            ("gcc-lto", vec!["-O3", cpu(), "-flto"]),
        ]);
    }
    // Concurrent compiles are bounded. Never time a candidate while a build is running.
    let jobs = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let mut compiled = Vec::new();
    for chunk in variants.chunks(jobs) {
        std::thread::scope(|scope| {
            let mut workers = Vec::new();
            for &(name, ref flags) in chunk {
                let path = dir.join(name);
                let gcc = &gcc;
                workers.push((
                    name,
                    scope.spawn(move || -> Result<PathBuf> {
                        if name.starts_with("gcc-") {
                            run(Command::new(gcc)
                                .args(["-std=c89", "-pedantic-errors", "-ffp-contract=off"])
                                .args(&opts.flags)
                                .args(flags)
                                .args(&opts.inputs)
                                .arg("-lm")
                                .arg("-o")
                                .arg(&path))?;
                        } else {
                            opts.native(&opts.inputs, &path, flags)?;
                        }
                        Ok(path)
                    }),
                ));
            }
            for (name, worker) in workers {
                match worker.join() {
                    Ok(Ok(path)) => compiled.push((name, path)),
                    Ok(Err(e)) => eprintln!("rcc: skipping {name}: {e}"),
                    Err(_) => eprintln!("rcc: {name} worker failed"),
                }
            }
        });
    }
    for (name, path) in compiled {
        if !matches!(measure(&path,args,None),Ok((answer,_)) if answer==reference) {
            eprintln!("rcc: rejected {name} during validation");
            continue;
        }
        pool.push(Candidate {
            path,
            name,
            samples: vec![],
        });
    }

    // Rotate the starting point. No trial output is reused as a timed sample.
    for round in 0..7 {
        let count = pool.len();
        for n in 0..count {
            let c = &mut pool[(n + round) % count];
            match measure(&c.path, args, None) {
                Ok((answer, elapsed)) if answer == reference => c.samples.push(elapsed),
                _ if c.name == "O3-native" => return Err("unstable baseline".into()),
                _ => {}
            }
        }
    }
    let base = median(&mut pool[0].samples);
    let mut winner = 0;
    let mut best = base;
    for (i, c) in pool.iter_mut().enumerate() {
        if c.samples.len() != 7 {
            eprintln!("rcc: rejected {} during timing", c.name);
            continue;
        }
        let m = median(&mut c.samples);
        eprintln!(
            "{:>14}  {:9.3} ms  {:6.3}x",
            c.name,
            m.as_secs_f64() * 1000.,
            base.as_secs_f64() / m.as_secs_f64()
        );
        if m < best {
            best = m;
            winner = i;
        }
    }
    // Require a fresh paired confirmation before accepting a marginal speedup.
    if winner != 0 {
        let mut paired = [Vec::new(), Vec::new()];
        for round in 0..5 {
            for offset in 0..2 {
                let slot = (round + offset) % 2;
                let (a, t) = measure(&pool[slot * winner].path, args, None)?;
                if a != reference {
                    return Err("confirmation output differs".into());
                }
                paired[slot].push(t);
            }
        }
        let old = median(&mut paired[0]);
        let new = median(&mut paired[1]);
        eprintln!(
            "confirmation: {:.3}x",
            old.as_secs_f64() / new.as_secs_f64()
        );
        if new >= old.mul_f64(0.98) {
            winner = 0;
        }
    }
    fs::rename(&pool[winner].path, out)?;
    eprintln!(
        "selected {} in {:.2}s",
        pool[winner].name,
        start.elapsed().as_secs_f64()
    );
    Ok(())
}
