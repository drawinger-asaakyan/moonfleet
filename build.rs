//! Вшивает иконку в moonfleet.exe. Под Linux ничего не делает.
use std::{env, fs, path::Path, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = env::var("OUT_DIR").expect("OUT_DIR задаёт cargo");
    let (rc, obj) = (
        Path::new(&out).join("icon.rc"),
        Path::new(&out).join("icon.o"),
    );
    fs::write(&rc, "1 ICON \"assets/icon.ico\"\n").expect("не записать icon.rc");
    // Препроцессор не нужен: в файле одна строка, cat отдаёт её как есть.
    let done = Command::new("x86_64-w64-mingw32-windres")
        .args(["--preprocessor=cat", "--preprocessor-arg=--", "-O", "coff"])
        .arg(&rc)
        .arg(&obj)
        .status()
        .expect("нет x86_64-w64-mingw32-windres, он нужен для иконки");
    assert!(done.success(), "windres не собрал иконку");
    println!("cargo:rustc-link-arg-bins={}", obj.display());
}
