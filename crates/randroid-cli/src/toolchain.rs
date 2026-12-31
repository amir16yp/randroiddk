//! Everything we need comes from the Rust toolchain.

use anyhow::{bail, Context, Result};
use std::{path::PathBuf, process::Command};

/// Oldest Android release we target (8.0).
pub const MIN_SDK: u32 = 26;
pub const TARGET_SDK: u32 = 35;

#[derive(Clone, Copy, PartialEq)]
pub enum Abi {
    Arm64,
    X86_64,
}

impl Abi {
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "arm64" | "arm64-v8a" | "aarch64" => Ok(Abi::Arm64),
            "x86_64" => Ok(Abi::X86_64),
            _ => bail!("unsupported ABI `{s}` (use arm64 or x86_64)"),
        }
    }

    pub fn triple(self) -> &'static str {
        match self {
            Abi::Arm64 => "aarch64-linux-android",
            Abi::X86_64 => "x86_64-linux-android",
        }
    }

    pub fn dir(self) -> &'static str {
        match self {
            Abi::Arm64 => "arm64-v8a",
            Abi::X86_64 => "x86_64",
        }
    }
}

pub struct Toolchain {
    pub lld: PathBuf,
}

impl Toolchain {
    pub fn find() -> Result<Self> {
        let rustc = |args: &[&str]| -> Result<String> {
            let out = Command::new("rustc").args(args).output().context("rustc not found")?;
            Ok(String::from_utf8(out.stdout)?)
        };
        let sysroot = PathBuf::from(rustc(&["--print", "sysroot"])?.trim());
        let version = rustc(&["-vV"])?;
        let host = version
            .lines()
            .find_map(|l| l.strip_prefix("host: "))
            .context("rustc did not report a host")?;
        let name = if cfg!(windows) { "ld.lld.exe" } else { "ld.lld" };
        let lld = sysroot.join("lib/rustlib").join(host).join("bin/gcc-ld").join(name);
        if !lld.exists() {
            bail!("bundled linker not found at {}", lld.display());
        }
        Ok(Self { lld })
    }
}
