use std::path::{Path, PathBuf};

/// Single-file payloads relative to `src-tauri/`.
const FILES: &[(&str, &str)] = &[
    ("VC2005_X86", "../payload/vc2005_x86.exe"),
    ("VC2005_X64", "../payload/vc2005_x64.exe"),
    ("VC2008_X86", "../payload/vc2008_x86.exe"),
    ("VC2008_X64", "../payload/vc2008_x64.exe"),
    ("VC2010_X86", "../payload/vc2010_x86.exe"),
    ("VC2010_X64", "../payload/vc2010_x64.exe"),
    ("VC2012_X86", "../payload/vc2012_x86.exe"),
    ("VC2012_X64", "../payload/vc2012_x64.exe"),
    ("VC2013_X86", "../payload/vc2013_x86.exe"),
    ("VC2013_X64", "../payload/vc2013_x64.exe"),
    ("VC14_X86", "../payload/vc14_x86.exe"),
    ("VC14_X64", "../payload/vc14_x64.exe"),
    ("WINRAR_X64", "../payloads/WinRAR_v7.30_x64_SC.exe"),
    ("MAS_AIO", "../payloads/MAS_AIO.cmd"),
    ("APP_ICONS", "../assets/app_icons.bin"),
    ("DDU_EXE", "../payloads/DDU_v18.1.6.4.exe"),
    ("TRANSPARENT_TASKBAR", "../payloads/TransparentTaskbar.exe"),
    ("HIBIT_SETUP", "../payloads/HiBitUninstaller-setup-4.0.10.exe"),
];

const TREES: &[(&str, &str)] = &[
    ("DIRECTX_TREE", "../payload-tree/directx"),
    ("NPI_TREE", "../payloads/npi"),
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
    // Embed requireAdministrator manifest while preserving Common Controls v6
    let manifest = r#"
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity
        type="win32"
        name="Microsoft.Windows.Common-Controls"
        version="6.0.0.0"
        processorArchitecture="*"
        publicKeyToken="6595b64144ccf1df"
        language="*"
      />
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false" />
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;
    let windows = tauri_build::WindowsAttributes::new()
        .window_icon_path("icons/icon.ico")
        .app_manifest(manifest);
    let attrs = tauri_build::Attributes::new().windows_attributes(windows);
    tauri_build::try_build(attrs).expect("failed to run tauri_build");

    // Compress embedded payloads into OUT_DIR/payload.rs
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
