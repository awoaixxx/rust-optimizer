use embed_manifest::{embed_manifest, new_manifest};
use std::path::{Path, PathBuf};

/// Payloads are zstd-compressed (level 22, max ultra) at build time and embedded
/// via include_bytes!; at runtime they are decompressed into the temp dir.
/// Most installers are already internally compressed, so this only shaves a
/// few percent — the real size cuts are the DirectX / .NET 3.5 subsets
/// prepared by scripts/download-payload.ps1 plus stripping NPI debug symbols.
///
/// Single-file payloads: (static name, path). VC++ installers are downloaded
/// by CI into payload/ (not committed); WinRAR and app icons are committed.
const FILES: &[(&str, &str)] = &[
    ("VC2005_X86", "payload/vc2005_x86.exe"),
    ("VC2005_X64", "payload/vc2005_x64.exe"),
    ("VC2008_X86", "payload/vc2008_x86.exe"),
    ("VC2008_X64", "payload/vc2008_x64.exe"),
    ("VC2010_X86", "payload/vc2010_x86.exe"),
    ("VC2010_X64", "payload/vc2010_x64.exe"),
    ("VC2012_X86", "payload/vc2012_x86.exe"),
    ("VC2012_X64", "payload/vc2012_x64.exe"),
    ("VC2013_X86", "payload/vc2013_x86.exe"),
    ("VC2013_X64", "payload/vc2013_x64.exe"),
    ("VC14_X86", "payload/vc14_x86.exe"),
    ("VC14_X64", "payload/vc14_x64.exe"),
    ("WINRAR_X64", "payloads/WinRAR_6.02_Setup.exe"),
    ("APP_ICONS", "assets/app_icons.bin"),
];

/// Directory-tree payloads: (static name, dir).
/// directx: Jun2010 subset extracted from the official redist.
/// dotnet35: x86+x64 chain extracted from the official dotnetfx35.exe
/// (ia64 and Vista-era MSU updates dropped).
/// npi: nvidiaProfileInspector v3.0.2.1 runtime files (debug .pdb dropped).
const TREES: &[(&str, &str)] = &[
    ("DIRECTX_TREE", "payload-tree/directx"),
    ("DOTNET35_TREE", "payload-tree/dotnet35"),
    ("NPI_TREE", "payloads/npi"),
];

fn collect_tree(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_tree(&p, base, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push((rel.to_string_lossy().replace('\\', "/"), p));
        }
    }
}

/// Archive format: u32 count, then per file u32 path_len + path + u64 len + data.
fn pack_tree(dir: &Path) -> Vec<u8> {
    let mut files = Vec::new();
    collect_tree(dir, dir, &mut files);
    files.sort();
    let mut buf = Vec::new();
    buf.extend_from_slice(&(files.len() as u32).to_le_bytes());
    for (rel, path) in &files {
        let data = std::fs::read(path).unwrap_or_default();
        buf.extend_from_slice(&(rel.len() as u32).to_le_bytes());
        buf.extend_from_slice(rel.as_bytes());
        buf.extend_from_slice(&(data.len() as u64).to_le_bytes());
        buf.extend_from_slice(&data);
    }
    buf
}

fn compress(name: &str, raw: Vec<u8>, out_dir: &Path) -> String {
    if raw.is_empty() {
        println!("cargo:warning=payload {name}: MISSING (empty)");
        return format!("pub static {name}: &[u8] = &[];\n");
    }
    let packed = zstd::bulk::compress(&raw, 22).expect("zstd compress payload");
    println!(
        "cargo:warning=payload {name}: {} -> {} bytes ({:.1}%)",
        raw.len(),
        packed.len(),
        packed.len() as f64 * 100.0 / raw.len() as f64
    );
    let dest = out_dir.join(format!("{name}.zst"));
    std::fs::write(&dest, &packed).unwrap();
    format!(
        "pub static {name}: &[u8] = include_bytes!(r#\"{}\"#);\n",
        dest.display()
    )
}

fn main() {
    let manifest = new_manifest("RustOptimizer").requested_execution_level(
        embed_manifest::manifest::ExecutionLevel::RequireAdministrator,
    );
    embed_manifest(manifest).expect("embed manifest");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut jobs: Vec<(String, Vec<u8>)> = Vec::new();
    for (var, path) in FILES {
        println!("cargo:rerun-if-changed={path}");
        jobs.push((
            var.to_string(),
            std::fs::read(path).unwrap_or_default(),
        ));
    }
    for (var, dir) in TREES {
        println!("cargo:rerun-if-changed={dir}");
        jobs.push((var.to_string(), pack_tree(Path::new(dir))));
    }

    // Compress in parallel; zstd level 19 on ~200 MB is slow single-threaded.
    let handles: Vec<_> = jobs
        .into_iter()
        .map(|(name, raw)| {
            let out = out_dir.clone();
            std::thread::spawn(move || compress(&name, raw, &out))
        })
        .collect();
    let mut code = String::new();
    for h in handles {
        code.push_str(&h.join().unwrap());
    }
    std::fs::write(out_dir.join("payload.rs"), code).unwrap();
}
