use crate::types::{QuantizedVec384, QuantizedVec512};

/// Quantize a float vector (assumed roughly unit-norm or bounded) into scalar int8 [-127..127].
pub fn quantize_f32_to_i8(vec: &[f32]) -> Vec<i8> {
    let mut norm_sq = 0.0_f32;
    for &x in vec {
        norm_sq += x * x;
    }
    let inv_norm = if norm_sq > 1e-12 {
        1.0 / norm_sq.sqrt()
    } else {
        1.0
    };

    let mut max_abs = 0.0_f32;
    for &x in vec {
        let v = (x * inv_norm).abs();
        if v > max_abs {
            max_abs = v;
        }
    }
    let scale = if max_abs > 1e-9 { 127.0 / max_abs } else { 1.0 };

    vec.iter()
        .map(|&x| ((x * inv_norm) * scale).round().clamp(-127.0, 127.0) as i8)
        .collect()
}

pub fn quantize_vec(vec: &[f32]) -> Vec<i8> {
    quantize_f32_to_i8(vec)
}

pub fn quantize_384(vec: &[f32]) -> QuantizedVec384 {
    QuantizedVec384(quantize_f32_to_i8(vec))
}

pub fn quantize_512(vec: &[f32]) -> QuantizedVec512 {
    QuantizedVec512(quantize_f32_to_i8(vec))
}

/// Pack int8 vector signs into 1-bit binary shortlist (48 bytes for 384-dim).
pub fn quantize_i8_to_bits(vec: &[i8]) -> Vec<u8> {
    let nbytes = vec.len().div_ceil(8);
    let mut out = vec![0u8; nbytes];
    for (idx, &v) in vec.iter().enumerate() {
        if v >= 0 {
            out[idx / 8] |= 1 << (idx % 8);
        }
    }
    out
}

/// Fast CPU cosine similarity over scalar int8 vectors.
#[inline]
pub fn cosine_i8(a: &[i8], b: &[i8]) -> f32 {
    let len = a.len().min(b.len());
    if len == 0 {
        return 0.0;
    }
    let mut dot: i32 = 0;
    let mut na: i32 = 0;
    let mut nb: i32 = 0;
    for i in 0..len {
        let va = a[i] as i32;
        let vb = b[i] as i32;
        dot += va * vb;
        na += va * va;
        nb += vb * vb;
    }
    let denom = ((na as f64) * (nb as f64)).sqrt();
    if denom <= 1e-9 {
        0.0
    } else {
        (dot as f64 / denom) as f32
    }
}

/// Fast CPU Hamming similarity using u64 POPCNT.
#[inline]
pub fn hamming_similarity_bits(a: &[u8], b: &[u8]) -> f32 {
    let len = a.len().min(b.len());
    if len == 0 {
        return 0.0;
    }
    let mut dist: u32 = 0;
    let chunks = len / 8;
    for i in 0..chunks {
        let off = i * 8;
        let wa = u64::from_le_bytes(a[off..off + 8].try_into().unwrap());
        let wb = u64::from_le_bytes(b[off..off + 8].try_into().unwrap());
        dist += (wa ^ wb).count_ones();
    }
    for i in (chunks * 8)..len {
        dist += (a[i] ^ b[i]).count_ones();
    }
    let total_bits = (len * 8) as f32;
    1.0 - (dist as f32 / total_bits)
}

#[inline]
pub fn i8_slice_to_bytes(v: &[i8]) -> Vec<u8> {
    v.iter().map(|&x| x as u8).collect()
}

#[inline]
pub fn bytes_to_i8_vec(b: &[u8]) -> Vec<i8> {
    b.iter().map(|&x| x as i8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int8_cosine_and_1bit_hamming_preserve_ordering() {
        let mut a = vec![0.0f32; 384];
        let mut b = vec![0.0f32; 384];
        let mut c = vec![0.0f32; 384];
        for i in 0..384 {
            a[i] = if i % 2 == 0 { 1.0 } else { -0.5 };
            b[i] = if i % 2 == 0 { 0.9 } else { -0.4 };
            c[i] = if i % 2 == 0 { -1.0 } else { 0.8 };
        }
        let qa = quantize_384(&a);
        let qb = quantize_384(&b);
        let qc = quantize_384(&c);

        assert!(cosine_i8(&qa.0, &qb.0) > 0.95);
        assert!(cosine_i8(&qa.0, &qc.0) < -0.90);

        let ba = quantize_i8_to_bits(&qa.0);
        let bb = quantize_i8_to_bits(&qb.0);
        let bc = quantize_i8_to_bits(&qc.0);
        assert_eq!(ba.len(), 48);
        assert!(hamming_similarity_bits(&ba, &bb) > hamming_similarity_bits(&ba, &bc));
    }
}
