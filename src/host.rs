use rustcc::Target;
use std::{
    env, fs,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn publish(input: &Path, dest: &Path, bytes: &[u8]) -> Result<()> {
    if dest.exists() && (!dest.is_file() || dest.canonicalize()? == input.canonicalize()?) {
        return Err("rcc: refusing to overwrite input or non-file".into());
    }
    let tmp = dest.with_file_name(format!(".rcc-{}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o755)
        .open(&tmp)?;
    if let Err(e) = file.write_all(bytes).and_then(|_| fs::rename(&tmp, dest)) {
        fs::remove_file(tmp)?;
        return Err(e.into());
    }
    Ok(())
}
pub fn entry() -> Result<u8> {
    let mut args = env::args().skip(1);
    let mut input = None;
    let mut output = None;
    let mut target = Target::Linux;
    let mut mode = None;
    let mut optimize = true;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" => {
                println!("RustCC {} (independent)", env!("CARGO_PKG_VERSION"));
                return Ok(0);
            }
            "--help" | "-h" => {
                println!(
                    "rcc [--target linux|rustlinux] [-O0|-O1] source.c [-o a.out]\nrcc [--run|--emit-ir|-fsyntax-only] source.c\n--run interprets IR on the host. Both executable targets are x86-64 ELF."
                );
                return Ok(0);
            }
            "--target" => {
                target = match args.next().as_deref() {
                    Some("linux") => Target::Linux,
                    Some("rustlinux") => Target::RustLinux,
                    _ => return Err("rcc: expected linux or rustlinux".into()),
                }
            }
            "--run" | "--emit-ir" | "-fsyntax-only" => {
                if mode.replace(arg).is_some() {
                    return Err("rcc: choose one action".into());
                }
            }
            "-o" => output = Some(args.next().ok_or("rcc: missing output name")?),
            "-O0" => optimize = false,
            "-O1" => optimize = true,
            _ if arg.starts_with('-') => return Err(format!("rcc: unknown option {arg}").into()),
            _ => {
                if input.replace(arg).is_some() {
                    return Err("rcc: one C source file per invocation".into());
                }
            }
        }
    }
    if mode.is_some() && output.is_some() {
        return Err("rcc: -o is only supported for executables".into());
    }
    let input = input.ok_or("rcc: expected a C source file, see --help")?;
    let source = fs::read_to_string(&input).map_err(|e| format!("{input}: {e}"))?;
    let diagnostic = |e: rustcc::Diagnostic| e.render(&input, &source);
    let mut program = rustcc::analyze(&source).map_err(diagnostic)?;
    if optimize {
        program.optimize();
    }
    match mode.as_deref() {
        Some("--run") => {
            let (code, stdout) = program.run().map_err(diagnostic)?;
            io::stdout().write_all(&stdout)?;
            return Ok(code as u8);
        }
        Some("--emit-ir") => println!("{}", program.ir()),
        Some("-fsyntax-only") => {}
        _ => {
            let bytes = program.executable(target).map_err(diagnostic)?;
            publish(
                Path::new(&input),
                Path::new(output.as_deref().unwrap_or("a.out")),
                &bytes,
            )?;
        }
    }
    Ok(0)
}
