//! The host's identity. A device remembers the public key once its user taps
//! "Allow", so the key is stored and reused.

use anyhow::{anyhow, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use rsa::{
    pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding},
    traits::PublicKeyParts,
    BigUint, Pkcs1v15Sign, RsaPrivateKey,
};
use sha1::Sha1;
use std::{fs, io::Write, path::Path};

const WORDS: usize = 64; // RSA-2048

pub struct Key(RsaPrivateKey);

impl Key {
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if path.exists() {
            let pem = fs::read_to_string(path)?;
            return Ok(Self(RsaPrivateKey::from_pkcs8_pem(&pem).context("unreadable adb key")?));
        }
        let key = RsaPrivateKey::new(&mut rand::thread_rng(), WORDS * 32)?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(path)?.write_all(key.to_pkcs8_pem(LineEnding::LF)?.as_bytes())?;
        Ok(Self(key))
    }

    /// Signs the challenge adbd sends. ADB treats the token as a SHA-1 digest.
    pub fn sign(&self, token: &[u8]) -> Result<Vec<u8>> {
        self.0
            .sign(Pkcs1v15Sign::new::<Sha1>(), token)
            .map_err(|e| anyhow!("could not sign the device's challenge: {e}"))
    }

    /// The public key in the layout adbd expects: Android's Montgomery-form
    /// struct, base64 encoded, followed by a name for the host.
    pub fn public(&self) -> Vec<u8> {
        let n = self.0.n();
        let rr = (BigUint::from(1u8) << (WORDS * 64)) % n;
        let le = |v: &BigUint| {
            let mut bytes = v.to_bytes_le();
            bytes.resize(WORDS * 4, 0);
            bytes
        };
        let modulus = le(n);
        let n0 = u32::from_le_bytes(modulus[..4].try_into().unwrap());
        // Newton's method for the inverse of an odd number modulo 2^32.
        let mut inv = 1u32;
        for _ in 0..5 {
            inv = inv.wrapping_mul(2u32.wrapping_sub(n0.wrapping_mul(inv)));
        }

        let mut blob = Vec::new();
        blob.extend((WORDS as u32).to_le_bytes());
        blob.extend(inv.wrapping_neg().to_le_bytes());
        blob.extend(modulus);
        blob.extend(le(&rr));
        let mut e = self.0.e().to_bytes_le();
        e.resize(4, 0);
        blob.extend(e);

        let mut out = STANDARD.encode(blob).into_bytes();
        out.extend(b" randroid@host\0");
        out
    }
}
