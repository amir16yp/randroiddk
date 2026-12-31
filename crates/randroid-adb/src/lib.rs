//! A small ADB host. It speaks the ADB protocol straight to `adbd`, over USB or
//! TCP, so neither the SDK's `adb` nor its background server is needed.
//!
//! Wireless debugging (the TLS-paired kind) is not supported.

mod key;
mod transport;

use anyhow::{bail, Context, Result};
use key::Key;
use std::{
    net::{TcpStream, ToSocketAddrs},
    path::Path,
    time::Duration,
};
use transport::{Tcp, Transport, Usb};

pub use transport::usb_devices;

const fn id(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}
const CNXN: u32 = id(b"CNXN");
const AUTH: u32 = id(b"AUTH");
const OPEN: u32 = id(b"OPEN");
const OKAY: u32 = id(b"OKAY");
const WRTE: u32 = id(b"WRTE");
const CLSE: u32 = id(b"CLSE");
const STLS: u32 = id(b"STLS");

const AUTH_TOKEN: u32 = 1;
const AUTH_SIGNATURE: u32 = 2;
const AUTH_PUBLIC_KEY: u32 = 3;

const VERSION: u32 = 0x0100_0001;
const MAX_DATA: usize = 256 * 1024;
const TIMEOUT: Duration = Duration::from_secs(120);
/// Time allowed for the person to answer the prompt on the device.
const APPROVAL_TIMEOUT: Duration = Duration::from_secs(90);

struct Message {
    command: u32,
    arg0: u32,
    arg1: u32,
    data: Vec<u8>,
}

fn header(command: u32, arg0: u32, arg1: u32, data: &[u8]) -> Vec<u8> {
    let checksum = data.iter().fold(0u32, |sum, &b| sum.wrapping_add(b.into()));
    [command, arg0, arg1, data.len() as u32, checksum, !command]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect()
}

pub struct Device {
    transport: Box<dyn Transport>,
    max_data: usize,
    next_id: u32,
}

/// One open service on the device.
struct Stream {
    local: u32,
    remote: u32,
    /// Output that arrived while we were still writing.
    pending: Vec<u8>,
    closed: bool,
}

impl Device {
    /// Connects over USB. `serial` picks a device when several are attached.
    pub fn usb(serial: Option<&str>, key_path: &Path) -> Result<Self> {
        let mut found = usb_devices()?;
        if let Some(serial) = serial {
            found.retain(|d| d.serial_number() == Some(serial));
        }
        match found.as_slice() {
            [] => bail!("no device with USB debugging enabled was found"),
            [one] => Self::handshake(Box::new(Usb::open(one)?), key_path),
            _ => bail!("several devices attached; choose one by serial"),
        }
    }

    /// Connects to `host:port`, e.g. an emulator or a device after `adb tcpip`.
    pub fn tcp(address: &str, key_path: &Path) -> Result<Self> {
        let address = address.to_socket_addrs()?.next().context("unknown host")?;
        let stream = TcpStream::connect_timeout(&address, Duration::from_secs(5))?;
        Self::handshake(Box::new(Tcp(stream)), key_path)
    }

    /// `target` is a `host:port`, a USB serial, or `None` for the only USB device.
    pub fn connect(target: Option<&str>, key_path: &Path) -> Result<Self> {
        match target {
            Some(t) if t.contains(':') => Self::tcp(t, key_path),
            serial => Self::usb(serial, key_path),
        }
    }

    fn handshake(transport: Box<dyn Transport>, key_path: &Path) -> Result<Self> {
        let key = Key::load_or_create(key_path)?;
        let mut device = Device { transport, max_data: 4096, next_id: 1 };
        device.send(CNXN, VERSION, MAX_DATA as u32, b"host::features=cmd\0")?;

        let (mut signed, mut offered) = (false, false);
        loop {
            let timeout = if offered { APPROVAL_TIMEOUT } else { Duration::from_secs(10) };
            let message = device.recv(timeout).context(if offered {
                "the device did not authorise this computer; unlock it and tap Allow"
            } else {
                "handshake failed; unplug and reconnect the device"
            })?;
            match message.command {
                CNXN => {
                    device.max_data = (message.arg1 as usize).min(MAX_DATA);
                    return Ok(device);
                }
                AUTH if message.arg0 == AUTH_TOKEN => {
                    if !signed {
                        signed = true;
                        let signature = key.sign(&message.data)?;
                        device.send(AUTH, AUTH_SIGNATURE, 0, &signature)?;
                    } else if !offered {
                        offered = true;
                        eprintln!("Allow this computer in the prompt on your device...");
                        device.send(AUTH, AUTH_PUBLIC_KEY, 0, &key.public())?;
                    }
                }
                STLS => bail!("this port needs TLS pairing (wireless debugging), which is not supported; use USB"),
                _ => {} // leftovers from an earlier session
            }
        }
    }

    fn send(&mut self, command: u32, arg0: u32, arg1: u32, data: &[u8]) -> Result<()> {
        self.transport.send(&header(command, arg0, arg1, data))?;
        if !data.is_empty() {
            self.transport.send(data)?;
        }
        Ok(())
    }

    fn recv(&mut self, timeout: Duration) -> Result<Message> {
        let head = self.transport.recv(24, timeout)?;
        let word = |i: usize| u32::from_le_bytes(head[i * 4..i * 4 + 4].try_into().unwrap());
        let length = word(3) as usize;
        if word(5) != !word(0) || length > MAX_DATA {
            bail!("garbled message from device; reconnect it");
        }
        let data = if length == 0 { Vec::new() } else { self.transport.recv(length, timeout)? };
        Ok(Message { command: word(0), arg0: word(1), arg1: word(2), data })
    }

    /// The next message addressed to `stream`.
    fn recv_for(&mut self, local: u32, timeout: Duration) -> Result<Message> {
        loop {
            let message = self.recv(timeout)?;
            if message.arg1 == local {
                return Ok(message);
            }
        }
    }

    fn open(&mut self, service: &str) -> Result<Stream> {
        let local = self.next_id;
        self.next_id += 1;
        self.send(OPEN, local, 0, format!("{service}\0").as_bytes())?;
        let reply = self.recv_for(local, TIMEOUT)?;
        if reply.command != OKAY {
            bail!("device refused `{service}`");
        }
        Ok(Stream { local, remote: reply.arg0, pending: Vec::new(), closed: false })
    }

    fn write(&mut self, stream: &mut Stream, data: &[u8]) -> Result<()> {
        for chunk in data.chunks(self.max_data) {
            self.send(WRTE, stream.local, stream.remote, chunk)?;
            loop {
                let message = self.recv_for(stream.local, TIMEOUT)?;
                match message.command {
                    OKAY => break,
                    WRTE => {
                        stream.pending.extend(message.data);
                        self.send(OKAY, stream.local, stream.remote, &[])?;
                    }
                    CLSE => bail!(
                        "device closed the stream early: {}",
                        String::from_utf8_lossy(&stream.pending).trim()
                    ),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// Passes output to `sink` until the service ends.
    fn drain(&mut self, mut stream: Stream, timeout: Duration, sink: &mut dyn FnMut(&[u8])) -> Result<()> {
        sink(&stream.pending);
        while !stream.closed {
            let message = self.recv_for(stream.local, timeout)?;
            match message.command {
                WRTE => {
                    sink(&message.data);
                    self.send(OKAY, stream.local, stream.remote, &[])?;
                }
                CLSE => {
                    stream.closed = true;
                    self.send(CLSE, stream.local, stream.remote, &[])?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn output(&mut self, stream: Stream) -> Result<String> {
        let mut out = Vec::new();
        self.drain(stream, TIMEOUT, &mut |data| out.extend_from_slice(data))?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Runs a shell command on the device and returns what it printed.
    pub fn shell(&mut self, command: &str) -> Result<String> {
        let stream = self.open(&format!("shell:{command}"))?;
        self.output(stream)
    }

    /// Runs a long-lived command such as `logcat`, passing output along as it
    /// arrives. Returns when the command exits.
    pub fn follow(&mut self, command: &str, sink: &mut dyn FnMut(&[u8])) -> Result<()> {
        let stream = self.open(&format!("shell:{command}"))?;
        self.drain(stream, Duration::from_secs(60 * 60 * 24), sink)
    }

    /// Installs or updates an app, streaming the APK to the package manager.
    pub fn install(&mut self, apk: &[u8]) -> Result<()> {
        let mut stream = self.open(&format!("exec:cmd package install -r -S {}", apk.len()))?;
        self.write(&mut stream, apk)?;
        let reply = self.output(stream)?;
        if !reply.contains("Success") {
            bail!("install failed: {}", reply.trim());
        }
        Ok(())
    }
}
