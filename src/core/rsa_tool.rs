//! RSA：密钥生成、公钥加密 / 私钥解密（PKCS#1 v1.5，自动分段）、SHA256withRSA 签名验签。

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey, LineEnding};
use rsa::signature::{SignatureEncoding, Signer, Verifier};
use rand_core::OsRng;
use rsa::traits::PublicKeyParts;
use rsa::Pkcs1v15Encrypt;
use rsa::{RsaPrivateKey, RsaPublicKey};

pub const PEM_LINE: usize = 64;
const PADDING_OVERHEAD: usize = 11;

pub struct KeyPairText {
    pub private_pem: String,
    pub public_pem: String,
}

fn to_pem(label: &str, der: &[u8]) -> String {
    let b64 = B64.encode(der);
    let mut out = String::new();
    out.push_str(&format!("-----BEGIN {}-----\n", label));
    let bytes = b64.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let end = (i + PEM_LINE).min(bytes.len());
        out.push_str(std::str::from_utf8(&bytes[i..end]).unwrap());
        out.push('\n');
        i += PEM_LINE;
    }
    out.push_str(&format!("-----END {}-----", label));
    out
}

fn decode_pem(pem: &str, label: &str) -> Result<Vec<u8>, String> {
    if pem.trim().is_empty() {
        return Err(format!("{}为空", label));
    }
    let mut content = String::new();
    for line in pem.lines() {
        let t = line.trim();
        if t.starts_with("-----BEGIN") || t.starts_with("-----END") {
            continue;
        }
        content.push_str(t);
    }
    let cleaned: String = content.chars().filter(|c| !c.is_whitespace()).collect();
    B64.decode(cleaned.as_bytes()).map_err(|_| format!("{}不是合法的 Base64 内容", label))
}

fn parse_public_key(pem: &str) -> Result<RsaPublicKey, String> {
    let der = decode_pem(pem, "公钥")?;
    RsaPublicKey::from_public_key_der(&der)
        .or_else(|_| {
            // 也兼容直接给出 PKCS#1 RSAPublicKey 的情况
            rsa::pkcs1::DecodeRsaPublicKey::from_pkcs1_der(&der)
        })
        .map_err(|_| "公钥格式不正确，应为 X.509/SPKI 编码的 RSA 公钥".to_string())
}

fn parse_private_key(pem: &str) -> Result<RsaPrivateKey, String> {
    if pem.trim().is_empty() {
        return Err("私钥为空".into());
    }
    let der = decode_pem(pem, "私钥")?;
    if pem.contains("BEGIN RSA PRIVATE KEY") {
        return RsaPrivateKey::from_pkcs1_der(&der)
            .map_err(|_| "私钥格式不正确，应为 PKCS#8 或 PKCS#1 编码的 RSA 私钥".to_string());
    }
    RsaPrivateKey::from_pkcs8_der(&der)
        .or_else(|_| RsaPrivateKey::from_pkcs1_der(&der))
        .map_err(|_| "私钥格式不正确，应为 PKCS#8 或 PKCS#1 编码的 RSA 私钥".to_string())
}

fn modulus_bytes(priv_key: &RsaPrivateKey) -> usize {
    (priv_key.n().bits() + 7) / 8
}

pub fn generate_key_pair(bits: usize) -> Result<KeyPairText, String> {
    let mut rng = OsRng;
    let private = RsaPrivateKey::new(&mut rng, bits).map_err(|e| format!("生成密钥对失败：{}", e))?;
    let public = RsaPublicKey::from(&private);
    let priv_der = private
        .to_pkcs8_der()
        .map_err(|e| format!("编码私钥失败：{}", e))?;
    let pub_der = public
        .to_public_key_der()
        .map_err(|e| format!("编码公钥失败：{}", e))?;
    Ok(KeyPairText {
        private_pem: to_pem("PRIVATE KEY", priv_der.as_bytes()),
        public_pem: to_pem("PUBLIC KEY", pub_der.as_bytes()),
    })
}

/// 用公钥加密，返回 Base64 密文（自动分段）。
pub fn encrypt(plaintext: &str, public_key_pem: &str) -> Result<String, String> {
    if plaintext.is_empty() {
        return Err("待加密内容为空".into());
    }
    let key = parse_public_key(public_key_pem)?;
    let key_bytes = (key.n().bits() + 7) / 8;
    let max_block = key_bytes.saturating_sub(PADDING_OVERHEAD);
    if max_block == 0 {
        return Err("公钥长度不足".into());
    }
    let data = plaintext.as_bytes();
    let mut rng = OsRng;
    let mut out = Vec::new();
    for chunk in data.chunks(max_block) {
        let enc = key
            .encrypt(&mut rng, Pkcs1v15Encrypt, chunk)
            .map_err(|e| format!("加密失败：{}", e))?;
        out.extend_from_slice(&enc);
    }
    Ok(B64.encode(out))
}

/// 用私钥解密 Base64 密文。
pub fn decrypt(cipher_base64: &str, private_key_pem: &str) -> Result<String, String> {
    let cleaned: String = cipher_base64.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() {
        return Err("密文为空".into());
    }
    let encrypted = B64.decode(cleaned.as_bytes()).map_err(|_| "密文不是合法的 Base64 内容".to_string())?;
    let key = parse_private_key(private_key_pem)?;
    let block = modulus_bytes(&key);
    if encrypted.len() % block != 0 || encrypted.is_empty() {
        return Err("解密失败：私钥不匹配或密文已损坏".into());
    }
    let mut out = Vec::new();
    for chunk in encrypted.chunks(block) {
        let dec = key
            .decrypt(Pkcs1v15Encrypt, chunk)
            .map_err(|_| "解密失败：私钥不匹配或密文已损坏".to_string())?;
        out.extend_from_slice(&dec);
    }
    String::from_utf8(out).map_err(|_| "解密结果不是合法的 UTF-8 文本".into())
}

/// SHA256withRSA 签名，返回 Base64。
pub fn sign(text: &str, private_key_pem: &str) -> Result<String, String> {
    if text.is_empty() {
        return Err("待签名内容为空".into());
    }
    let key = parse_private_key(private_key_pem)?;
    let signing_key = rsa::pkcs1v15::SigningKey::<sha2::Sha256>::new(key);
    let sig = signing_key
        .try_sign(text.as_bytes())
        .map_err(|e| format!("签名失败：{}", e))?;
    Ok(B64.encode(sig.to_bytes()))
}

/// 用公钥验签。
pub fn verify(text: &str, signature_base64: &str, public_key_pem: &str) -> Result<bool, String> {
    let cleaned: String = signature_base64.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() {
        return Err("签名值为空".into());
    }
    let sig_bytes = B64.decode(cleaned.as_bytes()).map_err(|_| "签名值不是合法的 Base64 内容".to_string())?;
    let key = parse_public_key(public_key_pem)?;
    let verifying_key = rsa::pkcs1v15::VerifyingKey::<sha2::Sha256>::new(key);
    let sig = rsa::pkcs1v15::Signature::try_from(sig_bytes.as_slice())
        .map_err(|_| "验签失败：公钥不匹配或签名格式不正确".to_string())?;
    Ok(verifying_key.verify(text.as_bytes(), &sig).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rsa_flow() {
        let pair = generate_key_pair(1024).unwrap();
        let c = encrypt("hello 大力丸", &pair.public_pem).unwrap();
        assert_eq!(decrypt(&c, &pair.private_pem).unwrap(), "hello 大力丸");
        let s = sign("message", &pair.private_pem).unwrap();
        assert!(verify("message", &s, &pair.public_pem).unwrap());
        assert!(!verify("message2", &s, &pair.public_pem).unwrap());
    }
}