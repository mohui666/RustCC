//! Compile every ISO fixture with the guest compiler and check wait status.
//! Only one input and one executable occupy the temporary disk at a time.
#![no_std]
#![no_main]
use user::*;

fn run(argv: &[&str], diagnostic: Option<&str>) -> Result<i32> {
    let id = fork()?;
    if id == 0 {
        if diagnostic.is_some() {
            let fd = open("reason", 1 | 0o100 | 0o200)?;
            cvt(syscall(DUP2, fd, 2, 0))?;
            close(fd)?;
        }
        let _ = exec(argv[0], argv);
        exit(127);
    }
    let status = wait(id, 0)?.1;
    if let Some(required) = diagnostic {
        let fd = open("reason", 0)?;
        let mut buf = [0; 1024];
        let n = read(fd, &mut buf)?;
        close(fd)?;
        path_call(UNLINK, "reason", 0)?;
        let first = buf[..n].split(|&c| c == 10).next().unwrap();
        if !first
            .windows(required.len())
            .any(|p| p == required.as_bytes())
        {
            write(2, &buf[..n])?;
            return Err(EINVAL);
        }
    }
    Ok(status)
}
fn check() -> Result<()> {
    let mut count = 0;
    for row in include_str!("../tests/standards.tsv")
        .lines()
        .filter(|s| !s.starts_with('#'))
    {
        let mut fields = row.split('\t');
        let name = fields.next().unwrap();
        let _clause = fields.next().unwrap();
        let mode = fields.next().unwrap();
        let valid = mode != "reject";
        let src = fields.next().unwrap();
        let diagnostic = fields.next();
        if !matches!(
            (mode, diagnostic),
            ("run", None) | ("warn" | "reject", Some(_))
        ) {
            return Err(EINVAL);
        }
        let fd = open("case.c", 1 | 0o100 | 0o200)?;
        let mut pieces = src.split("\\n");
        write(fd, pieces.next().unwrap().as_bytes())?;
        for piece in pieces {
            write(fd, b"\n")?;
            write(fd, piece.as_bytes())?;
        }
        close(fd)?;
        let status = run(&["/bin/rcc", "-O2", "case.c", "-o", "case.out"], diagnostic)?;
        path_call(UNLINK, "case.c", 0)?;
        if status != if valid { 0 } else { 1 << 8 } {
            print!("unexpected compiler status {status} for {name}\n");
            return Err(EINVAL);
        }
        if valid {
            let status = run(&["./case.out"], None)?;
            path_call(UNLINK, "case.out", 0)?;
            if status != 0 {
                print!("unexpected program status {status} for {name}\n");
                return Err(EINVAL);
            }
        }
        count += 1;
        if count % 64 == 0 {
            print!("matrix progress {count}\n");
        }
    }
    print!("RustLinux {count} checks: matrix passed\n");
    Ok(())
}
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    if let Err(n) = check() {
        print!("matrix failed ({n})\n");
        exit(1);
    }
    exit(0)
}
