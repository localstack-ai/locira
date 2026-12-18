use anyhow::Result;
use rusqlite::Connection;
use std::collections::HashMap;

/// Packed contiguous in-memory vector slab for lock-free / allocation-free recall scoring.
#[derive(Debug, Clone)]
pub struct VectorSlab {
    pub dims: usize,
    pub words_per_vec: usize,
    pub model_id: String,
    pub data_version: i64,
    pub item_ids: Vec<i64>,
    pub is_private: Vec<bool>,
    pub bits: Vec<u64>,
    pub i8_matrix: Vec<i8>,
    pub i8_norms: Vec<f32>,
    pub id_to_slot: HashMap<i64, usize>,
}

impl VectorSlab {
    pub fn empty(dims: usize, model_id: impl Into<String>, data_version: i64) -> Self {
        let dims = dims.max(1);
        let words_per_vec = dims.div_ceil(64);
        Self {
            dims,
            words_per_vec,
            model_id: model_id.into(),
            data_version,
            item_ids: Vec::new(),
            is_private: Vec::new(),
            bits: Vec::new(),
            i8_matrix: Vec::new(),
            i8_norms: Vec::new(),
            id_to_slot: HashMap::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.item_ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.item_ids.is_empty()
    }

    pub fn hydrate(
        conn: &Connection,
        table: &str,
        model_id_filter: Option<&str>,
    ) -> Result<Self> {
        let data_version: i64 = conn
            .query_row("PRAGMA data_version", [], |r| r.get(0))
            .unwrap_or(0);

        let has_model_col = table_has_column(conn, table, "model_id");
        let sql = if has_model_col {
            if model_id_filter.is_some() {
                format!(
                    "SELECT v.item_id, v.embedding, i.sensitivity, v.model_id
                     FROM {table} v
                     JOIN items i ON i.id = v.item_id
                     WHERE i.deleted_at IS NULL AND i.quarantined = 0 AND v.model_id = ?1"
                )
            } else {
                format!(
                    "SELECT v.item_id, v.embedding, i.sensitivity, v.model_id
                     FROM {table} v
                     JOIN items i ON i.id = v.item_id
                     WHERE i.deleted_at IS NULL AND i.quarantined = 0"
                )
            }
        } else {
            format!(
                "SELECT v.item_id, v.embedding, i.sensitivity, ''
                 FROM {table} v
                 JOIN items i ON i.id = v.item_id
                 WHERE i.deleted_at IS NULL AND i.quarantined = 0"
            )
        };

        let mut stmt = conn.prepare(&sql)?;
        let mut rows = if has_model_col && model_id_filter.is_some() {
            stmt.query(rusqlite::params![model_id_filter.unwrap()])?
        } else {
            stmt.query([])?
        };

        let mut slab: Option<VectorSlab> = None;
        while let Some(row) = rows.next()? {
            let item_id: i64 = row.get(0)?;
            let blob: Vec<u8> = row.get(1)?;
            let sens: String = row.get(2)?;
            let mid: String = row.get(3)?;
            if blob.is_empty() {
                continue;
            }
            let vec_i8: Vec<i8> = blob.into_iter().map(|b| b as i8).collect();
            let s = slab.get_or_insert_with(|| {
                VectorSlab::empty(
                    vec_i8.len(),
                    model_id_filter.unwrap_or(&mid),
                    data_version,
                )
            });
            if vec_i8.len() == s.dims {
                s.upsert(item_id, &vec_i8, sens != "normal");
            }
        }

        Ok(slab.unwrap_or_else(|| {
            VectorSlab::empty(384, model_id_filter.unwrap_or(""), data_version)
        }))
    }

    pub fn upsert(&mut self, item_id: i64, vec_i8: &[i8], is_private: bool) {
        if vec_i8.len() != self.dims {
            return;
        }
        let norm_sq: i64 = vec_i8.iter().map(|&v| (v as i64) * (v as i64)).sum();
        let norm = (norm_sq as f64).sqrt() as f32;
        let words = pack_bits_words(vec_i8, self.words_per_vec);

        if let Some(&slot) = self.id_to_slot.get(&item_id) {
            self.is_private[slot] = is_private;
            self.i8_norms[slot] = norm;
            let mat_off = slot * self.dims;
            self.i8_matrix[mat_off..mat_off + self.dims].copy_from_slice(vec_i8);
            let bit_off = slot * self.words_per_vec;
            self.bits[bit_off..bit_off + self.words_per_vec].copy_from_slice(&words);
        } else {
            let slot = self.item_ids.len();
            self.id_to_slot.insert(item_id, slot);
            self.item_ids.push(item_id);
            self.is_private.push(is_private);
            self.i8_norms.push(norm);
            self.i8_matrix.extend_from_slice(vec_i8);
            self.bits.extend_from_slice(&words);
        }
    }

    pub fn remove(&mut self, item_id: i64) -> bool {
        let Some(slot) = self.id_to_slot.remove(&item_id) else {
            return false;
        };
        let last = self.item_ids.len() - 1;
        if slot != last {
            let moved_id = self.item_ids[last];
            self.item_ids[slot] = moved_id;
            self.is_private[slot] = self.is_private[last];
            self.i8_norms[slot] = self.i8_norms[last];

            let dst_m = slot * self.dims;
            let src_m = last * self.dims;
            self.i8_matrix.copy_within(src_m..src_m + self.dims, dst_m);

            let dst_b = slot * self.words_per_vec;
            let src_b = last * self.words_per_vec;
            self.bits
                .copy_within(src_b..src_b + self.words_per_vec, dst_b);

            self.id_to_slot.insert(moved_id, slot);
        }
        self.item_ids.pop();
        self.is_private.pop();
        self.i8_norms.pop();
        self.i8_matrix.truncate(self.item_ids.len() * self.dims);
        self.bits.truncate(self.item_ids.len() * self.words_per_vec);
        true
    }

    pub fn search(
        &self,
        query_i8: &[i8],
        limit: usize,
        include_private: bool,
        min_score: f32,
    ) -> Vec<(i64, f32)> {
        if self.item_ids.is_empty() || query_i8.len() != self.dims || limit == 0 {
            return Vec::new();
        }
        let q_norm_sq: i64 = query_i8.iter().map(|&v| (v as i64) * (v as i64)).sum();
        if q_norm_sq == 0 {
            return Vec::new();
        }
        let q_norm = (q_norm_sq as f64).sqrt() as f32;
        let n = self.item_ids.len();

        let mut hits: Vec<(i64, f32)> = if n > 2048 {
            let q_words = pack_bits_words(query_i8, self.words_per_vec);
            let shortlist_k = (limit.saturating_mul(8)).max(256).min(n);
            let mut hamming: Vec<(usize, u32)> = Vec::with_capacity(n);
            for slot in 0..n {
                if !include_private && self.is_private[slot] {
                    continue;
                }
                let off = slot * self.words_per_vec;
                let mut dist: u32 = 0;
                for w in 0..self.words_per_vec {
                    dist += (q_words[w] ^ self.bits[off + w]).count_ones();
                }
                hamming.push((slot, dist));
            }
            if hamming.len() > shortlist_k {
                hamming.select_nth_unstable_by_key(shortlist_k, |x| x.1);
                hamming.truncate(shortlist_k);
            }
            let mut out = Vec::with_capacity(hamming.len());
            for (slot, _) in hamming {
                let sim = self.score_slot(slot, query_i8, q_norm);
                if sim > min_score {
                    out.push((self.item_ids[slot], sim));
                }
            }
            out
        } else {
            let mut out = Vec::with_capacity(n.min(limit * 4));
            for slot in 0..n {
                if !include_private && self.is_private[slot] {
                    continue;
                }
                let sim = self.score_slot(slot, query_i8, q_norm);
                if sim > min_score {
                    out.push((self.item_ids[slot], sim));
                }
            }
            out
        };

        hits.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        hits.truncate(limit);
        hits
    }

    #[inline]
    fn score_slot(&self, slot: usize, query_i8: &[i8], q_norm: f32) -> f32 {
        let denom = q_norm * self.i8_norms[slot];
        if denom <= 1e-9 {
            return 0.0;
        }
        let off = slot * self.dims;
        let row = &self.i8_matrix[off..off + self.dims];
        let mut dot: i32 = 0;
        for i in 0..self.dims {
            dot += (query_i8[i] as i32) * (row[i] as i32);
        }
        dot as f32 / denom
    }
}

fn pack_bits_words(vec_i8: &[i8], words_per_vec: usize) -> Vec<u64> {
    let mut words = vec![0u64; words_per_vec];
    for (idx, &v) in vec_i8.iter().enumerate() {
        if v >= 0 {
            words[idx / 64] |= 1u64 << (idx % 64);
        }
    }
    words
}

fn table_has_column(conn: &Connection, table: &str, col: &str) -> bool {
    let sql = format!("PRAGMA table_info({table})");
    let Ok(mut stmt) = conn.prepare(&sql) else {
        return false;
    };
    let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1)) else {
        return false;
    };
    rows.flatten().any(|name| name == col)
}

#[cfg(test)]
mod tests {
    use super::*;
    use locira_core::vector::cosine_i8;
    use std::time::Instant;

    #[test]
    fn slab_matches_cosine_respects_privacy_and_is_fast_at_10k() {
        let dims = 768usize;
        let mut slab = VectorSlab::empty(dims, "test-768", 1);

        let mut query = vec![0i8; dims];
        for i in 0..dims {
            query[i] = if i % 3 == 0 { 90 } else { -35 };
        }

        for id in 1..=10_000i64 {
            let mut v = vec![0i8; dims];
            for j in 0..dims {
                let raw = (((id as usize * 131 + j * 17) % 200) as i32) - 100;
                v[j] = raw as i8;
            }
            if id == 4242 {
                // Strongest match, private
                v = query.clone();
                v[0] = 88;
                slab.upsert(id, &v, true);
            } else if id == 7777 {
                // Strongest public match
                v = query.clone();
                v[1] = -30;
                slab.upsert(id, &v, false);
            } else {
                slab.upsert(id, &v, false);
            }
        }

        // Remove an arbitrary item and verify slot integrity
        assert!(slab.remove(5000));
        assert!(!slab.remove(5000));
        assert_eq!(slab.len(), 9999);

        let t0 = Instant::now();
        let pub_hits = slab.search(&query, 10, false, 0.05);
        let elapsed = t0.elapsed();
        assert_eq!(pub_hits[0].0, 7777);
        assert!(!pub_hits.iter().any(|h| h.0 == 4242));

        let priv_hits = slab.search(&query, 10, true, 0.05);
        assert_eq!(priv_hits[0].0, 4242);
        assert_eq!(priv_hits[1].0, 7777);

        let expected_sim = cosine_i8(&query, &slab.i8_matrix[slab.id_to_slot[&7777] * dims..(slab.id_to_slot[&7777] + 1) * dims]);
        assert!((priv_hits[1].1 - expected_sim).abs() < 1e-4);

        // Even unoptimized debug test should complete well under 50ms for 10k items
        assert!(
            elapsed.as_millis() < 200,
            "10k slab search unexpectedly slow: {:?}",
            elapsed
        );
    }
}
