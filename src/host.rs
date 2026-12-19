mod clock;
use rustcc::Target;
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn publish(inputs: &[String], dest: &Path, bytes: &[u8], executable: bool) -> Result<()> {
    if dest.exists() {
        let path = dest.canonicalize()?;
        if !dest.is_file()
            || inputs
                .iter()
                .any(|name| fs::canonicalize(name).is_ok_and(|p| p == path))
        {
            return Err("rcc: refusing to overwrite input or non-file".into());
        }
    }
    let tmp = dest.with_file_name(format!(".rcc-{}.tmp", std::process::id()));
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(if executable { 0o755 } else { 0o644 });
    }
    #[cfg(not(unix))]
    let _ = executable;
    let mut file = options.open(&tmp)?;
    let written = file.write_all(bytes);
    drop(file);
    if let Err(e) = written.and_then(|_| fs::rename(&tmp, dest)) {
        fs::remove_file(tmp)?;
        return Err(e.into());
    }
    Ok(())
}
pub fn entry() -> Result<u8> {
    let mut args = env::args().skip(1);
    let mut inputs = Vec::new();
    let mut defines = String::new();
    let mut includes = Vec::new();
    let mut argv = Vec::new();
    let mut output = None;
    let mut target = Target::DEFAULT;
    let mut mode = None;
    let mut level = 1;
    while let Some(arg) = args.next() {
        if rustcc::standard_option(&arg).map_err(|e| e.message)? {
            continue;
        }
        match arg.as_str() {
            "--list-features" => {
                println!("ISO {} ({})", rustcc::STANDARD, rustcc::VERSION);
                println!("clause\texpectation\tcase");
                print!(
                    "{}",
                    include_str!(concat!(env!("OUT_DIR"), "/features.tsv"))
                );
                return Ok(0);
            }
            "--version" => {
                println!("RustCC {} (independent)", env!("CARGO_PKG_VERSION"));
                return Ok(0);
            }
            "--help" | "-h" => {
                println!(
                    "rcc [--target TARGET] [-std=c23] [-pedantic-errors] [-O0|-O1|-O2] [-E|-c|-S] [-I dir] [-Dname=value] [-Uname] source.c ... [-o a.out]\nrcc [--run|--emit-ir|-fsyntax-only|-E] source.c ... [-- program arguments]\n--run interprets IR on the host. --list-targets lists CPU and system pairs. Use --print-target to show the selected target.\n--list-features lists ISO test cases and expectations."
                );
                return Ok(0);
            }
            "--print-target" => {
                println!("{}", target.name());
                return Ok(0);
            }
            "--list-targets" => {
                for t in Target::ALL {
                    println!("{}", t.name());
                }
                return Ok(0);
            }
            "--target" => {
                target = Target::parse(&args.next().ok_or("rcc: missing target")?)
                    .map_err(|e| e.message)?
            }
            _ if arg.starts_with("--target=") => {
                target = Target::parse(&arg[9..]).map_err(|e| e.message)?
            }
            "-E" | "-c" | "-S" | "--run" | "--emit-ir" | "-fsyntax-only" => {
                if mode.replace(arg).is_some() {
                    return Err("rcc: choose one action".into());
                }
            }
            "-o" => output = Some(args.next().ok_or("rcc: missing output name")?),
            "-O0" => level = 0,
            "-O1" => level = 1,
            "-O2" => level = 2,
            "--" => {
                argv.extend(args);
                break;
            }
            _ if arg.starts_with("-I") || arg.starts_with("-D") || arg.starts_with("-U") => {
                let value = if arg.len() > 2 {
                    arg[2..].to_owned()
                } else {
                    args.next().ok_or("missing option argument")?
                };
                match &arg[..2] {
                    "-I" => includes.push(value),
                    "-U" => defines.push_str(&format!("#undef {value}\n")),
                    _ => {
                        let (key, val) = value.split_once('=').unwrap_or((&value, "1"));
                        defines.push_str(&format!("#define {key} {val}\n"));
                    }
                }
            }
            _ if arg.starts_with('-') => return Err(format!("rcc: unknown option {arg}").into()),
            _ => inputs.push(arg),
        }
    }
    if matches!(
        mode.as_deref(),
        Some("--run" | "-fsyntax-only" | "--emit-ir")
    ) && output.is_some()
    {
        return Err("rcc: -o is only supported for executables".into());
    }
    if inputs.is_empty() {
        return Err("rcc: expected a C source file, see --help".into());
    }
    if !argv.is_empty() && mode.as_deref() != Some("--run") {
        return Err("rcc: program arguments require --run".into());
    }

    let mut warnings = Vec::new();
    let optimize = level != 0;
    let mut units = Vec::new();
    let mut objects = Vec::new();
    let mut printed = String::new();
    let mut sources = Vec::new();
    let mut start = 0;
    for input in &inputs {
        if input.ends_with(".o") || input.ends_with(".obj") {
            if mode.is_some() {
                return Err("rcc: object inputs require linking".into());
            }
            objects.push(fs::read(input)?);
            continue;
        }
        let source = fs::read_to_string(input).map_err(|e| format!("{input}: {e}"))?;
        let mut pp = rustcc::Preprocessor::for_target(target).map_err(|e| e.message)?;
        pp.includes.clone_from(&includes);

        pp.process(&defines, "<command>")
            .map_err(|e| e.render("<command>", &defines))?;
        let mut words = pp
            .process(&source, input)
            .map_err(|e| e.render(input, &source))?;
        for w in pp.warnings {
            eprintln!("{}", w.render_as(input, &source, "warning"));
        }
        if mode.as_deref() == Some("-E") {
            printed.push_str(
                &words
                    .iter()
                    .map(|w| w.s.original())
                    .collect::<Vec<_>>()
                    .join(" "),
            );
            printed.push('\n');
            continue;
        }
        for w in &mut words {
            w.at = start + w.at.min(source.len());
        }
        units.push(words);
        let end = start + source.len() + 1;
        sources.push((start, input, source));
        start = end;
    }
    if mode.as_deref() == Some("-E") {
        if let Some(file) = output {
            publish(&inputs, Path::new(&file), printed.as_bytes(), false)?;
        } else {
            io::stdout().write_all(printed.as_bytes())?;
        }
        return Ok(0);
    }
    let render = |mut e: rustcc::Diagnostic, kind: &str| {
        if sources.is_empty() {
            return e.message;
        }
        let (base, name, source) = &sources[sources
            .partition_point(|v| v.0 <= e.offset)
            .saturating_sub(1)];
        e.offset -= base;
        e.render_as(name, source, kind)
    };
    let diagnostic = |e| render(e, "error");
    let report = |warnings: Vec<rustcc::Diagnostic>| {
        for w in warnings {
            eprintln!("{}", render(w, "warning"));
        }
    };
    if matches!(mode.as_deref(), Some("-c" | "-S")) {
        if inputs.len() != 1 {
            return Err("rcc: expected one source for -c or -S".into());
        }
        let asm = mode.as_deref() == Some("-S");
        let default = Path::new(&inputs[0]).with_extension(if asm { "s" } else { "o" });
        let dest = output.as_deref().map_or(default.as_path(), Path::new);
        let bytes = rustcc::relocatable_with_warnings(units, target, optimize, asm, &mut warnings)
            .map_err(diagnostic)?;
        report(warnings);
        publish(&inputs, dest, &bytes, false)?;
        return Ok(0);
    }
    if !objects.is_empty() {
        let bytes = rustcc::link_with_warnings(&objects, units, target, optimize, &mut warnings)
            .map_err(diagnostic)?;
        report(warnings);
        publish(
            &inputs,
            Path::new(output.as_deref().unwrap_or(target.executable_name())),
            &bytes,
            true,
        )?;
        return Ok(0);
    }
    let mut program =
        rustcc::build_units(units, mode.as_deref() == Some("-fsyntax-only")).map_err(diagnostic)?;
    report(program.take_warnings());
    if level == 2 {
        program.optimize_size_and_calls();
    } else if optimize {
        program.optimize();
    }
    match mode.as_deref() {
        Some("--run") => {
            argv.insert(0, inputs[0].clone());
            let code = program
                .run_interactive_with_clock(&argv, clock::process_time)
                .map_err(diagnostic)?;
            return Ok(code as u8);
        }
        Some("--emit-ir") => writeln!(io::stdout().lock(), "{}", program.ir())?,
        Some("-fsyntax-only") => {}
        _ => {
            let bytes = program.executable(target).map_err(diagnostic)?;
            publish(
                &inputs,
                Path::new(output.as_deref().unwrap_or(target.executable_name())),
                &bytes,
                true,
            )?;
        }
    }
    Ok(0)
}
