// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

// Embeds res/app.rc: the manifest (sharp on every screen, long paths), the icons, and the name and version. And has
// the library made that other programs load to choose a file in PixelR (see src/pickers.rs).
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    for file in ["res/app.rc", "res/app.manifest", "res/pixelr.ico", "res/files.ico"] {
        println!("cargo:rerun-if-changed={file}");
    }
    // Its DLLs come from System32 only, never from the folder it lies in.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    let version = ["MAJOR", "MINOR", "PATCH"].map(|n| format!("PIXELR_{n}={}", std::env::var(format!("CARGO_PKG_VERSION_{n}")).expect("cargo says the version")));
    embed_resource::compile("res/app.rc", &version)
        .manifest_required()
        .expect("failed to compile res/app.rc");
    library();
}

/// Only a release carries it: a test never changes what other programs load. And only one for
/// x64: on a PC with an ARM processor it can't be used (see `pickers::is_here`).
fn library() {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    let out = PathBuf::from(var("OUT_DIR"));
    let to = out.join("pixelr-dialog.dll");
    for file in ["dialog/src/lib.rs", "dialog/src/ipc.rs", "dialog/src/proto.rs", "dialog/Cargo.toml", "dialog/Cargo.lock"] {
        println!("cargo:rerun-if-changed={file}");
    }
    if var("PROFILE") != "release" || var("CARGO_CFG_TARGET_ARCH") != "x86_64" {
        return std::fs::write(to, []).expect("no room for the library");
    }
    let target = var("TARGET");
    let dir = out.join("dialog");
    let mut cargo = Command::new(var("CARGO"));
    cargo.args(["build", "--release", "--locked", "--manifest-path"]).arg(Path::new(&var("CARGO_MANIFEST_DIR")).join("dialog").join("Cargo.toml"));
    cargo.args(["--target", &target, "--target-dir"]).arg(&dir);
    // What is set for this program isn't meant for that one.
    for name in ["CARGO_ENCODED_RUSTFLAGS", "RUSTFLAGS", "CARGO_TARGET_DIR"] {
        cargo.env_remove(name);
    }
    assert!(cargo.status().expect("cargo didn't start").success(), "the library for other programs wasn't built");
    std::fs::copy(dir.join(&target).join("release").join("pixelr_dialog.dll"), to).expect("the library isn't where it was built");
}
