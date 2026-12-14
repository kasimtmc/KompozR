//! GF(256) of QR codes (the polynomial x⁸ + x⁴ + x³ + x² + 1, 0x11D, generator 2) and Reed–Solomon over it: the
//! error correction codewords a block is given, and a block's errors corrected (the syndromes, Berlekamp–Massey's
//! error locator, Chien's search for its roots and Forney's values).

/// The field's tables: `EXP[i]` is 2ⁱ (twice over, so that a product's logarithms need no reduction), `LOG[x]` its
/// inverse (`LOG[0]` unused).
struct Tables {
    exp: [u8; 512],
    log: [u8; 256],
}

const fn tables() -> Tables {
    let mut exp = [0u8; 512];
    let mut log = [0u8; 256];
    let mut x: u16 = 1;
    let mut i = 0;
    while i < 255 {
        exp[i] = x as u8;
        log[x as usize] = i as u8;
        x <<= 1;
        if x & 0x100 != 0 {
            x ^= 0x11D;
        }
        i += 1;
    }
    while i < 512 {
        exp[i] = exp[i - 255];
        i += 1;
    }
    Tables { exp, log }
}

static T: Tables = tables();

/// a · b.
pub(crate) fn mul(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 { 0 } else { T.exp[T.log[a as usize] as usize + T.log[b as usize] as usize] }
}

/// a / b (b not 0).
fn div(a: u8, b: u8) -> u8 {
    debug_assert!(b != 0);
    if a == 0 { 0 } else { T.exp[T.log[a as usize] as usize + 255 - T.log[b as usize] as usize] }
}

/// 2ⁿ.
fn exp(n: usize) -> u8 {
    T.exp[n % 255]
}

/// The generator polynomial of `degree` error correction codewords, (x − 2⁰)(x − 2¹)…, its coefficients from the
/// highest power down, the leading 1 left out.
fn generator(degree: usize) -> Vec<u8> {
    let mut g = vec![0u8; degree];
    g[degree - 1] = 1; // (the polynomial 1, its constant last)
    let mut root = 1u8;
    for _ in 0..degree {
        // g · (x − root): shifted one power up, root times g added.
        for j in 0..degree {
            g[j] = mul(g[j], root);
            if j + 1 < degree {
                g[j] ^= g[j + 1];
            }
        }
        root = mul(root, 2);
    }
    g
}

/// The `degree` error correction codewords of `data` (the remainder of data · x^degree by the generator).
pub(crate) fn ecc(data: &[u8], degree: usize) -> Vec<u8> {
    let g = generator(degree);
    let mut rem = vec![0u8; degree];
    for &b in data {
        let factor = b ^ rem[0];
        rem.rotate_left(1);
        rem[degree - 1] = 0;
        for (r, &c) in rem.iter_mut().zip(&g) {
            *r ^= mul(c, factor);
        }
    }
    rem
}

/// A polynomial's value at x, its coefficients from the lowest power up.
fn eval_low_first(p: &[u8], x: u8) -> u8 {
    p.iter().rev().fold(0u8, |acc, &c| mul(acc, x) ^ c)
}

/// Corrects `block` (its data and `ecc_len` error correction codewords, the first codeword the highest power) in
/// place: how many codewords were wrong, or none where there are more errors than it can correct.
pub(crate) fn correct(block: &mut [u8], ecc_len: usize) -> Option<usize> {
    let n = block.len();
    // The syndromes S_i = r(2^i), i = 0 … ecc_len − 1.
    let syndromes: Vec<u8> = (0..ecc_len)
        .map(|i| {
            let x = exp(i);
            block.iter().fold(0u8, |acc, &c| mul(acc, x) ^ c)
        })
        .collect();
    if syndromes.iter().all(|&s| s == 0) {
        return Some(0);
    }
    // Berlekamp–Massey: the error locator Λ (lowest power first).
    let mut lambda = vec![1u8];
    let mut prev = vec![1u8];
    let mut l = 0usize;
    let mut m = 1usize;
    let mut b = 1u8;
    for k in 0..ecc_len {
        let mut d = syndromes[k];
        for i in 1..=l.min(lambda.len() - 1) {
            d ^= mul(lambda[i], syndromes[k - i]);
        }
        if d == 0 {
            m += 1;
            continue;
        }
        let coef = div(d, b);
        let mut next = lambda.clone();
        if next.len() < prev.len() + m {
            next.resize(prev.len() + m, 0);
        }
        for (i, &p) in prev.iter().enumerate() {
            next[i + m] ^= mul(coef, p);
        }
        if 2 * l <= k {
            prev = lambda;
            l = k + 1 - l;
            b = d;
            m = 1;
        } else {
            m += 1;
        }
        lambda = next;
    }
    while lambda.len() > 1 && *lambda.last().unwrap() == 0 {
        lambda.pop();
    }
    let errors = lambda.len() - 1;
    if errors == 0 || errors != l || 2 * errors > ecc_len {
        return None;
    }
    // Chien's search: the positions whose inverse locator is a root. The codeword at index j (from the start) is the
    // coefficient of x^(n−1−j); its locator X = 2^(n−1−j).
    let mut positions = Vec::with_capacity(errors);
    for j in 0..n {
        let power = n - 1 - j;
        let x_inv = exp(255 - power % 255);
        if eval_low_first(&lambda, x_inv) == 0 {
            positions.push(j);
        }
    }
    if positions.len() != errors {
        return None;
    }
    // Forney: Ω = S·Λ mod x^ecc_len; e = X · Ω(X⁻¹) / Λ'(X⁻¹) (first consecutive root 2⁰).
    let mut omega = vec![0u8; ecc_len];
    for (i, &s) in syndromes.iter().enumerate() {
        for (j, &c) in lambda.iter().enumerate() {
            if i + j < ecc_len {
                omega[i + j] ^= mul(s, c);
            }
        }
    }
    // Λ' (formal derivative: the odd powers' coefficients, one power down).
    let derivative: Vec<u8> = (1..lambda.len()).map(|i| if i % 2 == 1 { lambda[i] } else { 0 }).collect();
    for &j in &positions {
        let power = n - 1 - j;
        let x = exp(power);
        let x_inv = exp(255 - power % 255);
        let denom = eval_low_first(&derivative, x_inv);
        if denom == 0 {
            return None;
        }
        let magnitude = mul(x, div(eval_low_first(&omega, x_inv), denom));
        block[j] ^= magnitude;
    }
    // (what is left must be a codeword)
    let clean = (0..ecc_len).all(|i| {
        let x = exp(i);
        block.iter().fold(0u8, |acc, &c| mul(acc, x) ^ c) == 0
    });
    clean.then_some(errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_field_and_its_inverse() {
        for a in 1..=255u8 {
            assert_eq!(mul(a, div(1, a)), 1);
        }
        assert_eq!(mul(0x80, 2), 0x1D);
    }

    #[test]
    fn errors_up_to_half_the_ecc_are_corrected() {
        let data: Vec<u8> = (0..20).map(|i| (i * 37 + 11) as u8).collect();
        let e = ecc(&data, 10);
        let block: Vec<u8> = data.iter().chain(&e).copied().collect();
        for wrong in 0..=5 {
            let mut b = block.clone();
            for k in 0..wrong {
                b[k * 5 + 1] ^= 0x5A + k as u8;
            }
            assert_eq!(correct(&mut b, 10), Some(wrong));
            assert_eq!(b, block);
        }
        let mut b = block.clone();
        for k in 0..7 {
            b[k * 3] ^= 0xFF;
        }
        assert_ne!(correct(&mut b, 10).map(|_| b.clone()), Some(block));
    }
}
