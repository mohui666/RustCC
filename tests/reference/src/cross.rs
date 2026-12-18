//! Cross compilation from one validated ISO C89 translation unit per object.
use super::{Options, Result, Stage, Target, run};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
};

impl Options {
    fn cross_clang(&self, root: &Path) -> Command {
        let mut cmd = self.clang();
        cmd.args(["--target=x86_64-linux-musl", "-nostdinc", "-isystem"])
            .arg(root.join("include"))
            .args(["-fno-pic", "-fno-stack-protector", "-mno-red-zone"])
            .args(&self.opt);
        if self.target == Target::RustLinux {
            cmd.arg("-D__RUSTLINUX__=12");
        }
        cmd
    }

    pub(super) fn cross(&self, inputs: &[PathBuf], out: &Path, dir: &Path) -> Result<()> {
        let name = if self.target == Target::RustLinux {
            "rustlinux"
        } else {
            "linux"
        };
        let root = self
            .sysroot
            .as_deref()
            .map(PathBuf::from)
            .or_else(|| env::var_os("RCC_SYSROOT").map(PathBuf::from))
            .unwrap_or_else(|| {
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("target/sysroot")
                    .join(name)
            });
        if !root.join("include/stdio.h").is_file() {
            return Err(format!(
                "missing {name} headers, run ./scripts/sysroot {name} or pass --sysroot DIR"
            )
            .into());
        }
        let mut objects = Vec::new();
        for (idx, input) in inputs.iter().enumerate() {
            if !input.extension().is_some_and(|e| e == "c") {
                objects.push(input.to_path_buf());
                continue;
            }
            let mut cmd = self.cross_clang(&root);
            match self.stage {
                Stage::Preprocess => return run(cmd.arg("-E").arg(input).arg("-o").arg(out)),
                Stage::Check => return run(cmd.arg("-fsyntax-only").arg(input)),
                _ => {}
            }
            let dest = if self.stage == Stage::Executable {
                dir.join(format!("{idx}.o"))
            } else {
                out.to_path_buf()
            };
            let mode = if self.stage == Stage::Assembly {
                "-S"
            } else {
                "-c"
            };
            if self.backend.as_deref() == Some("llvm") {
                run(cmd.arg(mode).arg(input).arg("-o").arg(&dest))?;
            } else {
                run(cmd.arg("-fsyntax-only").arg(input))?;
                let pp = dir.join(format!("{idx}.i"));
                run(self
                    .cross_clang(&root)
                    .args(["-E", "-P"])
                    .arg(input)
                    .arg("-o")
                    .arg(&pp))?;
                let text = fs::read(&pp)?;
                fs::write(&pp, protect_identifiers(&text))?;
                let mut args: Vec<String> = ["ccc-x86", "-undef", "-nostdinc", "-std=c89", mode]
                    .into_iter()
                    .map(String::from)
                    .collect();
                if let Some(level) = &self.opt {
                    args.push(level.to_owned());
                }
                if self.flags.iter().any(|s| s == "-g") {
                    args.push("-g".into());
                }
                args.extend([
                    pp.to_str().ok_or("non-UTF8 temp name")?.into(),
                    "-o".into(),
                    dest.to_str().ok_or("non-UTF8 output")?.into(),
                ]);
                // Recursive declarators can exceed the platform's default stack.
                thread::Builder::new()
                    .stack_size(64 << 20)
                    .spawn(move || {
                        let mut driver = ccc::driver::Driver::new();
                        driver.parse_cli_args(&args)?;
                        driver.run()
                    })?
                    .join()
                    .map_err(|_| "CCC worker failed")??;
            }
            objects.push(dest);
        }
        if self.stage == Stage::Executable {
            let mut link = Command::new(env::var_os("RCC_LD").unwrap_or_else(|| "ld.lld".into()));
            link.args([
                "-static",
                "-m",
                "elf_x86_64",
                "--gc-sections",
                "-z",
                "noexecstack",
            ]);
            if self.target == Target::RustLinux {
                link.arg("-T").arg(root.join("guest.ld"));
            }
            run(link
                .arg(root.join("lib/crt1.o"))
                .args(objects)
                .arg(root.join("lib/libc.a"))
                .arg("-o")
                .arg(out))?;
        }
        Ok(())
    }
}

// CCC reserves some later keywords even in C89 mode. Rename whole tokens
// consistently across units. Leave literals, escapes and longer names intact.
fn protect_identifiers(src: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        let start = i;
        let first = src[i];
        i += 1;
        if matches!(first, b'\'' | b'"') {
            while i < src.len() {
                let byte = src[i];
                i += 1;
                if byte == first {
                    break;
                }
                if byte == b'\\' && i < src.len() {
                    i += 1;
                }
            }
        } else if first.is_ascii_alphanumeric() || first == b'_' {
            while i < src.len() && (src[i].is_ascii_alphanumeric() || src[i] == b'_') {
                i += 1;
            }
            if matches!(&src[start..i], b"restrict" | b"inline" | b"static_assert") {
                out.extend_from_slice(b"__rustcc_c89_");
            }
        }
        out.extend_from_slice(&src[start..i]);
    }
    out
}
