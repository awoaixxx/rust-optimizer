use embed_manifest::{embed_manifest, new_manifest};
use std::path::Path;

fn main() {
    // requireAdministrator: the whole tool needs elevation.
    let manifest = new_manifest("RustOptimizer").requested_execution_level(
        embed_manifest::manifest::ExecutionLevel::RequireAdministrator,
    );
    embed_manifest(manifest).expect("embed manifest");

    // Payload binaries are downloaded by CI into payload/ and embedded via
    // include_bytes!. They are NOT committed to the repo. When a payload is
    // missing (local dev build), generate an empty slice so it still compiles;
    // the corresponding step then logs that the payload is missing.
    let payloads = [
        "vc2005_x86.exe",
        "vc2005_x64.exe",
        "vc2008_x86.exe",
        "vc2008_x64.exe",
        "vc2010_x86.exe",
        "vc2010_x64.exe",
        "vc2012_x86.exe",
        "vc2012_x64.exe",
        "vc2013_x86.exe",
        "vc2013_x64.exe",
        "vc14_x86.exe",
        "vc14_x64.exe",
        "directx_Jun2010_redist.exe",
        "ndp48.exe",
        "winrar-x64.exe",
    ];
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let mut code = String::new();
    for name in payloads {
        let var = name
            .trim_end_matches(".exe")
            .to_uppercase()
            .replace('-', "_");
        let path = Path::new("payload").join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        if path.exists() {
            let abs = std::fs::canonicalize(&path).unwrap();
            code.push_str(&format!(
                "pub static {var}: &[u8] = include_bytes!(r#\"{}\"#);\n",
                abs.display()
            ));
        } else {
            code.push_str(&format!("pub static {var}: &[u8] = &[];\n"));
        }
    }
    std::fs::write(Path::new(&out_dir).join("payload.rs"), code).unwrap();
}
