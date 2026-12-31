//! The smallest `resources.arsc` that can name one app icon.

use crate::axml::{chunk, strings, u16le, u32le};

/// The id of `mipmap/icon` in [`icon_table`].
pub const ICON_ID: u32 = 0x7f01_0000;
pub const ICON_PATH: &str = "res/icon.png";

/// The PNG's size in the APK is for 192 px icons, the densest screens.
const DENSITY: u16 = 640;

pub fn icon_table(package: &str) -> Vec<u8> {
    // One type, holding one entry.
    let mut spec = vec![1, 0, 0, 0];
    u32le(&mut spec, 1);
    u32le(&mut spec, 0); // no configuration changes it

    let mut config = [0u8; 64];
    config[0] = 64;
    config[14..16].copy_from_slice(&DENSITY.to_le_bytes());

    let header = 20 + config.len() as u16;
    let mut kind = vec![1, 0, 0, 0];
    u32le(&mut kind, 1); // entries
    u32le(&mut kind, u32::from(header) + 4); // where they start
    kind.extend(config);
    u32le(&mut kind, 0); // offset of the only entry
    u16le(&mut kind, 8);
    u16le(&mut kind, 0);
    u32le(&mut kind, 0); // its name: key 0
    u16le(&mut kind, 8);
    kind.extend([0, 0x03]); // a string
    u32le(&mut kind, 0); // value 0 of the table's strings

    let types = strings(&["mipmap".into()]);
    let keys = strings(&["icon".into()]);
    const PACKAGE_HEADER: usize = 288;
    let mut body = Vec::new();
    u32le(&mut body, ICON_ID >> 24);
    let mut name: Vec<u16> = package.encode_utf16().take(127).collect();
    name.resize(128, 0);
    name.iter().for_each(|u| u16le(&mut body, *u));
    u32le(&mut body, PACKAGE_HEADER as u32);
    u32le(&mut body, 1); // last public type
    u32le(&mut body, (PACKAGE_HEADER + types.len()) as u32);
    u32le(&mut body, 1); // last public key
    u32le(&mut body, 0); // type id offset
    body.extend(types);
    body.extend(keys);
    body.extend(chunk(0x0202, 16, &spec));
    body.extend(chunk(0x0201, header, &kind));

    let mut table = Vec::new();
    u32le(&mut table, 1); // packages
    table.extend(strings(&[ICON_PATH.into()]));
    table.extend(chunk(0x0200, PACKAGE_HEADER as u16, &body));
    chunk(0x0002, 12, &table)
}

/// Checks that `data` is a PNG fit for an icon, returning its size.
pub fn icon_size(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 24 || !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let number = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap_or_default());
    Some((number(16), number(20)))
}
