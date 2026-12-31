use anyhow::{bail, Context, Result};
use randroid_adb::{usb_devices, Device};
use std::{env, fs, io::Write, path::PathBuf};

const USAGE: &str = "radb [-s <serial|host:port>] <command>

  devices            list USB devices with debugging enabled
  install <apk>      install or update an app
  shell <command>..  run a command on the device
  logcat [args]..    stream the device log";

fn main() -> Result<()> {
    let mut args: Vec<String> = env::args().skip(1).collect();
    let mut target = None;
    if args.first().is_some_and(|a| a == "-s") {
        args.remove(0);
        target = Some((!args.is_empty()).then(|| args.remove(0)).context("-s needs a value")?);
    }
    let Some((command, rest)) = args.split_first() else {
        println!("{USAGE}");
        return Ok(());
    };
    if command == "devices" {
        for d in usb_devices()? {
            println!("{}\t{}", d.serial_number().unwrap_or("?"), d.product_string().unwrap_or("?"));
        }
        return Ok(());
    }
    let connect = || -> Result<Device> {
        let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")).context("no home directory")?;
        Device::connect(target.as_deref(), &PathBuf::from(home).join(".randroid/adbkey.pem"))
    };
    match command.as_str() {
        "install" => {
            let [apk] = rest else { bail!("usage: radb install <apk>") };
            connect()?.install(&fs::read(apk)?)?;
            println!("Success");
        }
        "shell" if !rest.is_empty() => connect()?.follow(&rest.join(" "), &mut |data| {
            let mut out = std::io::stdout();
            let _ = out.write_all(data).and_then(|()| out.flush());
        })?,
        "logcat" => connect()?.follow(&format!("logcat {}", rest.join(" ")), &mut |data| {
            let mut out = std::io::stdout();
            let _ = out.write_all(data).and_then(|()| out.flush());
        })?,
        _ => bail!("{USAGE}"),
    }
    Ok(())
}
