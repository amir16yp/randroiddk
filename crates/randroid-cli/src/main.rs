mod apk;
mod axml;
mod manifest;
mod stubs;
mod toolchain;

use anyhow::{bail, Context, Result};
use randroid_adb::Device;
use serde_json::Value;
use std::{
    env, fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use toolchain::{Abi, Toolchain, MIN_SDK};

const USAGE: &str = "randroid - Android apps in Rust or LLVM, without the SDK or NDK

USAGE:
  randroid new <name>              create a new app
  randroid build [options]         build and sign an APK from a Cargo project
  randroid run [options]           build, install and launch on a device
  randroid pack [options] <obj>..  link LLVM object files / static libs into an APK

OPTIONS:
  --abi arm64|x86_64   target ABI (repeatable; default arm64)
  --release            optimised, non-debuggable build
  --name <name>        (pack) app name
  --package <id>       (pack) application id
  --device <target>    (run) USB serial or host:port; default: the USB device";

#[derive(Default)]
struct Options {
    abis: Vec<Abi>,
    release: bool,
    name: Option<String>,
    package: Option<String>,
    device: Option<String>,
    inputs: Vec<String>,
}

fn parse(args: &[String]) -> Result<Options> {
    let mut o = Options::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().with_context(|| format!("{a} needs a value"));
        match a.as_str() {
            "--release" => o.release = true,
            "--abi" => o.abis.push(Abi::parse(&value()?)?),
            "--name" => o.name = Some(value()?),
            "--package" => o.package = Some(value()?),
            "--device" => o.device = Some(value()?),
            s if s.starts_with('-') => bail!("unknown option {s}"),
            s => o.inputs.push(s.to_owned()),
        }
    }
    if o.abis.is_empty() {
        o.abis.push(Abi::Arm64);
    }
    Ok(o)
}

pub fn run(cmd: &mut Command) -> Result<()> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let status = cmd.status().with_context(|| format!("could not run {program}"))?;
    if !status.success() {
        bail!("{program} failed ({status})");
    }
    Ok(())
}

fn link_args() -> [&'static str; 4] {
    // Refuse unresolved symbols now instead of crashing on the device.
    ["-z", "defs", "-z", "max-page-size=16384"]
}

/// Builds the Cargo project's cdylib and returns the path of the `.so`.
fn cargo_build(tc: &Toolchain, abi: Abi, release: bool, work: &Path) -> Result<PathBuf> {
    let stubs = work.join("stubs").join(abi.dir());
    stubs::generate(tc, abi, &stubs)?;

    let mut flags: Vec<String> = env::var("RUSTFLAGS")
        .unwrap_or_default()
        .split_whitespace()
        .map(String::from)
        .collect();
    flags.push(format!("-Lnative={}", stubs.display()));
    for arg in link_args() {
        flags.push(format!("-Clink-arg={arg}"));
    }

    let triple = abi.triple();
    let linker_var = format!("CARGO_TARGET_{}_LINKER", triple.to_uppercase().replace('-', "_"));
    let mut cmd = Command::new("cargo");
    cmd.args(["build", "--lib", "--target", triple])
        .arg("--message-format=json-render-diagnostics")
        .env(linker_var, &tc.lld)
        .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"))
        .stdout(Stdio::piped());
    if release {
        cmd.arg("--release");
    }
    let mut child = cmd.spawn().context("could not run cargo")?;
    let mut library = None;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let msg: Value = match serde_json::from_str(&line?) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if msg["reason"] == "compiler-artifact"
            && msg["target"]["crate_types"].as_array().is_some_and(|t| t.iter().any(|t| t == "cdylib"))
        {
            library = msg["filenames"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .find(|f| f.ends_with(".so"))
                .map(PathBuf::from);
        }
    }
    if !child.wait()?.success() {
        bail!("cargo build failed (is the target installed? `rustup target add {triple}`)");
    }
    library.context("no cdylib produced; add `crate-type = [\"cdylib\"]` under [lib]")
}

/// Where signing and debugging keys live.
fn config_dir() -> Result<PathBuf> {
    let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")).context("no home directory")?;
    Ok(Path::new(&home).join(".randroid"))
}

fn package_apk(app: &manifest::App, libs: &[(Abi, PathBuf)], out: &Path) -> Result<()> {
    let mut entries = vec![apk::Entry {
        name: "AndroidManifest.xml".into(),
        data: manifest::build(app),
    }];
    for (abi, path) in libs {
        entries.push(apk::Entry {
            name: format!("lib/{}/lib{}.so", abi.dir(), app.lib_name),
            data: fs::read(path).with_context(|| format!("reading {}", path.display()))?,
        });
    }
    fs::create_dir_all(out.parent().unwrap_or(Path::new(".")))?;
    fs::write(out, apk::build(&entries, &apk::Signer::load_or_create(&config_dir()?)?)?)?;
    println!("    APK {}", out.display());
    Ok(())
}

/// Reads the root package of the Cargo project in the current directory.
fn project() -> Result<(manifest::App, PathBuf)> {
    let out = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version=1"])
        .stderr(Stdio::inherit())
        .output()?;
    if !out.status.success() {
        bail!("cargo metadata failed");
    }
    let meta: Value = serde_json::from_slice(&out.stdout)?;
    let here = env::current_dir()?.join("Cargo.toml").canonicalize().context("no Cargo.toml here")?;
    let pkg = meta["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["manifest_path"].as_str().and_then(|m| Path::new(m).canonicalize().ok()) == Some(here.clone()))
        .context("run this from a package directory, not a workspace root")?;
    let name = pkg["name"].as_str().context("package has no name")?;
    let lib_name = name.replace('-', "_");
    let cfg = &pkg["metadata"]["randroid"];
    let text = |key: &str, default: &str| cfg[key].as_str().unwrap_or(default).to_owned();
    let app = manifest::App {
        package: text("package", &format!("dev.randroid.{lib_name}")),
        label: text("label", name),
        version_code: cfg["version-code"].as_u64().unwrap_or(1) as u32,
        version_name: pkg["version"].as_str().unwrap_or("0.1.0").to_owned(),
        debuggable: true,
        permissions: cfg["permissions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .flat_map(randroid::permission_names)
            .collect(),
        cleartext: cfg["cleartext"].as_bool().unwrap_or(false),
        lib_name,
    };
    let target = PathBuf::from(meta["target_directory"].as_str().context("no target directory")?);
    Ok((app, target.join("randroid")))
}

fn build(o: &Options) -> Result<(manifest::App, PathBuf)> {
    let tc = Toolchain::find()?;
    let (mut app, work) = project()?;
    app.debuggable = !o.release;
    let mut libs = Vec::new();
    for &abi in &o.abis {
        libs.push((abi, cargo_build(&tc, abi, o.release, &work)?));
    }
    let profile = if o.release { "release" } else { "debug" };
    let out = work.join(profile).join(format!("{}.apk", app.lib_name));
    package_apk(&app, &libs, &out)?;
    Ok((app, out))
}

/// Links prebuilt LLVM output (clang, Zig, ...) into an APK.
fn pack(o: &Options) -> Result<()> {
    let [abi] = o.abis[..] else { bail!("pack takes exactly one --abi") };
    if o.inputs.is_empty() {
        bail!("pack needs at least one object file or static library");
    }
    let name = o.name.clone().context("pack needs --name")?.replace('-', "_");
    let tc = Toolchain::find()?;
    let work = PathBuf::from("target/randroid");
    let stubs = work.join("stubs").join(abi.dir());
    stubs::generate(&tc, abi, &stubs)?;
    let so = work.join(format!("lib{name}.so"));
    run(Command::new(&tc.lld)
        .args(["-shared", "-soname", &format!("lib{name}.so"), "-u", "ANativeActivity_onCreate"])
        .args(link_args())
        .arg("-o").arg(&so)
        .args(&o.inputs)
        .arg("-L").arg(&stubs)
        .args(["--as-needed", "-landroid", "-lEGL", "-llog", "-lm", "-ldl", "-lc"]))?;
    let app = manifest::App {
        package: o.package.clone().unwrap_or_else(|| format!("dev.randroid.{name}")),
        label: name.clone(),
        version_code: 1,
        version_name: "0.1.0".into(),
        debuggable: !o.release,
        permissions: Vec::new(),
        cleartext: false,
        lib_name: name.clone(),
    };
    package_apk(&app, &[(abi, so)], &work.join(format!("{name}.apk")))
}

fn launch(o: &Options) -> Result<()> {
    let (app, apk) = build(o)?;
    let mut device = Device::connect(o.device.as_deref(), &config_dir()?.join("adbkey.pem"))?;
    println!(" Install {}", app.package);
    device.install(&fs::read(&apk)?)?;
    let activity = format!("{}/android.app.NativeActivity", app.package);
    let reply = device.shell(&format!("am start -n {activity}"))?;
    if reply.contains("Error") {
        bail!("launch failed: {}", reply.trim());
    }
    println!("     Run {activity}");
    Ok(())
}

fn new_project(o: &Options) -> Result<()> {
    let [name] = &o.inputs[..] else { bail!("usage: randroid new <name>") };
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        || !name.starts_with(|c: char| c.is_ascii_alphabetic())
    {
        bail!("name must start with a letter and use only letters, digits, - and _");
    }
    let root = Path::new(name);
    if root.exists() {
        bail!("{name} already exists");
    }
    let runtime = Path::new(env!("CARGO_MANIFEST_DIR")).join("../randroid").canonicalize()?;
    let id = name.replace('-', "_");
    fs::create_dir_all(root.join("src"))?;
    fs::write(
        root.join("Cargo.toml"),
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [lib]\ncrate-type = [\"cdylib\"]\n\n\
             [dependencies]\nrandroid = {{ path = {:?} }}\n\n\
             [package.metadata.randroid]\npackage = \"dev.randroid.{id}\"\nlabel = \"{name}\"\n\n\
             [workspace]\n",
            runtime.display().to_string()
        ),
    )?;
    fs::write(root.join("src/lib.rs"), include_str!("../template.rs"))?;
    fs::write(root.join(".gitignore"), "target/\n")?;
    println!("Created {name}. Next: cd {name} && randroid run");
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some((command, rest)) = args.split_first() else {
        println!("{USAGE}\n\nMinimum Android API level: {MIN_SDK}");
        return Ok(());
    };
    let options = parse(rest)?;
    match command.as_str() {
        "new" => new_project(&options),
        "build" => build(&options).map(drop),
        "run" => launch(&options),
        "pack" => pack(&options),
        _ => bail!("unknown command `{command}`\n\n{USAGE}"),
    }
}
