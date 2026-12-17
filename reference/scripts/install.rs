use shared::fs::{FILE, Fs, ROOT};
use std::{env, fs, io};

fn main() -> io::Result<()> {
    let mut args = env::args().skip(1);
    let image = args
        .next()
        .ok_or_else(|| io::Error::other("missing image"))?;
    let mut disk = fs::read(&image)?;
    let mut volume =
        Fs::mount(&mut disk).map_err(|n| io::Error::other(format!("Minix FS error {n}")))?;
    for (i, path) in args.enumerate() {
        let data = fs::read(path)?;
        let n = volume
            .create(ROOT, &format!("/home/test{i}"), FILE | 0o755)
            .map_err(|n| io::Error::other(format!("Minix FS error {n}")))?;
        let len = volume
            .write(n, 0, &data)
            .map_err(|n| io::Error::other(format!("Minix FS error {n}")))?;
        if len != data.len() {
            return Err(io::Error::other("short image write"));
        }
    }
    volume
        .validate()
        .map_err(|n| io::Error::other(format!("Minix FS error {n}")))?;
    fs::write(image, disk)
}
