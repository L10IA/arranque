//! Incrusta arranque.ico en el .exe (icono de la aplicación) con windres.
//! Si no hay windres (p. ej. target MSVC sin MinGW), se omite sin romper la compilación:
//! los accesos directos seguirán apuntando al .ico externo.

use std::path::PathBuf;
use std::process::Command;

fn find_windres() -> Option<PathBuf> {
    if let Ok(w) = std::env::var("WINDRES") {
        if !w.is_empty() {
            return Some(PathBuf::from(w));
        }
    }
    for name in ["windres", "x86_64-w64-mingw32-windres", "llvm-windres"] {
        if let Ok(out) = Command::new(name).arg("--version").output() {
            if out.status.success() {
                let _ = out;
                return Some(PathBuf::from(name));
            }
        }
    }
    // WinLibs/MinGW instalado con winget (ruta estable en esta máquina).
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let pkgs = PathBuf::from(&local).join("Microsoft\\WinGet\\Packages");
        if let Ok(entries) = std::fs::read_dir(&pkgs) {
            for e in entries.flatten() {
                let cand = e.path().join("mingw64\\bin\\windres.exe");
                if cand.exists() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=arranque.ico");
    println!("cargo:rerun-if-changed=arranque.rc");
    let Some(windres) = find_windres() else {
        println!("cargo:warning=windres no encontrado; el .exe irá sin icono incrustado (los accesos directos usan arranque.ico).");
        return;
    };
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let obj = PathBuf::from(&out_dir).join("arranque_res.o");
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let rc = PathBuf::from(&manifest_dir).join("arranque.rc");
    match Command::new(&windres)
        .arg("--input").arg(&rc)
        .arg("--output").arg(&obj)
        .arg("--output-format=coff")
        .status()
    {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg={}", obj.display());
        }
        other => {
            println!("cargo:warning=windres falló ({other:?}); se omite el icono incrustado.");
        }
    }
}
