//! Link-time stand-ins for Android's system libraries.
//!
//! The linker only needs to know which symbols each library exports; the real
//! code lives on the device. So we assemble empty symbols and link them into a
//! shared object carrying the right SONAME.

use crate::toolchain::{Abi, Toolchain};
use anyhow::Result;
use std::{fmt::Write, fs, path::Path, process::Command};

const LIBS: &[(&str, &str)] = &[
    ("c", include_str!("../symbols/libc.txt")),
    ("m", include_str!("../symbols/libm.txt")),
    ("dl", include_str!("../symbols/libdl.txt")),
    ("log", include_str!("../symbols/liblog.txt")),
    ("android", include_str!("../symbols/libandroid.txt")),
    ("EGL", include_str!("../symbols/libEGL.txt")),
];

/// Symbols that are variables rather than functions.
const DATA: &[&str] = &["environ", "__sF"];

pub fn generate(tc: &Toolchain, abi: Abi, dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    for (lib, symbols) in LIBS {
        let mut asm = String::new();
        for name in symbols.split_whitespace() {
            let (section, kind) = if DATA.contains(&name) {
                (".data", "object")
            } else {
                (".text", "function")
            };
            writeln!(asm, "{section}\n.globl {name}\n.type {name},%{kind}\n.size {name},8\n{name}:\n.zero 8")?;
        }
        let src = dir.join(format!("{lib}.rs"));
        let obj = dir.join(format!("{lib}.o"));
        fs::write(&src, format!("#![no_std]\ncore::arch::global_asm!(r#\"\n{asm}\"#);\n"))?;
        crate::run(Command::new("rustc")
            .args(["--edition=2021", "--crate-type=lib", "--emit=obj", "-Cpanic=abort"])
            .args(["--target", abi.triple()])
            .arg("-o").arg(&obj)
            .arg(&src))?;
        crate::run(Command::new(&tc.lld)
            .args(["-shared", "-soname", &format!("lib{lib}.so")])
            .arg("-o").arg(dir.join(format!("lib{lib}.so")))
            .arg(&obj))?;
    }
    // Rust's std asks for -lunwind. The symbols come from the `unwinding` crate,
    // so an empty archive satisfies the request.
    fs::write(dir.join("libunwind.a"), b"!<arch>\n")?;
    Ok(())
}
