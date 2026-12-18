//! Windows: embeds the app icon and the version information into `notas.exe`
//! (MinGW `windres` on the GNU toolchain, `rc.exe` from the Windows SDK on MSVC).

fn main() {
    println!("cargo:rerun-if-changed=assets/icons/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    // Only when building on Windows *for* Windows (winresource needs the host toolchain).
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = env!("CARGO_PKG_VERSION");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icons/icon.ico")
            .set("ProductName", "Notas")
            .set("FileDescription", "Notas")
            .set("CompanyName", "Cristhofer Alegre")
            .set(
                "LegalCopyright",
                "Copyright (c) 2026 Cristhofer Alegre. MIT OR Apache-2.0",
            )
            .set("OriginalFilename", "notas.exe")
            .set("InternalName", "notas")
            .set("ProductVersion", version)
            .set("FileVersion", version);
        if let Err(e) = res.compile() {
            // A missing resource compiler must not break the build: warn and go on.
            println!("cargo:warning=could not embed the Windows icon/version: {e}");
        }
    }
}
