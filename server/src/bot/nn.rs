//! Pure-Rust, zero-dependency Residual MLP value network (`COCVN` v1 binary format).
//!
//! Architecture:
//! `in_dim (192) -> Linear(H) -> SiLU -> N x ResBlock(H, SiLU) -> Linear(M) -> SiLU -> Linear(3)`
//! Outputs: `[win_logit, vp_margin_norm, own_vp_norm]`.
//!
//! Binary layout (`COCVN` v1, little-endian IEEE-754):
//! - Magic: `b"COCVN"` (5 bytes)
//! - Header: 5 x `u32` (`version = 1`, `in_dim`, `hidden`, `mid`, `res_blocks`)
//! - Normalization: `mean[in_dim]` (`f32`), `inv_std[in_dim]` (`f32`)
//! - Layers in fixed order (`weight[out * in]` row-major `f32`, then `bias[out]` `f32`):
//!   `fc_in`, `res_blocks[0..N].{a, b}`, `fc_mid`, `head`.

use crate::bot::features::{FEATURE_DIM, extract_features};
use crate::game::Game;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

const MAGIC: &[u8; 5] = b"COCVN";
const VERSION: u32 = 1;

#[derive(Clone, Debug)]
struct Linear {
    in_dim: usize,
    out_dim: usize,
    weight: Vec<f32>,
    bias: Vec<f32>,
}

impl Linear {
    fn forward(&self, x: &[f32], out: &mut [f32]) {
        debug_assert_eq!(x.len(), self.in_dim);
        debug_assert_eq!(out.len(), self.out_dim);
        for (o, dst) in out.iter_mut().enumerate() {
            let row = &self.weight[o * self.in_dim..(o + 1) * self.in_dim];
            let mut acc = self.bias[o];
            for (&w, &v) in row.iter().zip(x.iter()) {
                acc += w * v;
            }
            *dst = acc;
        }
    }
}

#[derive(Clone, Debug)]
struct ResBlock {
    a: Linear,
    b: Linear,
}

#[derive(Clone, Debug)]
pub struct ClashValueNet {
    pub in_dim: usize,
    pub hidden: usize,
    pub mid: usize,
    pub res_blocks_count: usize,
    mean: Vec<f32>,
    inv_std: Vec<f32>,
    fc_in: Linear,
    res_blocks: Vec<ResBlock>,
    fc_mid: Linear,
    head: Linear,
}

#[inline]
fn silu(x: f32) -> f32 {
    x / (1.0 + (-x).exp())
}

#[inline]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.pos + n > self.buf.len() {
            return Err(format!(
                "COCVN truncated at byte {} (need {n}, len {})",
                self.pos,
                self.buf.len()
            ));
        }
        let slice = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    fn read_u32(&mut self) -> Result<u32, String> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f32_vec(&mut self, n: usize) -> Result<Vec<f32>, String> {
        let b = self.read_bytes(n * 4)?;
        let mut out = Vec::with_capacity(n);
        for chunk in b.chunks_exact(4) {
            out.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }
        Ok(out)
    }

    fn read_linear(&mut self, in_dim: usize, out_dim: usize) -> Result<Linear, String> {
        let weight = self.read_f32_vec(out_dim * in_dim)?;
        let bias = self.read_f32_vec(out_dim)?;
        Ok(Linear {
            in_dim,
            out_dim,
            weight,
            bias,
        })
    }
}

impl ClashValueNet {
    /// Load a `COCVN` v1 binary model from raw bytes (works in native Rust and `wasm32`).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let mut r = Reader::new(bytes);
        if r.read_bytes(MAGIC.len())? != MAGIC {
            return Err("Invalid COCVN magic header".into());
        }
        let version = r.read_u32()?;
        if version != VERSION {
            return Err(format!(
                "Unsupported COCVN version {version} (expected {VERSION})"
            ));
        }
        let in_dim = r.read_u32()? as usize;
        let hidden = r.read_u32()? as usize;
        let mid = r.read_u32()? as usize;
        let res_blocks_count = r.read_u32()? as usize;
        if in_dim == 0 || in_dim > FEATURE_DIM {
            return Err(format!(
                "COCVN in_dim mismatch: file has {in_dim}, engine FEATURE_DIM is {FEATURE_DIM}"
            ));
        }

        let mean = r.read_f32_vec(in_dim)?;
        let inv_std = r.read_f32_vec(in_dim)?;
        let fc_in = r.read_linear(in_dim, hidden)?;
        let mut res_blocks = Vec::with_capacity(res_blocks_count);
        for _ in 0..res_blocks_count {
            let a = r.read_linear(hidden, hidden)?;
            let b = r.read_linear(hidden, hidden)?;
            res_blocks.push(ResBlock { a, b });
        }
        let fc_mid = r.read_linear(hidden, mid)?;
        let head = r.read_linear(mid, 3)?;
        if r.pos != bytes.len() {
            return Err(format!(
                "COCVN trailing bytes: consumed {}, total {}",
                r.pos,
                bytes.len()
            ));
        }

        Ok(Self {
            in_dim,
            hidden,
            mid,
            res_blocks_count,
            mean,
            inv_std,
            fc_in,
            res_blocks,
            fc_mid,
            head,
        })
    }

    /// Load a `COCVN` v1 binary model from disk.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_file(path: &Path) -> Result<Self, String> {
        let bytes =
            std::fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Self::from_bytes(&bytes)
    }

    /// Forward pass returning raw `[win_logit, vp_margin_norm, own_vp_norm]`.
    /// Supports both full `FEATURE_DIM` models and earlier append-only prefix models (`in_dim <= FEATURE_DIM`).
    #[must_use]
    pub fn predict(&self, x: &[f32; FEATURE_DIM]) -> [f32; 3] {
        let d = self.in_dim;
        let mut norm = [0.0_f32; FEATURE_DIM];
        for i in 0..d {
            norm[i] = ((x[i] - self.mean[i]) * self.inv_std[i]).clamp(-10.0, 10.0);
        }

        let mut h = vec![0.0_f32; self.hidden];
        self.fc_in.forward(&norm[..d], &mut h);
        for v in &mut h {
            *v = silu(*v);
        }

        let mut tmp_a = vec![0.0_f32; self.hidden];
        let mut tmp_b = vec![0.0_f32; self.hidden];
        for rb in &self.res_blocks {
            rb.a.forward(&h, &mut tmp_a);
            for v in &mut tmp_a {
                *v = silu(*v);
            }
            rb.b.forward(&tmp_a, &mut tmp_b);
            for (dst, &r) in h.iter_mut().zip(tmp_b.iter()) {
                *dst = silu(*dst + r);
            }
        }

        let mut m = vec![0.0_f32; self.mid];
        self.fc_mid.forward(&h, &mut m);
        for v in &mut m {
            *v = silu(*v);
        }

        let mut out = [0.0_f32; 3];
        self.head.forward(&m, &mut out);
        out
    }

    /// Scalar state value in heuristic-comparable units (win probability + VP margin + own VP).
    #[must_use]
    pub fn score_state(&self, game: &Game, seat: usize) -> f64 {
        let feats = extract_features(game, seat);
        let [win_logit, vp_margin_norm, own_vp_norm] = self.predict(&feats);
        let win_prob = f64::from(sigmoid(win_logit));
        let vp_margin = f64::from(vp_margin_norm) * 30.0;
        let own_vp = f64::from(own_vp_norm) * 50.0;
        win_prob * 120.0 + vp_margin * 2.5 + own_vp * 0.6
    }
}

/// Embedded production neural value network (`--features bot-nn`, Node engine builds only).
///
/// Weights live in `boardgamers/clash-ai-v1` on Hugging Face and are fetched at engine build
/// time via `server/build.rs` — never committed to Git and never bundled into the browser viewer.
#[must_use]
pub fn default_value_net() -> Option<&'static ClashValueNet> {
    #[cfg(feature = "bot-nn")]
    {
        static NET: std::sync::OnceLock<ClashValueNet> = std::sync::OnceLock::new();
        const BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/cocvn_default.cocvn"));
        Some(NET.get_or_init(|| {
            ClashValueNet::from_bytes(BYTES).expect("embedded COCVN weights must be valid")
        }))
    }
    #[cfg(not(feature = "bot-nn"))]
    {
        None
    }
}
