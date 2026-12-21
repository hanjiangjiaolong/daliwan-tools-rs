//! 消息摘要：MD5 / SHA-1 / SHA-256 / SHA-384 / SHA-512。

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HashAlgorithm {
    Md5,
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

impl HashAlgorithm {
    pub const ALL: [HashAlgorithm; 5] = [
        HashAlgorithm::Md5,
        HashAlgorithm::Sha1,
        HashAlgorithm::Sha256,
        HashAlgorithm::Sha384,
        HashAlgorithm::Sha512,
    ];

    pub fn jdk_name(&self) -> &'static str {
        match self {
            HashAlgorithm::Md5 => "MD5",
            HashAlgorithm::Sha1 => "SHA-1",
            HashAlgorithm::Sha256 => "SHA-256",
            HashAlgorithm::Sha384 => "SHA-384",
            HashAlgorithm::Sha512 => "SHA-512",
        }
    }

    /// 下拉框展示名称
    pub fn display(&self) -> &'static str {
        match self {
            HashAlgorithm::Md5 => "MD5（32 位）",
            other => other.jdk_name(),
        }
    }

    pub fn hex_len(&self) -> usize {
        match self {
            HashAlgorithm::Md5 => 32,
            HashAlgorithm::Sha1 => 40,
            HashAlgorithm::Sha256 => 64,
            HashAlgorithm::Sha384 => 96,
            HashAlgorithm::Sha512 => 128,
        }
    }

    pub fn bit_len(&self) -> usize {
        self.hex_len() * 4
    }

    pub fn supports_16(&self) -> bool {
        matches!(self, HashAlgorithm::Md5)
    }
}

#[derive(Clone, Debug)]
pub struct HashResult {
    pub algorithm: HashAlgorithm,
    /// 小写十六进制
    pub hex: String,
}

impl HashResult {
    pub fn hex_lower(&self) -> &str {
        &self.hex
    }
    pub fn hex_upper(&self) -> String {
        self.hex.to_uppercase()
    }
    pub fn bytes(&self) -> Vec<u8> {
        hex::decode(&self.hex).unwrap_or_default()
    }
    pub fn base64(&self) -> String {
        B64.encode(self.bytes())
    }
    pub fn hex16_lower(&self) -> String {
        if self.algorithm.supports_16() {
            self.hex[8..24].to_string()
        } else {
            String::new()
        }
    }
    pub fn hex16_upper(&self) -> String {
        self.hex16_lower().to_uppercase()
    }
}

pub fn hash_bytes(data: &[u8], algorithm: HashAlgorithm) -> HashResult {
    let bytes: Vec<u8> = match algorithm {
        HashAlgorithm::Md5 => Md5::digest(data).to_vec(),
        HashAlgorithm::Sha1 => Sha1::digest(data).to_vec(),
        HashAlgorithm::Sha256 => Sha256::digest(data).to_vec(),
        HashAlgorithm::Sha384 => Sha384::digest(data).to_vec(),
        HashAlgorithm::Sha512 => Sha512::digest(data).to_vec(),
    };
    HashResult { algorithm, hex: hex::encode(bytes) }
}

pub fn hash_text(text: &str, algorithm: HashAlgorithm) -> HashResult {
    hash_bytes(text.as_bytes(), algorithm)
}

pub fn hash_file(path: &std::path::Path, algorithm: HashAlgorithm) -> std::io::Result<HashResult> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 64 * 1024];
    let hex = match algorithm {
        HashAlgorithm::Md5 => {
            let mut h = Md5::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 { break; }
                h.update(&buf[..n]);
            }
            hex::encode(h.finalize())
        }
        HashAlgorithm::Sha1 => {
            let mut h = Sha1::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 { break; }
                h.update(&buf[..n]);
            }
            hex::encode(h.finalize())
        }
        HashAlgorithm::Sha256 => {
            let mut h = Sha256::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 { break; }
                h.update(&buf[..n]);
            }
            hex::encode(h.finalize())
        }
        HashAlgorithm::Sha384 => {
            let mut h = Sha384::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 { break; }
                h.update(&buf[..n]);
            }
            hex::encode(h.finalize())
        }
        HashAlgorithm::Sha512 => {
            let mut h = Sha512::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 { break; }
                h.update(&buf[..n]);
            }
            hex::encode(h.finalize())
        }
    };
    Ok(HashResult { algorithm, hex })
}