use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/logo.ico");
    println!("cargo:rerun-if-changed=assets/logo.png");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "gnu" {
        let obj = out_dir.join("app_res.o");
        let windres_candidates = ["windres", "x86_64-w64-mingw32-windres", "llvm-windres"];
        let mut compiled = false;
        for tool in windres_candidates {
            let status = Command::new(tool)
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
            println!("cargo:rustc-link-arg={}", obj.display());
        } else {
            println!("cargo:warning=windres not found; exe icon will not be embedded");
        }
    } else if target_env == "msvc" {
        let res = out_dir.join("app_res.res");
        if let Ok(s) = Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&res)
            .arg("assets/app.rc")
            .status()
        {
            if s.success() {
                println!("cargo:rustc-link-arg={}", res.display());
            }
        }
    }
}
