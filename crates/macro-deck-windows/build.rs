use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/dock.c");
    println!("cargo:rerun-if-changed=src/input.h");
    println!("cargo:rerun-if-changed=src/appbar.h");
    println!("cargo:rerun-if-changed=src/settings.h");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=src/editor.rc");
    println!("cargo:rerun-if-changed=src/dock.manifest");
    println!("cargo:rerun-if-changed=src/editor.h");
    let res = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("editor.o");
    assert!(
        Command::new("x86_64-w64-mingw32-windres")
            .args(["-O", "coff", "src/editor.rc"])
            .arg(&res)
            .status()
            .expect("MinGW resource compiler")
            .success()
    );
    println!("cargo:rustc-link-arg={}", res.display());
    let obj = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("dock.o");
    let compiler =
        env::var("CC_x86_64_pc_windows_gnu").unwrap_or_else(|_| "x86_64-w64-mingw32-gcc".into());
    let status = Command::new(compiler)
        .args([
            "-std=c17",
            "-Wall",
            "-Wextra",
            "-O2",
            "-c",
            "src/dock.c",
            "-o",
        ])
        .arg(&obj)
        .status()
        .expect("Windows GNU build requires MinGW-w64 gcc");
    assert!(status.success());
    println!("cargo:rustc-link-arg={}", obj.display());
    println!("cargo:rustc-link-arg=-luser32");
    println!("cargo:rustc-link-arg=-lgdi32");
    println!("cargo:rustc-link-arg=-lcomdlg32");
    for lib in [
        "kernel32", "msvcrt", "advapi32", "dwmapi", "shell32", "powrprof", "wtsapi32",
    ] {
        println!("cargo:rustc-link-arg=-l{lib}");
    }
}
