// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

// Embeds res/app.rc: the manifest (sharp on every screen, long paths) and the icons.
fn main() {
    for file in ["res/app.rc", "res/app.manifest", "res/pixelr.ico", "res/files.ico"] {
        println!("cargo:rerun-if-changed={file}");
    }
    // Its DLLs come from System32 only, never from the folder it lies in.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    embed_resource::compile("res/app.rc", embed_resource::NONE)
        .manifest_required()
        .expect("failed to compile res/app.rc");
}
