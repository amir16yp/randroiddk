use anyhow::{bail, Context, Result};
use nusb::{
    transfer::{Buffer, Bulk, In, Out},
    DeviceInfo, Endpoint, MaybeFuture,
};
use std::{
    io::{Read, Write},
    net::TcpStream,
    time::Duration,
};

/// How bytes reach adbd. Each call moves one protocol header or payload.
pub trait Transport {
    fn send(&mut self, data: &[u8]) -> Result<()>;
    fn recv(&mut self, len: usize, timeout: Duration) -> Result<Vec<u8>>;
}

pub struct Tcp(pub TcpStream);

impl Transport for Tcp {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        Ok(self.0.write_all(data)?)
    }

    fn recv(&mut self, len: usize, timeout: Duration) -> Result<Vec<u8>> {
        self.0.set_read_timeout(Some(timeout))?;
        let mut data = vec![0; len];
        self.0.read_exact(&mut data).context("no reply from device")?;
        Ok(data)
    }
}

/// Class, subclass and protocol that mark a USB interface as ADB.
const ADB_INTERFACE: (u8, u8, u8) = (0xff, 0x42, 0x01);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

fn adb_interface(d: &DeviceInfo) -> Option<u8> {
    d.interfaces()
        .find(|i| (i.class(), i.subclass(), i.protocol()) == ADB_INTERFACE)
        .map(|i| i.interface_number())
}

/// Attached devices that have USB debugging enabled.
pub fn usb_devices() -> Result<Vec<DeviceInfo>> {
    Ok(nusb::list_devices().wait()?.filter(|d| adb_interface(d).is_some()).collect())
}

pub struct Usb {
    input: Endpoint<Bulk, In>,
    output: Endpoint<Bulk, Out>,
}

impl Usb {
    pub fn open(info: &DeviceInfo) -> Result<Self> {
        let number = adb_interface(info).context("device has no ADB interface")?;
        let interface = info
            .open()
            .wait()?
            .claim_interface(number)
            .wait()
            .context("could not claim the device; stop any adb server (`adb kill-server`)")?;
        let (mut input, mut output) = (None, None);
        for endpoint in interface.descriptor().context("no interface descriptor")?.endpoints() {
            let address = endpoint.address();
            if address & 0x80 != 0 {
                input = Some(interface.endpoint::<Bulk, In>(address)?);
            } else {
                output = Some(interface.endpoint::<Bulk, Out>(address)?);
            }
        }
        Ok(Self {
            input: input.context("no bulk IN endpoint")?,
            output: output.context("no bulk OUT endpoint")?,
        })
    }

    fn write(&mut self, data: Vec<u8>) -> Result<()> {
        let len = data.len();
        let done = self.output.transfer_blocking(data.into(), WRITE_TIMEOUT);
        done.status.context("USB write failed")?;
        if done.actual_len != len {
            bail!("short USB write");
        }
        Ok(())
    }
}

impl Transport for Usb {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        self.write(data.to_vec())?;
        // A transfer that fills its last packet needs an empty one to end it.
        if !data.is_empty() && data.len() % self.output.max_packet_size() == 0 {
            self.write(Vec::new())?;
        }
        Ok(())
    }

    fn recv(&mut self, len: usize, timeout: Duration) -> Result<Vec<u8>> {
        let mut data = Vec::with_capacity(len);
        while data.len() < len {
            // IN transfers must be a whole number of packets.
            let want = (len - data.len()).next_multiple_of(self.input.max_packet_size());
            let done = self.input.transfer_blocking(Buffer::new(want), timeout);
            done.status.context("no reply from device")?;
            data.extend_from_slice(&done.buffer[..done.actual_len]);
        }
        if data.len() != len {
            bail!("device sent more data than announced");
        }
        Ok(data)
    }
}
