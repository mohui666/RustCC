//! Measure just the child lifetime and collect its own peak RSS from Linux.
//! A fresh child is reaped per sample, including its compiler driver children.
use std::{
    env,
    fs::File,
    io,
    os::unix::process::ExitStatusExt,
    process::{Command, ExitStatus, Stdio},
    time::Instant,
};

#[repr(C)]
#[derive(Default)]
struct Usage {
    cpu_time: [i64; 4],
    max_rss: i64,
    counters: [i64; 13],
}

unsafe extern "C" {
    fn wait4(pid: i32, status: *mut i32, options: i32, usage: *mut Usage) -> i32;
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let out = File::create(args.next().expect("capture path"))?;
    let mut cmd = Command::new(args.next().expect("program"));
    cmd.args(args).stdin(Stdio::null()).stdout(out);
    let mut usage = Usage::default();
    let mut status = 0;
    let start = Instant::now();
    let child = cmd.spawn()?;
    loop {
        // SAFETY: This is a Linux x86-64 helper. Both output objects use the
        // kernel ABI and remain writable. No other waiter owns this child.
        let rc = unsafe { wait4(child.id() as i32, &mut status, 0, &mut usage) };
        if rc >= 0 {
            break;
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
    let elapsed = start.elapsed().as_micros();
    let status = ExitStatus::from_raw(status);
    if !status.success() {
        return Err(io::Error::other(format!("{cmd:?} {status}")));
    }
    println!("{elapsed} {}", usage.max_rss);
    Ok(())
}
