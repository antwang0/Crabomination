//! The icon and the name Windows shows for a program, for one that is built to
//! be downloaded (`--features download`), and the stack of its first thread.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // As deep as the other threads' (`main::deep_threads`), which may hand it their
    // work; Windows would give it one megabyte. Linux and macOS give eight.
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:33554432");
    }
    #[cfg(windows)]
    if std::env::var_os("CARGO_FEATURE_DOWNLOAD").is_some() {
        let icon = "../packaging/icon.ico";
        println!("cargo:rerun-if-changed={icon}");
        winresource::WindowsResource::new()
            .set_icon(icon)
            .set("ProductName", "Crabomination")
            .set("FileDescription", "Crabomination")
            .compile()
            .expect("the program's icon");
    }
}
