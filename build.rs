//! Embeds the icon, manifest and version information into the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=resources");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("resources/cheatbox.ico")
        .set_manifest_file("resources/cheatbox.exe.manifest")
        .set("ProductName", "Cheatbox")
        .set("FileDescription", "Cheatbox");

    // Cross-compiling from Linux (Docker) uses the MinGW-w64 resource compiler.
    if cfg!(not(windows)) && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        resource.set_windres_path("x86_64-w64-mingw32-windres");
    }

    resource
        .compile()
        .expect("failed to compile Windows resources");
}
