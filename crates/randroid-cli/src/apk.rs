//! Zip writing and APK Signature Scheme v2.

use anyhow::{anyhow, Context, Result};
use rcgen::{CertificateParams, DnType, KeyPair, PublicKeyData, PKCS_ECDSA_P256_SHA256};
use ring::{
    digest::{digest, SHA256},
    rand::SystemRandom,
    signature::{EcdsaKeyPair, ECDSA_P256_SHA256_ASN1_SIGNING},
};
use std::{fs, path::Path};

/// Native libraries are mapped straight from the APK, so they must sit on a
/// page boundary. 16 KiB covers current and newer devices.
const LIB_ALIGN: usize = 16384;

pub struct Entry {
    pub name: String,
    pub data: Vec<u8>,
}

struct Zip {
    body: Vec<u8>,
    central: Vec<u8>,
    count: u16,
}

fn put16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn zip(entries: &[Entry]) -> Result<Zip> {
    let mut z = Zip { body: Vec::new(), central: Vec::new(), count: 0 };
    for e in entries {
        let offset = u32::try_from(z.body.len()).context("APK too large")?;
        let size = u32::try_from(e.data.len()).context("file too large")?;
        let crc = crc32fast::hash(&e.data);
        let align = if e.name.ends_with(".so") { LIB_ALIGN } else { 4 };

        let start = z.body.len() + 30 + e.name.len();
        let mut pad = start.next_multiple_of(align) - start;
        // An extra field needs at least a 4-byte header plus 2 bytes of payload.
        while pad != 0 && pad < 6 {
            pad += align;
        }
        let mut extra = Vec::new();
        if pad != 0 {
            put16(&mut extra, 0xd935);
            put16(&mut extra, (pad - 4) as u16);
            put16(&mut extra, align as u16);
            extra.resize(pad, 0);
        }

        // version, flags, method (stored), time, date (1980-01-01), crc, sizes
        let mut common = Vec::new();
        for v in [20, 0x0800, 0, 0, 0x21] {
            put16(&mut common, v);
        }
        put32(&mut common, crc);
        put32(&mut common, size);
        put32(&mut common, size);
        put16(&mut common, e.name.len() as u16);

        put32(&mut z.body, 0x0403_4b50);
        z.body.extend(&common);
        put16(&mut z.body, extra.len() as u16);
        z.body.extend(e.name.as_bytes());
        z.body.extend(&extra);
        z.body.extend(&e.data);

        put32(&mut z.central, 0x0201_4b50);
        put16(&mut z.central, 20);
        z.central.extend(&common);
        z.central.extend([0; 12]); // extra, comment, disk, attributes
        put32(&mut z.central, offset);
        z.central.extend(e.name.as_bytes());
        z.count += 1;
    }
    Ok(z)
}

fn end_record(z: &Zip, central_offset: usize) -> Vec<u8> {
    let mut out = Vec::new();
    put32(&mut out, 0x0605_4b50);
    put32(&mut out, 0); // disk numbers
    put16(&mut out, z.count);
    put16(&mut out, z.count);
    put32(&mut out, z.central.len() as u32);
    put32(&mut out, central_offset as u32);
    put16(&mut out, 0);
    out
}

/// Length-prefixed byte string.
fn lp(data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(data);
    out
}

fn content_digest(sections: [&[u8]; 3]) -> Vec<u8> {
    let mut digests = Vec::new();
    let mut count = 0u32;
    for chunk in sections.iter().flat_map(|s| s.chunks(1 << 20)) {
        let mut buf = vec![0xa5];
        buf.extend(lp(chunk));
        digests.extend_from_slice(digest(&SHA256, &buf).as_ref());
        count += 1;
    }
    let mut top = vec![0x5a];
    put32(&mut top, count);
    top.extend(digests);
    digest(&SHA256, &top).as_ref().to_vec()
}

fn generate(name: &str) -> Result<(KeyPair, rcgen::Certificate)> {
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)?;
    let mut params = CertificateParams::default();
    params.distinguished_name.push(DnType::CommonName, name);
    params.not_after = rcgen::date_time_ymd(2060, 1, 1);
    let cert = params.self_signed(&key)?;
    Ok((key, cert))
}

/// Never overwrites: a lost key cannot be made again.
fn write_secret(path: &Path, text: &str) -> Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path).with_context(|| format!("creating {}", path.display()))?;
    std::io::Write::write_all(&mut file, text.as_bytes())?;
    Ok(())
}

/// Writes a new release key and its certificate to one file.
pub fn create_key(path: &Path, name: &str) -> Result<()> {
    let (key, cert) = generate(name)?;
    write_secret(path, &(key.serialize_pem() + &cert.pem()))
}

pub struct Signer {
    key: KeyPair,
    cert: Vec<u8>,
}

impl Signer {
    /// Loads the key in `dir`, creating one on first use. Reusing it matters:
    /// Android only lets an update install over an app signed by the same key.
    pub fn load_or_create(dir: &Path) -> Result<Self> {
        let path = dir.join("debug.key.pem");
        let cert_path = dir.join("debug.cert.der");
        if path.exists() {
            let key = KeyPair::from_pem(&fs::read_to_string(&path)?)?;
            let cert = fs::read(&cert_path).context("signing certificate is missing")?;
            return Ok(Self { key, cert });
        }
        fs::create_dir_all(dir)?;
        let (key, cert) = generate("randroid debug")?;
        fs::write(&cert_path, cert.der())?;
        write_secret(&path, &key.serialize_pem())?;
        Ok(Self { key, cert: cert.der().to_vec() })
    }

    /// A release key made by [`create_key`].
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).with_context(|| format!("reading key {}", path.display()))?;
        let blocks = pem::parse_many(&text).context("not a PEM key file")?;
        let find = |tag: &str| blocks.iter().find(|b| b.tag() == tag).with_context(|| format!("no {tag} in the key file"));
        let key = KeyPair::from_pem(&pem::encode(find("PRIVATE KEY")?))?;
        let cert = find("CERTIFICATE")?.contents().to_vec();
        Ok(Self { key, cert })
    }

    fn sign(&self, data: &[u8]) -> Result<Vec<u8>> {
        let rng = SystemRandom::new();
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &self.key.serialize_der(), &rng)
            .map_err(|e| anyhow!("bad signing key: {e}"))?;
        let sig = pair.sign(&rng, data).map_err(|_| anyhow!("signing failed"))?;
        Ok(sig.as_ref().to_vec())
    }
}

/// Zips `entries` and signs the result.
pub fn build(entries: &[Entry], signer: &Signer) -> Result<Vec<u8>> {
    const ECDSA_SHA256: u32 = 0x0201;
    let z = zip(entries)?;
    let signing_block_offset = z.body.len();

    // The digest treats the central directory as if no signing block existed.
    let eocd = end_record(&z, signing_block_offset);
    let digest = content_digest([&z.body, &z.central, &eocd]);

    let algorithm_and = |bytes: &[u8]| {
        let mut v = ECDSA_SHA256.to_le_bytes().to_vec();
        v.extend(lp(bytes));
        lp(&v)
    };
    let mut signed = lp(&algorithm_and(&digest));
    signed.extend(lp(&lp(&signer.cert)));
    signed.extend(lp(&[])); // additional attributes

    let mut block = lp(&signed);
    block.extend(lp(&algorithm_and(&signer.sign(&signed)?)));
    block.extend(lp(&signer.key.subject_public_key_info()));
    let value = lp(&lp(&block));

    let mut pair = (value.len() as u64 + 4).to_le_bytes().to_vec();
    put32(&mut pair, 0x7109_871a);
    pair.extend(value);
    let size = (pair.len() + 8 + 16) as u64;

    let mut apk = z.body.clone();
    apk.extend(size.to_le_bytes());
    apk.extend(pair);
    apk.extend(size.to_le_bytes());
    apk.extend(b"APK Sig Block 42");
    let central_offset = apk.len();
    apk.extend(&z.central);
    apk.extend(end_record(&z, central_offset));
    Ok(apk)
}
