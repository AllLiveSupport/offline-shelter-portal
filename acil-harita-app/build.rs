use std::{env, fs, path::{Path, PathBuf}, process::Command};

fn find_rc_tool() -> Option<PathBuf> {
    for cand in ["llvm-rc", "rc.exe", "rc", "x86_64-w64-mingw32-windres", "windres"] {
        if let Some(paths) = env::var_os("PATH") {
            for dir in env::split_paths(&paths) {
                let p = dir.join(cand);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    #[cfg(windows)]
    {
        for root in [
            r"C:\Program Files (x86)\Windows Kits\10\bin",
            r"C:\Program Files\Windows Kits\10\bin",
        ] {
            if let Ok(rd) = fs::read_dir(root) {
                let mut versions: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
                versions.sort();
                versions.reverse();
                for ver in versions {
                    let rc = ver.join("x64").join("rc.exe");
                    if rc.is_file() {
                        return Some(rc);
                    }
                }
            }
        }
    }
    None
}

fn rc_escape(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into()));
    let assets_dir = manifest_dir.join("..").join("packaging").join("assets");
    let ico = assets_dir.join("siginak-portal.ico");
    let win_manifest = assets_dir.join("siginak-win.manifest");
    println!("cargo:rerun-if-changed={}", ico.display());
    println!("cargo:rerun-if-changed={}", win_manifest.display());

    if !win_manifest.is_file() {
        println!("cargo:warning=Windows manifest not found: {}", win_manifest.display());
        return;
    }
    let Some(rc_bin) = find_rc_tool() else {
        println!("cargo:warning=No RC compiler found (llvm-rc/rc.exe); skipping Windows .res embedding");
        return;
    };

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let rc_path = out_dir.join("acil_harita.rc");
    let res_path = out_dir.join("acil_harita.res");

    let mut rc_src = String::new();
    if ico.is_file() {
        rc_src.push_str(&format!("1 ICON \"{}\"\n", rc_escape(&ico)));
    }
    rc_src.push_str(&format!("1 24 \"{}\"\n", rc_escape(&win_manifest)));
    rc_src.push_str(
        r#"1 VERSIONINFO
FILEVERSION 2,0,0,0
PRODUCTVERSION 2,0,0,0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "AllLiveSupport / SIGINAK PORTAL"
      VALUE "FileDescription", "Acil Harita - Offline Emergency Vector & Satellite Map"
      VALUE "FileVersion", "2.0.0"
      VALUE "InternalName", "ACIL_HARITA_WINDOWS"
      VALUE "OriginalFilename", "ACIL_HARITA_WINDOWS.exe"
      VALUE "ProductName", "Acil Harita"
      VALUE "ProductVersion", "2.0.0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
    );

    fs::write(&rc_path, rc_src).expect("write rc file");
    let is_windres = rc_bin
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.contains("windres"))
        .unwrap_or(false);

    let status = if is_windres {
        Command::new(&rc_bin)
            .args(["-O", "coff", "-i"])
            .arg(&rc_path)
            .arg("-o")
            .arg(&res_path)
            .status()
    } else {
        Command::new(&rc_bin)
            .arg("-fo")
            .arg(&res_path)
            .arg(&rc_path)
            .status()
    };

    match status {
        Ok(st) if st.success() && res_path.is_file() => {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
        Ok(st) => println!("cargo:warning=RC compiler exited with {st}"),
        Err(e) => println!("cargo:warning=Failed to invoke RC compiler: {e}"),
    }
}

