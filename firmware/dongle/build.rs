//! Toykit dongle 接收器固件的构建脚本：只负责 memory.x 与链接参数（不需要 keyboard.toml / vial.json，
//! dongle 只原样透传键盘的 Vial 报文，不持有 keymap）。

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::env;

fn main() {
    // Put `memory.x` in our output directory and ensure it's on the linker search path.
    let out = &PathBuf::from(env::var_os("OUT_DIR").unwrap());
    File::create(out.join("memory.x"))
        .unwrap()
        .write_all(include_bytes!("memory.x"))
        .unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed=memory.x");
    println!("cargo:rerun-if-changed=build.rs");

    // `--nmagic` is required when memory section addresses aren't aligned to 0x10000.
    println!("cargo:rustc-link-arg=--nmagic");
    // Linker script from cortex-m-rt.
    println!("cargo:rustc-link-arg=-Tlink.x");
    // Extra linker script from defmt.
    println!("cargo:rustc-link-arg=-Tdefmt.x");
}
