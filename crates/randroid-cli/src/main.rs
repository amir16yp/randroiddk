mod apk;
mod arsc;
mod axml;
mod kit;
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
  randroid export [options]        build a release APK to hand out, in dist/
  randroid keygen <file>           make a release signing key
  randroid pack [options] <file>.. build C, C++ or LLVM IR / objects into an APK

OPTIONS:
  --abi arm64|x86_64   target ABI (repeatable; default arm64)
  --release            optimised, non-debuggable build
  --key <file>         sign with this release key (also RANDROID_KEY)
  --out <dir>          (export) where to put the APK; default: dist
  --icon <png>         (pack) app icon, square, 192 px or more
  --name <name>        (pack) app name
  --package <id>       (pack) application id
  --permission <name>  (pack) repeatable, e.g. internet, vibrate, location
  --cleartext          (pack) allow plain http://
  --bare               (pack) leave out the C API (include/randroid.h)
  --run                (pack) install and launch afterwards
  --device <target>    (run, pack --run) USB serial or host:port; default: USB";

#[derive(Default)]
struct Options {
    abis: Vec<Abi>,
    release: bool,
    name: Option<String>,
    package: Option<String>,
    device: Option<String>,
    permissions: Vec<String>,
    cleartext: bool,
    bare: bool,
    run: bool,
    key: Option<String>,
    out: Option<String>,
    icon: Option<String>,
    inputs: Vec<String>,
}

fn parse(args: &[String]) -> Result<Options> {
    let mut o = Options::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().with_context(|| format!("{a} needs a value"));
        match a.as_str() {
            "--release" => o.release = true,
            "--cleartext" => o.cleartext = true,
            "--bare" => o.bare = true,
            "--run" => o.run = true,
            "--key" => o.key = Some(value()?),
            "--out" => o.out = Some(value()?),
            "--icon" => o.icon = Some(value()?),
            "--permission" => o.permissions.extend(randroid::permission_names(&value()?)),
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
    // On Windows rustc treats any lld as the generic driver: it passes
    // `-flavor gnu` and quotes long argument files to match. Only rust-lld
    // takes that; it sits one folder above ld.lld.
    let linker = match tc.lld.parent().and_then(Path::parent) {
        Some(bin) if cfg!(windows) => bin.join("rust-lld.exe"),
        _ => tc.lld.clone(),
    };
    let linker_var = format!("CARGO_TARGET_{}_LINKER", triple.to_uppercase().replace('-', "_"));
    let mut cmd = Command::new("cargo");
    cmd.args(["build", "--lib", "--target", triple])
        .arg("--message-format=json-render-diagnostics")
        .env(linker_var, &linker)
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

/// Reads and checks an app icon.
fn icon(path: &Path) -> Result<Vec<u8>> {
    let data = fs::read(path).with_context(|| format!("reading icon {}", path.display()))?;
    let (w, h) = arsc::icon_size(&data).context("the icon must be a PNG")?;
    if w != h || !(48..=1024).contains(&w) {
        bail!("the icon must be square and 48 to 1024 px (192 is ideal), not {w}x{h}");
    }
    Ok(data)
}

/// The release key if one was given, else the debug key.
fn signer(key: Option<&Path>) -> Result<apk::Signer> {
    match key {
        Some(path) => apk::Signer::load(path),
        None => apk::Signer::load_or_create(&config_dir()?),
    }
}

/// `--key`, then `RANDROID_KEY`.
fn given_key(o: &Options) -> Option<PathBuf> {
    o.key.clone().map(PathBuf::from).or_else(|| env::var_os("RANDROID_KEY").map(PathBuf::from))
}

fn package_apk(app: &manifest::App, libs: &[(Abi, PathBuf)], key: Option<&Path>, out: &Path) -> Result<()> {
    let mut entries = vec![apk::Entry {
        name: "AndroidManifest.xml".into(),
        data: manifest::build(app),
    }];
    if let Some(data) = &app.icon {
        entries.push(apk::Entry { name: "resources.arsc".into(), data: arsc::icon_table(&app.package) });
        entries.push(apk::Entry { name: arsc::ICON_PATH.into(), data: data.clone() });
    }
    for (abi, path) in libs {
        entries.push(apk::Entry {
            name: format!("lib/{}/lib{}.so", abi.dir(), app.lib_name),
            data: fs::read(path).with_context(|| format!("reading {}", path.display()))?,
        });
    }
    fs::create_dir_all(out.parent().unwrap_or(Path::new(".")))?;
    fs::write(out, apk::build(&entries, &signer(key)?)?)?;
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
        icon: cfg["icon"].as_str().map(|p| icon(Path::new(p))).transpose()?,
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
    package_apk(&app, &libs, given_key(o).as_deref(), &out)?;
    Ok((app, out))
}

/// A release build under a name fit to share.
fn export(mut o: Options) -> Result<()> {
    o.release = true;
    // `signing-key` in Cargo.toml counts only here, so `run` keeps the debug key.
    if given_key(&o).is_none() {
        o.key = signing_key()?;
    }
    let debug_signed = given_key(&o).is_none();
    let (app, apk) = build(&o)?;
    let folder = PathBuf::from(o.out.as_deref().unwrap_or("dist"));
    fs::create_dir_all(&folder)?;
    let out = folder.join(format!("{}-{}.apk", app.lib_name, app.version_name));
    fs::copy(&apk, &out)?;
    println!(" Export {}", out.display());
    if debug_signed {
        println!(
            "warning: signed with this computer's debug key. For an app you will update, \
             run `randroid keygen release.pem` and pass --key release.pem"
        );
    }
    Ok(())
}

/// `signing-key` from the `Cargo.toml` here.
fn signing_key() -> Result<Option<String>> {
    let out = Command::new("cargo").args(["metadata", "--no-deps", "--format-version=1"]).output()?;
    let meta: Value = serde_json::from_slice(&out.stdout).context("cargo metadata failed")?;
    let here = env::current_dir()?.join("Cargo.toml").canonicalize().context("no Cargo.toml here")?;
    Ok(meta["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["manifest_path"].as_str().and_then(|m| Path::new(m).canonicalize().ok()) == Some(here.clone()))
        .and_then(|p| p["metadata"]["randroid"]["signing-key"].as_str())
        .map(String::from))
}

fn keygen(o: &Options) -> Result<()> {
    let [path] = &o.inputs[..] else { bail!("usage: randroid keygen <file>") };
    apk::create_key(Path::new(path), "randroid release")?;
    println!("Created {path}. Back it up and keep it out of git: without it you cannot update your app.");
    Ok(())
}

/// Compiles C, C++, assembly and LLVM IR; objects and libraries pass through.
fn compile(input: &str, index: usize, abi: Abi, work: &Path) -> Result<PathBuf> {
    let path = Path::new(input);
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let cpp = matches!(extension, "cc" | "cpp" | "cxx");
    if !(cpp || matches!(extension, "c" | "s" | "S" | "ll" | "bc")) {
        return Ok(path.to_owned());
    }
    let compiler = env::var(if cpp { "CXX" } else { "CC" })
        .unwrap_or_else(|_| if cpp { "clang++" } else { "clang" }.into());
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("input");
    let object = work.join("obj").join(abi.dir()).join(format!("{index}-{stem}.o"));
    fs::create_dir_all(object.parent().unwrap_or(work))?;
    let mut cmd = Command::new(compiler);
    cmd.arg(format!("--target={}{MIN_SDK}", abi.triple())).args(["-fPIC", "-O2"]);
    if !matches!(extension, "ll" | "bc" | "s") {
        // There are no system headers to find; clang's own cover the basics.
        cmd.arg("-ffreestanding").arg("-I").arg(checkout("randroid-capi/include"));
    }
    if cpp {
        // One clang binary serves both languages.
        cmd.arg("--driver-mode=g++");
        cmd.args(["-fno-exceptions", "-fno-rtti", "-fno-threadsafe-statics"]);
    }
    run(cmd.arg("-c").arg(path).arg("-o").arg(&object))?;
    Ok(object)
}

/// A folder of this repository, next to the crate the tool was built from.
fn checkout(path: &str) -> PathBuf {
    kit::home().join("crates").join(path)
}

/// Builds the static library behind `randroid.h`.
fn c_api(abi: Abi) -> Result<PathBuf> {
    let mut child = Command::new("cargo")
        .args(["build", "--release", "--lib", "--target", abi.triple()])
        .arg("--manifest-path").arg(checkout("randroid-capi/Cargo.toml"))
        .arg("--message-format=json-render-diagnostics")
        .stdout(Stdio::piped())
        .spawn()
        .context("could not run cargo")?;
    let mut library = None;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let Ok(message) = serde_json::from_str::<Value>(&line?) else { continue };
        if message["reason"] == "compiler-artifact" && message["target"]["name"] == "randroid_c" {
            library = message["filenames"][0].as_str().map(PathBuf::from);
        }
    }
    if !child.wait()?.success() {
        bail!("building the C API failed");
    }
    library.context("cargo produced no C API library")
}

/// Links LLVM output (clang, Zig, ...) into an APK.
fn pack(o: &Options) -> Result<()> {
    let [abi] = o.abis[..] else { bail!("pack takes exactly one --abi") };
    if o.inputs.is_empty() {
        bail!("pack needs at least one source, object file or static library");
    }
    let name = o.name.clone().context("pack needs --name")?.replace('-', "_");
    let tc = Toolchain::find()?;
    let work = PathBuf::from("target/randroid");
    let stubs = work.join("stubs").join(abi.dir());
    stubs::generate(&tc, abi, &stubs)?;
    let mut inputs = Vec::new();
    for (i, input) in o.inputs.iter().enumerate() {
        inputs.push(compile(input, i, abi, &work)?);
    }
    // Only the entry point needs to be visible to Android.
    let exports = work.join("exports.map");
    fs::write(&exports, "{ global: ANativeActivity_onCreate; local: *; };\n")?;
    if !o.bare {
        inputs.push(c_api(abi)?);
    }
    let so = work.join(format!("lib{name}.so"));
    run(Command::new(&tc.lld)
        .args(["-shared", "-soname", &format!("lib{name}.so"), "-u", "ANativeActivity_onCreate"])
        .args(link_args())
        .args(["--gc-sections", "--eh-frame-hdr"])
        .args(o.release.then_some("--strip-debug"))
        .arg(format!("--version-script={}", exports.display()))
        .arg("-o").arg(&so)
        .args(&inputs)
        .arg("-L").arg(&stubs)
        .args(["--as-needed", "-landroid", "-lEGL", "-llog", "-lm", "-ldl", "-lc"]))?;
    let app = manifest::App {
        package: o.package.clone().unwrap_or_else(|| format!("dev.randroid.{name}")),
        label: name.clone(),
        version_code: 1,
        version_name: "0.1.0".into(),
        debuggable: !o.release,
        permissions: o.permissions.clone(),
        cleartext: o.cleartext,
        icon: o.icon.as_deref().map(|p| icon(Path::new(p))).transpose()?,
        lib_name: name.clone(),
    };
    let apk = work.join(format!("{name}.apk"));
    package_apk(&app, &[(abi, so)], given_key(o).as_deref(), &apk)?;
    if o.run {
        start(o, &app, &apk)?;
    }
    Ok(())
}

fn launch(o: &Options) -> Result<()> {
    let (app, apk) = build(o)?;
    start(o, &app, &apk)
}

/// Installs the APK and launches it.
fn start(o: &Options, app: &manifest::App, apk: &Path) -> Result<()> {
    let mut device = Device::connect(o.device.as_deref(), &config_dir()?.join("adbkey.pem"))?;
    println!(" Install {}", app.package);
    device.install(&fs::read(apk)?)?;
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
    // Not canonicalised: Cargo cannot read the `\\?\` paths that gives on Windows.
    let runtime = std::path::absolute(checkout("randroid"))?;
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
            runtime.display().to_string().replace('\\', "/")
        ),
    )?;
    fs::write(root.join("src/lib.rs"), include_str!("../template.rs"))?;
    fs::write(root.join(".gitignore"), "target/\ndist/\n*.pem\n")?;
    println!("Created {name}. Next: cd {name} && randroid run");
    Ok(())
}

fn main() -> Result<()> {
    kit::use_bundled_tools();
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
        "export" => export(options),
        "keygen" => keygen(&options),
        "pack" => pack(&options),
        _ => bail!("unknown command `{command}`\n\n{USAGE}"),
    }
}
