fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("none") {
        let dir = env!("CARGO_MANIFEST_DIR");
        println!("cargo:rerun-if-changed=guest.ld");
        println!("cargo:rustc-link-arg-bin=rcc=-T{dir}/guest.ld");
        println!("cargo:rustc-link-arg-bin=rcc=--build-id=none");
        println!("cargo:rustc-link-arg-bin=rcc=-zmax-page-size=4096");
    }
}
