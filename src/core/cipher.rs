//! 对称加解密：AES-128/192/256、DES、3DES，ECB / CBC，PKCS7 填充。

use aes::{Aes128, Aes192, Aes256};
use cipher::{BlockDecrypt, BlockEncrypt, KeyInit, generic_array::GenericArray};
use des::{Des, TdesEde3};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    Aes128,
    Aes192,
    Aes256,
    Des,
    TripleDes,
}

impl Algorithm {
    pub const ALL: [Algorithm; 5] = [
        Algorithm::Aes128,
        Algorithm::Aes192,
        Algorithm::Aes256,
        Algorithm::Des,
        Algorithm::TripleDes,
    ];
    pub fn label(&self) -> &'static str {
        match self {
            Algorithm::Aes128 => "AES-128",
            Algorithm::Aes192 => "AES-192",
            Algorithm::Aes256 => "AES-256",
            Algorithm::Des => "DES",
            Algorithm::TripleDes => "3DES",
        }
    }
    pub fn display(&self) -> String {
        format!("{}（{} 字节密钥）", self.label(), self.key_bytes())
    }
    pub fn key_bytes(&self) -> usize {
        match self {
            Algorithm::Aes128 => 16,
            Algorithm::Aes192 => 24,
            Algorithm::Aes256 => 32,
            Algorithm::Des => 8,
            Algorithm::TripleDes => 24,
        }
    }
    pub fn block_bytes(&self) -> usize {
        match self {
            Algorithm::Des | Algorithm::TripleDes => 8,
            _ => 16,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Ecb,
    Cbc,
}

impl Mode {
    pub fn display(&self) -> &'static str {
        match self {
            Mode::Ecb => "ECB",
            Mode::Cbc => "CBC",
        }
    }
    pub fn needs_iv(&self) -> bool {
        matches!(self, Mode::Cbc)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyFormat {
    Text,
    Hex,
}

impl KeyFormat {
    pub fn display(&self) -> &'static str {
        match self {
            KeyFormat::Text => "文本",
            KeyFormat::Hex => "十六进制",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Base64,
    Hex,
}

impl Encoding {
    pub fn display(&self) -> &'static str {
        match self {
            Encoding::Base64 => "Base64",
            Encoding::Hex => "十六进制",
        }
    }
}

enum BlockCipher {
    Aes128(Box<Aes128>),
    Aes192(Box<Aes192>),
    Aes256(Box<Aes256>),
    Des(Box<Des>),
    Tdes(Box<TdesEde3>),
}

impl BlockCipher {
    fn new(alg: Algorithm, key: &[u8]) -> Result<Self, String> {
        let wrong = || {
            format!("密钥长度应为 {} 字节，当前 {} 字节", alg.key_bytes(), key.len())
        };
        if key.len() != alg.key_bytes() {
            return Err(wrong());
        }
        Ok(match alg {
            Algorithm::Aes128 => BlockCipher::Aes128(Box::new(Aes128::new(GenericArray::from_slice(key)))),
            Algorithm::Aes192 => BlockCipher::Aes192(Box::new(Aes192::new(GenericArray::from_slice(key)))),
            Algorithm::Aes256 => BlockCipher::Aes256(Box::new(Aes256::new(GenericArray::from_slice(key)))),
            Algorithm::Des => BlockCipher::Des(Box::new(Des::new(GenericArray::from_slice(key)))),
            Algorithm::TripleDes => BlockCipher::Tdes(Box::new(TdesEde3::new(GenericArray::from_slice(key)))),
        })
    }

    fn encrypt_block(&self, block: &mut [u8]) {
        match self {
            BlockCipher::Aes128(c) => c.encrypt_block(GenericArray::from_mut_slice(block)),
            BlockCipher::Aes192(c) => c.encrypt_block(GenericArray::from_mut_slice(block)),
            BlockCipher::Aes256(c) => c.encrypt_block(GenericArray::from_mut_slice(block)),
            BlockCipher::Des(c) => c.encrypt_block(GenericArray::from_mut_slice(block)),
            BlockCipher::Tdes(c) => c.encrypt_block(GenericArray::from_mut_slice(block)),
        }
    }

    fn decrypt_block(&self, block: &mut [u8]) {
        match self {
            BlockCipher::Aes128(c) => c.decrypt_block(GenericArray::from_mut_slice(block)),
            BlockCipher::Aes192(c) => c.decrypt_block(GenericArray::from_mut_slice(block)),
            BlockCipher::Aes256(c) => c.decrypt_block(GenericArray::from_mut_slice(block)),
            BlockCipher::Des(c) => c.decrypt_block(GenericArray::from_mut_slice(block)),
            BlockCipher::Tdes(c) => c.decrypt_block(GenericArray::from_mut_slice(block)),
        }
    }
}

fn check_params(alg: Algorithm, mode: Mode, key: &[u8], iv: Option<&[u8]>) -> Result<(), String> {
    if key.len() != alg.key_bytes() {
        return Err(format!("密钥长度应为 {} 字节，当前 {} 字节", alg.key_bytes(), key.len()));
    }
    if mode.needs_iv() {
        let n = iv.map(|v| v.len()).unwrap_or(0);
        if n != alg.block_bytes() {
            return Err(format!(
                "CBC 模式需要 {} 字节初始向量，当前 {} 字节",
                alg.block_bytes(),
                n
            ));
        }
    }
    Ok(())
}

fn pkcs7_pad(data: &[u8], block: usize) -> Vec<u8> {
    let pad = block - (data.len() % block);
    let mut out = Vec::with_capacity(data.len() + pad);
    out.extend_from_slice(data);
    out.extend(std::iter::repeat(pad as u8).take(pad));
    out
}

pub fn encrypt(
    plaintext: &str,
    alg: Algorithm,
    mode: Mode,
    key: &[u8],
    iv: Option<&[u8]>,
    encoding: Encoding,
) -> Result<String, String> {
    check_params(alg, mode, key, iv)?;
    let cipher = BlockCipher::new(alg, key)?;
    let bs = alg.block_bytes();
    let mut data = pkcs7_pad(plaintext.as_bytes(), bs);
    let mut prev: Vec<u8> = iv.unwrap_or(&[]).to_vec();
    for chunk in data.chunks_mut(bs) {
        if mode.needs_iv() {
            for (i, b) in chunk.iter_mut().enumerate() {
                *b ^= prev[i];
            }
        }
        cipher.encrypt_block(chunk);
        if mode.needs_iv() {
            prev = chunk.to_vec();
        }
    }
    Ok(match encoding {
        Encoding::Base64 => crate::core::encode::b64_encode(&data),
        Encoding::Hex => hex::encode_upper(&data),
    })
}

pub fn decrypt(
    cipher_text: &str,
    alg: Algorithm,
    mode: Mode,
    key: &[u8],
    iv: Option<&[u8]>,
    encoding: Encoding,
) -> Result<String, String> {
    if cipher_text.trim().is_empty() {
        return Err("请填写待解密的密文".into());
    }
    check_params(alg, mode, key, iv)?;
    let label = encoding.display();
    let cleaned: String = cipher_text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut data = match encoding {
        Encoding::Base64 => crate::core::encode::b64_decode_to_bytes(&cleaned)
            .map_err(|_| format!("密文不是合法的 {} 编码", label))?,
        Encoding::Hex => hex::decode(cleaned.trim_start_matches("0x").replace([':', ',', '-', ' '], ""))
            .map_err(|_| format!("密文不是合法的 {} 编码", label))?,
    };
    let bs = alg.block_bytes();
    if data.is_empty() || data.len() % bs != 0 {
        return Err("解密失败：密文长度不是分组长度的整数倍".into());
    }
    let cipher = BlockCipher::new(alg, key)?;
    let mut prev: Vec<u8> = iv.unwrap_or(&[]).to_vec();
    for chunk in data.chunks_mut(bs) {
        let current = chunk.to_vec();
        cipher.decrypt_block(chunk);
        if mode.needs_iv() {
            for (i, b) in chunk.iter_mut().enumerate() {
                *b ^= prev[i];
            }
            prev = current;
        }
    }
    // 校验并去掉 PKCS7 填充
    let pad = *data.last().unwrap() as usize;
    if pad == 0 || pad > bs || data.len() < pad || data[data.len() - pad..].iter().any(|b| *b as usize != pad) {
        return Err("解密失败：密钥不匹配、初始向量错误，或密文已损坏".into());
    }
    data.truncate(data.len() - pad);
    String::from_utf8(data).map_err(|_| "解密结果不是合法的 UTF-8 文本".into())
}

pub fn parse_key_material(text: &str, format: KeyFormat) -> Result<Vec<u8>, String> {
    if text.is_empty() {
        return Err("请填写密钥".into());
    }
    match format {
        KeyFormat::Text => Ok(text.as_bytes().to_vec()),
        KeyFormat::Hex => {
            let cleaned: String = text.chars().filter(|c| !c.is_whitespace() && !matches!(c, ':' | ',' | '-')).collect();
            if cleaned.is_empty() {
                return Err("十六进制内容为空".into());
            }
            if cleaned.len() % 2 != 0 {
                return Err(format!("十六进制长度必须为偶数，当前 {} 个字符", cleaned.len()));
            }
            hex::decode(&cleaned).map_err(|_| "十六进制格式不正确".into())
        }
    }
}

pub fn byte_length(text: &str, format: KeyFormat) -> usize {
    if text.is_empty() {
        return 0;
    }
    match format {
        KeyFormat::Text => text.len(),
        KeyFormat::Hex => {
            let cleaned: String = text.chars().filter(|c| !c.is_whitespace() && !matches!(c, ':' | ',' | '-')).collect();
            cleaned.len() / 2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aes_cbc_roundtrip() {
        let key = b"0123456789abcdef";
        let iv = b"abcdef0123456789";
        let c = encrypt("你好 hello", Algorithm::Aes128, Mode::Cbc, key, Some(iv), Encoding::Base64).unwrap();
        let p = decrypt(&c, Algorithm::Aes128, Mode::Cbc, key, Some(iv), Encoding::Base64).unwrap();
        assert_eq!(p, "你好 hello");
    }
    #[test]
    fn des_ecb_roundtrip() {
        let key = b"8bytekey";
        let c = encrypt("secret", Algorithm::Des, Mode::Ecb, key, None, Encoding::Hex).unwrap();
        let p = decrypt(&c, Algorithm::Des, Mode::Ecb, key, None, Encoding::Hex).unwrap();
        assert_eq!(p, "secret");
    }
    #[test]
    fn tdes_roundtrip() {
        let key = b"0123456789abcdef01234567";
        let iv = b"12345678";
        let c = encrypt("triple des", Algorithm::TripleDes, Mode::Cbc, key, Some(iv), Encoding::Base64).unwrap();
        let p = decrypt(&c, Algorithm::TripleDes, Mode::Cbc, key, Some(iv), Encoding::Base64).unwrap();
        assert_eq!(p, "triple des");
    }
}