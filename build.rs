use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/logo.ico");
    println!("cargo:rerun-if-changed=assets/logo.png");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let rc_file = manifest_dir.join("assets").join("app.rc");

    if target_env == "gnu" {
        let obj = out_dir.join("app_res.o");
        let windres_candidates = ["windres", "x86_64-w64-mingw32-windres", "llvm-windres"];
        let mut compiled = false;
        for tool in windres_candidates {
            let status = Command::new(tool)
                .current_dir(&manifest_dir)
                .args(["assets/app.rc", "-O", "coff", "-o"])
                .arg(&obj)
                .status();
            if let Ok(s) = status {
                if s.success() {
                    compiled = true;
                    break;
                }
            }
        }
        if compiled {
            println!("cargo:rustc-link-arg-bins={}", obj.display());
        } else {
            panic!("Failed to embed Windows icon: windres not found or failed");
        }
    } else if target_env == "msvc" {
        let rc_exe = find_windows_rc_exe().unwrap_or_else(|| {
            panic!(
                "Failed to locate Windows SDK rc.exe to embed assets/logo.ico. \
                 Install the Windows 10/11 SDK or set RC_EXE."
            )
        });
        let res = out_dir.join("app_res.res");
        let output = Command::new(&rc_exe)
            .current_dir(&manifest_dir)
            .args(["/nologo", "/I"])
            .arg(&manifest_dir)
            .arg("/fo")
            .arg(&res)
            .arg(&rc_file)
            .output()
            .unwrap_or_else(|e| panic!("Failed running {}: {}", rc_exe.display(), e));

        if !output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            panic!(
                "Windows resource compiler ({}) failed with status {}:\nstdout: {}\nstderr: {}",
                rc_exe.display(),
                output.status,
                stdout,
                stderr
            );
        }

        if !res.is_file() {
            panic!("rc.exe succeeded but did not produce {}", res.display());
        }

        println!("cargo:rustc-link-arg-bins={}", res.display());
    }
}

fn find_windows_rc_exe() -> Option<PathBuf> {
    if let Some(explicit) = env::var_os("RC_EXE") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }

    if let Ok(out) = Command::new("rc.exe").arg("/?").output() {
        if out.status.success() || !out.stdout.is_empty() || !out.stderr.is_empty() {
            return Some(PathBuf::from("rc.exe"));
        }
    }

    // Prefer host-native SDK architecture first, then fall back cleanly
    let host_arch = env::var("HOST").unwrap_or_default();
    let arch_order: &[&str] = if host_arch.starts_with("aarch64") {
        &["arm64", "x64", "x86"]
    } else {
        &["x64", "arm64", "x86"]
    };

    let mut kit_roots = Vec::new();
    for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(pf) = env::var_os(env_key) {
            kit_roots.push(PathBuf::from(pf).join("Windows Kits").join("10").join("bin"));
            kit_roots.push(PathBuf::from(pf).join("Windows Kits").join("8.1").join("bin"));
        }
    }
    kit_roots.push(PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin"));
    kit_roots.push(PathBuf::from(r"C:\Program Files\Windows Kits\10\bin"));

    for bin_root in kit_roots {
        if !bin_root.is_dir() {
            continue;
        }
        if let Some(found) = scan_windows_kit_bin(&bin_root, arch_order) {
            return Some(found);
        }
    }

    None
}

fn scan_windows_kit_bin(bin_root: &Path, arch_order: &[&str]) -> Option<PathBuf> {
    // Versioned SDK subdirectories (e.g. 10.0.26100.0, 10.0.22621.0), highest version first
    let mut versions: Vec<(Vec<u32>, PathBuf)> = fs::read_dir(bin_root)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let parts: Vec<u32> = name
                .split('.')
                .map(|s| s.parse::<u32>())
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            if parts.len() >= 2 {
                Some((parts, e.path()))
            } else {
                None
            }
        })
        .collect();

    versions.sort_by(|a, b| b.0.cmp(&a.0));

    for (_, ver_dir) in versions {
        for arch in arch_order {
            let candidate = ver_dir.join(arch).join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // Direct arch folders (older Windows 10 / 8.1 SDK layout)
    for arch in arch_order {
        let candidate = bin_root.join(arch).join("rc.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}
