//! The icon and the name Windows shows for a program, for one that is built to
//! be downloaded (`--features download`). Nothing in any other build.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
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
