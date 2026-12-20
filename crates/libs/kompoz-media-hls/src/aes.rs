//! AES-128 in CBC mode with PKCS#7 padding, decryption only: HLS's `METHOD=AES-128` segments (RFC 8216 §5.2), which
//! the web's player decrypts itself (Media Source Extensions take clear media; WebCrypto's `decrypt` is
//! asynchronous and would cost a round trip through the page per segment for what is a few lines here).

/// The S-box and its inverse, made once from GF(2⁸)'s inverses and AES's affine map (FIPS 197 §5.1.1).
const fn tables() -> ([u8; 256], [u8; 256]) {
    let mut sbox = [0u8; 256];
    let mut inv = [0u8; 256];
    let (mut p, mut q) = (1u8, 1u8);
    // p walks the multiplicative group by 3, q by its inverse (3⁻¹): q = p⁻¹ at each step.
    loop {
        p = p ^ (p << 1) ^ if p & 0x80 != 0 { 0x1b } else { 0 };
        q ^= q << 1;
        q ^= q << 2;
        q ^= q << 4;
        if q & 0x80 != 0 {
            q ^= 0x09;
        }
        let x = q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4) ^ 0x63;
        sbox[p as usize] = x;
        inv[x as usize] = p;
        if p == 1 {
            break;
        }
    }
    sbox[0] = 0x63;
    inv[0x63] = 0;
    (sbox, inv)
}

const TABLES: ([u8; 256], [u8; 256]) = tables();
const SBOX: [u8; 256] = TABLES.0;
const INV_SBOX: [u8; 256] = TABLES.1;

fn xtime(b: u8) -> u8 {
    (b << 1) ^ if b & 0x80 != 0 { 0x1b } else { 0 }
}

fn mul(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0;
    while b != 0 {
        if b & 1 != 0 {
            r ^= a;
        }
        a = xtime(a);
        b >>= 1;
    }
    r
}

/// The 11 round keys of `key` (FIPS 197 §5.2).
fn expand(key: &[u8; 16]) -> [[u8; 16]; 11] {
    let mut w = [[0u8; 4]; 44];
    for (i, word) in w.iter_mut().take(4).enumerate() {
        word.copy_from_slice(&key[i * 4..i * 4 + 4]);
    }
    let mut rcon = 1u8;
    for i in 4..44 {
        let mut t = w[i - 1];
        if i % 4 == 0 {
            t = [SBOX[t[1] as usize] ^ rcon, SBOX[t[2] as usize], SBOX[t[3] as usize], SBOX[t[0] as usize]];
            rcon = xtime(rcon);
        }
        for j in 0..4 {
            w[i][j] = w[i - 4][j] ^ t[j];
        }
    }
    let mut keys = [[0u8; 16]; 11];
    for (r, k) in keys.iter_mut().enumerate() {
        for c in 0..4 {
            k[c * 4..c * 4 + 4].copy_from_slice(&w[r * 4 + c]);
        }
    }
    keys
}

/// One block decrypted (the inverse cipher, FIPS 197 §5.3; the state column-major as the bytes come).
fn decrypt_block(keys: &[[u8; 16]; 11], block: &mut [u8; 16]) {
    let add = |s: &mut [u8; 16], k: &[u8; 16]| s.iter_mut().zip(k).for_each(|(a, b)| *a ^= b);
    add(block, &keys[10]);
    for round in (0..10).rev() {
        // InvShiftRows: row r moves right by r.
        let s = *block;
        for c in 0..4 {
            for r in 0..4 {
                block[((c + r) % 4) * 4 + r] = s[c * 4 + r];
            }
        }
        block.iter_mut().for_each(|b| *b = INV_SBOX[*b as usize]);
        add(block, &keys[round]);
        if round > 0 {
            for c in 0..4 {
                let col = [block[c * 4], block[c * 4 + 1], block[c * 4 + 2], block[c * 4 + 3]];
                for r in 0..4 {
                    block[c * 4 + r] = mul(col[r], 14)
                        ^ mul(col[(r + 1) % 4], 11)
                        ^ mul(col[(r + 2) % 4], 13)
                        ^ mul(col[(r + 3) % 4], 9);
                }
            }
        }
    }
}

/// `data` decrypted with AES-128-CBC (`key`, `iv`), its PKCS#7 padding removed; an error when it isn't whole blocks
/// or its padding is wrong (a wrong key).
pub fn decrypt_cbc(key: &[u8; 16], iv: &[u8; 16], data: &[u8]) -> Result<Vec<u8>, String> {
    if data.is_empty() || !data.len().is_multiple_of(16) {
        return Err(format!("AES-128: {} bytes is not whole blocks", data.len()));
    }
    let keys = expand(key);
    let mut out = Vec::with_capacity(data.len());
    let mut previous = *iv;
    for chunk in data.as_chunks::<16>().0 {
        let mut block: [u8; 16] = *chunk;
        let cipher = block;
        decrypt_block(&keys, &mut block);
        block.iter_mut().zip(&previous).for_each(|(a, b)| *a ^= b);
        out.extend_from_slice(&block);
        previous = cipher;
    }
    let pad = *out.last().unwrap_or(&0) as usize;
    if pad == 0 || pad > 16 || out[out.len() - pad..].iter().any(|b| *b as usize != pad) {
        return Err("AES-128: wrong padding (the key doesn't fit)".into());
    }
    out.truncate(out.len() - pad);
    Ok(out)
}

/// The IV of segment `number` when its key names none: the number, big-endian (RFC 8216 §5.2).
pub fn iv_of_number(number: u64) -> [u8; 16] {
    let mut iv = [0u8; 16];
    iv[8..].copy_from_slice(&number.to_be_bytes());
    iv
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn the_s_box_is_aes_own() {
        assert_eq!((SBOX[0], SBOX[1], SBOX[0x53], SBOX[0xff]), (0x63, 0x7c, 0xed, 0x16));
        assert_eq!(INV_SBOX[0xed], 0x53);
    }

    // FIPS 197 appendix C.1 (one block), then NIST SP 800-38A F.2.2 (CBC-AES128.Decrypt) with a padding block.
    #[test]
    fn decrypts_the_standards_vectors() {
        let keys = expand(&hex("000102030405060708090a0b0c0d0e0f").try_into().unwrap());
        let mut block: [u8; 16] = hex("69c4e0d86a7b0430d8cdb78070b4c55a").try_into().unwrap();
        decrypt_block(&keys, &mut block);
        assert_eq!(block.to_vec(), hex("00112233445566778899aabbccddeeff"));

        let key: [u8; 16] = hex("2b7e151628aed2a6abf7158809cf4f3c").try_into().unwrap();
        let iv: [u8; 16] = hex("000102030405060708090a0b0c0d0e0f").try_into().unwrap();
        let cipher = hex("7649abac8119b246cee98e9b12e9197d5086cb9b507219ee95db113a917678b2");
        let keys = expand(&key);
        let mut first: [u8; 16] = cipher[..16].try_into().unwrap();
        decrypt_block(&keys, &mut first);
        first.iter_mut().zip(&iv).for_each(|(a, b)| *a ^= b);
        assert_eq!(first.to_vec(), hex("6bc1bee22e409f96e93d7e117393172a"));
        assert!(decrypt_cbc(&key, &iv, &cipher).is_err(), "its last block isn't padding");
        assert_eq!(iv_of_number(10)[15], 10);
    }
}
