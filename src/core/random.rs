//! UUID 与随机串生成。

use rand::RngCore;

pub const MAX_COUNT: usize = 1000;
pub const MAX_LENGTH: usize = 4096;

const DIGITS: &str = "0123456789";
const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const SYMBOLS: &str = "!@#$%^&*()-_=+[]{}<>?~";
const CONFUSING: &str = "0Oo1lI|";

#[derive(Clone, Copy)]
pub struct RandomOptions {
    pub length: usize,
    pub digits: bool,
    pub lower: bool,
    pub upper: bool,
    pub symbols: bool,
    pub avoid_confusing: bool,
}

pub fn uuid_v4() -> String {
    let mut b = [0u8; 16];
    rand::rng().fill_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

pub fn uuid(hyphen: bool, upper: bool) -> String {
    let mut t = uuid_v4();
    if !hyphen {
        t = t.replace('-', "");
    }
    if upper { t.to_uppercase() } else { t }
}

pub fn uuids(count: usize, hyphen: bool, upper: bool) -> Vec<String> {
    (0..count).map(|_| uuid(hyphen, upper)).collect()
}

pub fn pool_text(o: &RandomOptions) -> Result<String, String> {
    let mut pool = String::new();
    if o.digits { pool.push_str(DIGITS); }
    if o.lower { pool.push_str(LOWER); }
    if o.upper { pool.push_str(UPPER); }
    if o.symbols { pool.push_str(SYMBOLS); }
    if o.avoid_confusing {
        pool = pool.chars().filter(|c| !CONFUSING.contains(*c)).collect();
    }
    if pool.is_empty() {
        return Err("请至少选择一种字符".into());
    }
    Ok(pool)
}

pub fn random_strings(count: usize, o: &RandomOptions) -> Result<Vec<String>, String> {
    if o.length == 0 || o.length > MAX_LENGTH {
        return Err(format!("长度需在 1 ~ {} 之间", MAX_LENGTH));
    }
    let pool: Vec<char> = pool_text(o)?.chars().collect();
    let mut rng = rand::rng();
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut s = String::with_capacity(o.length);
        for _ in 0..o.length {
            let idx = (rng.next_u32() as usize) % pool.len();
            s.push(pool[idx]);
        }
        out.push(s);
    }
    Ok(out)
}