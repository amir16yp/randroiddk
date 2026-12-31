//! Finding this kit's own files, so that a copy of it works wherever it is put.

use std::{env, path::PathBuf};

/// The folder holding `crates/`: `RANDROID_HOME`, else the one the program is
/// in (the packaged kit), else the checkout it was built from.
pub fn home() -> PathBuf {
    if let Some(home) = env::var_os("RANDROID_HOME") {
        return home.into();
    }
    let beside = env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from));
    match beside {
        Some(folder) if folder.join("crates/randroid").is_dir() => folder,
        _ => {
            let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            manifest.ancestors().nth(2).map(PathBuf::from).unwrap_or(manifest)
        }
    }
}

/// Points everything at the tools shipped in the kit, if it has them, so that
/// nothing has to be installed or configured.
pub fn use_bundled_tools() {
    let home = home();
    let program = |path: &str| home.join(format!("{path}{}", env::consts::EXE_SUFFIX));
    let rustc = program("rust/bin/rustc");
    if rustc.is_file() {
        let old = env::var_os("PATH").unwrap_or_default();
        let paths = std::iter::once(home.join("rust/bin")).chain(env::split_paths(&old));
        if let Ok(path) = env::join_paths(paths) {
            env::set_var("PATH", path);
        }
        env::set_var("RUSTC", rustc);
        env::set_var("CARGO_HOME", home.join("cargo-home"));
    }
    for (variable, path) in [("CC", "llvm/bin/clang"), ("CXX", "llvm/bin/clang")] {
        let compiler = program(path);
        if env::var_os(variable).is_none() && compiler.is_file() {
            env::set_var(variable, compiler);
        }
    }
}
