//! Windows: embeds the app icon and the version information into `notas.exe`
//! (MinGW `windres` on the GNU toolchain, `rc.exe` from the Windows SDK on MSVC).

fn main() {
    println!("cargo:rerun-if-changed=assets/icons/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    embed_docview();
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

/// Lists the files of the document viewer (`assets/docview`, built by `npm run build` in
/// `editor/`) as a sorted `(name, bytes)` table for `src/docs.rs`.
fn embed_docview() {
    use std::path::{Path, PathBuf};
    fn list(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = format!("{prefix}{}", e.file_name().to_string_lossy());
            if e.path().is_dir() {
                list(&e.path(), &format!("{name}/"), out);
            } else {
                out.push((name, e.path()));
            }
        }
    }
    println!("cargo:rerun-if-changed=assets/docview");
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/docview");
    let mut files = Vec::new();
    list(&root, "", &mut files);
    files.sort();
    let mut code = String::from("static DOCVIEW_FILES: &[(&str, &[u8])] = &[\n");
    for (name, path) in files {
        code += &format!(
            "    ({name:?}, include_bytes!({:?})),\n",
            path.display().to_string()
        );
    }
    code += "];\n";
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("docview_files.rs");
    std::fs::write(out, code).unwrap();
}
