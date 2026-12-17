//! Tune on seed 42. Compare fresh processes on an independent seed.
use std::{env, fs, path::Path, process::Command, time::Instant};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn main() -> Result<()> {
    let root = Path::new("target/bench");
    fs::create_dir_all(root)?;
    let cpu = if cfg!(target_arch = "aarch64") {
        "-mcpu=native"
    } else {
        "-march=native"
    };
    let source = "examples/kernels.c";
    let clang = env::var("RCC_CLANG").unwrap_or_else(|_| "clang".into());
    let gcc = env::var("RCC_GCC").unwrap_or_else(|_| "gcc".into());
    let mut bins = Vec::new();
    for (name, cc) in [("clang", clang), ("gcc", gcc)] {
        let version = Command::new(&cc).arg("--version").output();
        if name == "gcc"
            && version.as_ref().map_or(true, |o| {
                String::from_utf8_lossy(&o.stdout).contains("clang")
            })
        {
            eprintln!("no separate GCC installed");
            continue;
        }
        let v = version?;
        println!(
            "{}",
            String::from_utf8_lossy(&v.stdout)
                .lines()
                .next()
                .unwrap_or("?")
        );
        let bin = root.join(name);
        let mut times = Vec::new();
        for _ in 0..3 {
            let start = Instant::now();
            let status = Command::new(&cc)
                .args([
                    "-O3",
                    cpu,
                    "-ffp-contract=off",
                    "-std=c89",
                    source,
                    "-lm",
                    "-o",
                ])
                .arg(&bin)
                .status()?;
            if !status.success() {
                return Err("baseline build failed".into());
            }
            times.push(start.elapsed());
        }
        times.sort();
        println!("{name} build {:.2} ms", times[1].as_secs_f64() * 1000.);
        bins.push((name, bin));
    }
    for task in ["mat", "hash", "prime"] {
        let bin = root.join(task);
        let start = Instant::now();
        if !Command::new("target/release/rcc")
            .args(["--tune", source, "-o"])
            .arg(&bin)
            .args(["--", task, "42"])
            .status()?
            .success()
        {
            return Err("tuning failed".into());
        }
        println!("{task} tuning {:.2} s", start.elapsed().as_secs_f64());
        bins.push(("rcc", bin));
        let mut samples = vec![vec![]; bins.len()];
        let mut expected = None;
        for round in 0..16 {
            for i in 0..bins.len() {
                let idx = (i + round) % bins.len();
                let start = Instant::now();
                let run = Command::new(&bins[idx].1).args([task, "9173"]).output()?;
                let elapsed = start.elapsed();
                if !run.status.success() || !run.stderr.is_empty() || run.stdout.is_empty() {
                    return Err("execution failed".into());
                }
                if expected.as_ref().is_some_and(|v| v != &run.stdout) {
                    return Err("checksum mismatch".into());
                }
                expected = Some(run.stdout);
                if round > 0 {
                    samples[idx].push(elapsed);
                }
            }
        }
        print!(
            "{task} checksum {} ",
            String::from_utf8(expected.ok_or("no output")?)?.trim()
        );
        for ((name, _), times) in bins.iter().zip(samples.iter_mut()) {
            times.sort();
            print!(" {name} {:.3} ms", times[7].as_secs_f64() * 1000.);
        }
        println!();
        bins.pop();
    }
    Ok(())
}
