//! RustCC. Keep command parsing, backend selection and output publication separate.
mod cross;
mod tune;

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const USAGE: &str = "RustCC 1.0.0 — C89
rcc [--target native|linux|rustlinux] [--backend ccc|llvm] [OPTIONS] FILE... [-o OUT]
  -E, -S, -c, -fsyntax-only     preprocess, assemble to text, emit object, check
  -std=c89, -ansi                strict C89 (default)
  -I DIR, -D NAME[=VALUE], -U NAME, -O0..3, -Os, -g, -Wall, -Wextra, -Werror
  --sysroot DIR                 override the cross-target runtime directory
  --tune FILE... -o OUT [-- ARG...]
      Execute trusted, deterministic native programs repeatedly to select a build.
      Requires exit 0. Inherits your permissions. stdin is closed.";

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Target {
    Native,
    Linux,
    RustLinux,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Stage {
    Executable,
    Object,
    Assembly,
    Preprocess,
    Check,
}

struct Options {
    target: Target,
    stage: Stage,
    backend: Option<String>,
    sysroot: Option<PathBuf>,
    flags: Vec<String>,
    inputs: Vec<PathBuf>,
    output: Option<PathBuf>,
    opt: Option<String>,
    tuning: Option<Vec<String>>,
}

impl Options {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self> {
        let mut opts = Self {
            target: Target::Native,
            stage: Stage::Executable,
            backend: None,
            sysroot: None,
            flags: vec![],
            inputs: vec![],
            output: None,
            opt: None,
            tuning: None,
        };
        while let Some(s) = args.next() {
            let mut value = || {
                args.next()
                    .ok_or_else(|| format!("missing argument for {s}"))
            };
            match s.as_str() {
                "--target" => {
                    opts.target = match value()?.as_str() {
                        "native" => Target::Native,
                        "linux" => Target::Linux,
                        "rustlinux" => Target::RustLinux,
                        v => return Err(format!("unknown target {v}").into()),
                    }
                }
                "--sysroot" => opts.sysroot = Some(value()?.into()),
                "--backend" => opts.backend = Some(value()?),
                "--tune" => opts.tuning = Some(vec![]),
                "--" => {
                    *opts.tuning.as_mut().ok_or("-- requires --tune")? = args.collect();
                    break;
                }
                "-E" | "-S" | "-c" | "-fsyntax-only" => {
                    if opts.stage != Stage::Executable {
                        return Err("choose one output stage".into());
                    }
                    opts.stage = match s.as_str() {
                        "-E" => Stage::Preprocess,
                        "-S" => Stage::Assembly,
                        "-c" => Stage::Object,
                        _ => Stage::Check,
                    };
                }
                "-std=c89" | "-std=c90" | "-ansi" | "-pedantic-errors" | "-lm" => {}
                "-o" => opts.output = Some(value()?.into()),
                "-I" | "-D" | "-U" => opts.flags.push(format!("{s}{}", value()?)),
                "-O0" | "-O1" | "-O2" | "-O3" | "-Os" => opts.opt = Some(s),
                "-g" | "-Wall" | "-Wextra" | "-Werror" | "-pedantic" => opts.flags.push(s),
                _ if s.starts_with("-I") || s.starts_with("-D") || s.starts_with("-U") => {
                    opts.flags.push(s)
                }
                _ if s.starts_with(['-', '@']) => {
                    return Err(format!("unknown argument {s}").into());
                }
                _ => opts.inputs.push(s.into()),
            }
        }
        if opts.inputs.is_empty() {
            return Err("missing input file".into());
        }
        if opts.stage != Stage::Executable
            && opts.inputs.len() != 1
            && (opts.output.is_some() || matches!(opts.stage, Stage::Preprocess | Stage::Check))
        {
            return Err("this stage requires one input or separate outputs".into());
        }
        if opts.stage == Stage::Check && opts.output.is_some() {
            return Err("syntax checks do not write output".into());
        }
        if opts.tuning.is_some()
            && (opts.target != Target::Native
                || opts.stage != Stage::Executable
                || opts.opt.is_some())
        {
            return Err("--tune selects its own optimization levels for native executables".into());
        }
        match (opts.target, opts.backend.as_deref()) {
            (_, None | Some("llvm")) | (Target::Linux | Target::RustLinux, Some("ccc")) => {}
            _ => return Err("native supports llvm, cross targets support ccc or llvm".into()),
        }
        if opts.sysroot.is_some() && opts.target == Target::Native {
            return Err("--sysroot is for cross targets".into());
        }
        for p in &opts.inputs {
            if !p.is_file() {
                return Err(format!("cannot read {}", p.display()).into());
            }
            match p.extension().and_then(|s| s.to_str()) {
                Some("c") => {}
                Some("o" | "a") if opts.stage == Stage::Executable => {}
                _ => return Err(format!("unsupported input {}", p.display()).into()),
            }
        }
        Ok(opts)
    }

    fn clang(&self) -> Command {
        let mut cmd = Command::new(env::var_os("RCC_CLANG").unwrap_or_else(|| "clang".into()));
        cmd.args([
            "-std=c89",
            "-pedantic-errors",
            "-Wno-strict-prototypes",
            "-Wno-deprecated-non-prototype",
            "-Wno-unknown-warning-option",
            "-Wno-trigraphs",
            "-Wno-newline-eof",
            "-ffp-contract=off",
        ])
        .args(&self.flags);
        cmd
    }
    fn native(&self, inputs: &[PathBuf], out: &Path, extra: &[&str]) -> Result<()> {
        let mut cmd = self.clang();
        cmd.args(&self.opt).args(extra);
        match self.stage {
            Stage::Executable => {}
            Stage::Preprocess => {
                cmd.arg("-E");
            }
            Stage::Check => {
                cmd.arg("-fsyntax-only");
            }
            Stage::Object => {
                cmd.arg("-c");
            }
            Stage::Assembly => {
                cmd.arg("-S");
            }
        }
        cmd.args(inputs);
        if self.stage == Stage::Executable {
            cmd.arg("-lm");
        }
        if self.stage != Stage::Check {
            cmd.arg("-o").arg(out);
        }
        run(&mut cmd)
    }
    fn build(&self, inputs: &[PathBuf], out: &Path, dir: &Path) -> Result<()> {
        match self.target {
            Target::Native => match &self.tuning {
                Some(args) => tune::select(self, args, out, dir),
                None => self.native(inputs, out, &[]),
            },
            _ => self.cross(inputs, out, dir),
        }
    }

    fn compile(&self) -> Result<()> {
        let mut outputs = Vec::new();
        let unit = matches!(self.stage, Stage::Object | Stage::Assembly);
        let mut pending = Vec::new();
        for inputs in self.inputs.chunks(if unit { 1 } else { self.inputs.len() }) {
            let output = match &self.output {
                Some(p) => p.to_path_buf(),
                None if unit => Path::new(inputs[0].file_name().ok_or("missing input name")?)
                    .with_extension(if self.stage == Stage::Object {
                        "o"
                    } else {
                        "s"
                    }),
                None if matches!(self.stage, Stage::Preprocess | Stage::Check) => {
                    PathBuf::from("-")
                }
                None => PathBuf::from("a.out"),
            };
            if output == Path::new("-") {
                if !matches!(self.stage, Stage::Preprocess | Stage::Check) {
                    return Err("stdout only supports -E".into());
                }
                return self.build(inputs, &output, tempfile::tempdir()?.path());
            }
            let parent = output
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
                .canonicalize()?;
            let dest = parent.join(output.file_name().ok_or("invalid output path")?);
            if dest.exists()
                && (!dest.is_file()
                    || self
                        .inputs
                        .iter()
                        .any(|i| i.canonicalize().ok() == dest.canonicalize().ok()))
            {
                return Err(format!("refusing to replace {}", dest.display()).into());
            }
            if outputs.contains(&dest) {
                return Err("two sources produce the same output name".into());
            }
            let tmp = tempfile::Builder::new()
                .prefix(".rcc-")
                .tempdir_in(parent)?;
            let product = tmp.path().join("product");
            self.build(inputs, &product, tmp.path())?;
            outputs.push(dest);
            pending.push((product, tmp));
        }
        for ((product, _tmp), dest) in pending.into_iter().zip(outputs) {
            fs::rename(product, dest)?;
        }
        Ok(())
    }
}

fn run(cmd: &mut Command) -> Result<()> {
    let tool = cmd.get_program().to_string_lossy().into_owned();
    let status = cmd
        .status()
        .map_err(|e| io::Error::new(e.kind(), format!("cannot run {tool}: {e}")))?;
    if !status.success() {
        return Err(format!("{tool} failed ({status})").into());
    }
    Ok(())
}
fn entry() -> Result<()> {
    let mut args = env::args().skip(1).peekable();
    match args.peek().map(String::as_str) {
        Some("-h" | "--help") => println!("{USAGE}"),
        Some("--version") => println!("RustCC {} (C89)", env!("CARGO_PKG_VERSION")),
        _ => Options::parse(args)?.compile()?,
    }
    Ok(())
}
fn main() -> ExitCode {
    match entry() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rcc: {e}");
            ExitCode::FAILURE
        }
    }
}
