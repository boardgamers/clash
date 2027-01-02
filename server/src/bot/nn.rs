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

use crate::bot::features::{
    FEATURE_DIM, HexMapFeatures, MAX_MAP_TILES, TILE_DIM, extract_features, extract_hex_map,
};
use crate::game::Game;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

const MAGIC: &[u8; 5] = b"COCVN";
const VERSION_V1: u32 = 1;
const VERSION_V2: u32 = 2;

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

/// Spatial Hex-Graph Neural Network encoder (`COCVN v2`), giving the value net true map vision
/// over terrain (including exhausted tiles), Forest/Mountain barriers, puddles vs map-edge oceans
/// (with a global `Navigation` sea-edge super-node), cities, Fortresses, Ports, armies, and ships.
#[derive(Clone, Debug)]
struct HexGnn {
    tile_dim: usize,
    gnn_dim: usize,
    tile_mean: Vec<f32>,
    tile_inv_std: Vec<f32>,
    tile_proj: Linear,
    layers: Vec<Linear>,
}

impl HexGnn {
    fn encode(&self, map: &HexMapFeatures) -> Vec<f32> {
        let g = self.gnn_dim;
        let n = map.n_tiles.min(MAX_MAP_TILES);
        if n == 0 {
            return vec![0.0_f32; g * 2];
        }
        let d = self.tile_dim;
        let mut h = vec![0.0_f32; n * g];
        let mut t_norm = [0.0_f32; TILE_DIM];
        for i in 0..n {
            for k in 0..d {
                t_norm[k] = ((map.tiles[i][k] - self.tile_mean[k]) * self.tile_inv_std[k])
                    .clamp(-10.0, 10.0);
            }
            let dst = &mut h[i * g..(i + 1) * g];
            self.tile_proj.forward(&t_norm[..d], dst);
            for v in dst.iter_mut() {
                *v = silu(*v);
            }
        }

        let mut h_next = vec![0.0_f32; n * g];
        let mut msg_in = vec![0.0_f32; g * 4];
        let mut nav_pool = vec![0.0_f32; g];
        let mut delta = vec![0.0_f32; g];

        for layer in &self.layers {
            // Virtual Navigation super-node: mean embedding across all map-edge Water tiles!
            nav_pool.fill(0.0);
            let mut nav_count = 0usize;
            for i in 0..n {
                if map.edge_water_mask[i] != 0 {
                    nav_count += 1;
                    let src = &h[i * g..(i + 1) * g];
                    for k in 0..g {
                        nav_pool[k] += src[k];
                    }
                }
            }
            if nav_count > 0 {
                let inv = 1.0 / (nav_count as f32);
                for v in &mut nav_pool {
                    *v *= inv;
                }
            }

            for i in 0..n {
                let self_h = &h[i * g..(i + 1) * g];
                // [0..g]: self_h
                msg_in[0..g].copy_from_slice(self_h);
                // [g..2g]: neighbor mean, [2g..3g]: neighbor max
                msg_in[g..2 * g].fill(0.0);
                msg_in[2 * g..3 * g].fill(f32::NEG_INFINITY);
                let mut deg = 0usize;
                for &nb in &map.adj[i] {
                    if nb != 255 && usize::from(nb) < n {
                        deg += 1;
                        let nh = &h[usize::from(nb) * g..(usize::from(nb) + 1) * g];
                        for k in 0..g {
                            msg_in[g + k] += nh[k];
                            if nh[k] > msg_in[2 * g + k] {
                                msg_in[2 * g + k] = nh[k];
                            }
                        }
                    }
                }
                if deg > 0 {
                    let inv = 1.0 / (deg as f32);
                    for k in 0..g {
                        msg_in[g + k] *= inv;
                    }
                } else {
                    msg_in[2 * g..3 * g].fill(0.0);
                }
                // [3g..4g]: global map-edge sea Navigation context (only on map-edge Water tiles!)
                if map.edge_water_mask[i] != 0 {
                    msg_in[3 * g..4 * g].copy_from_slice(&nav_pool);
                } else {
                    msg_in[3 * g..4 * g].fill(0.0);
                }

                layer.forward(&msg_in, &mut delta);
                let dst = &mut h_next[i * g..(i + 1) * g];
                for k in 0..g {
                    dst[k] = silu(self_h[k] + delta[k]);
                }
            }
            std::mem::swap(&mut h, &mut h_next);
        }

        // Spatial readout: [own_city_mean_pool (g), global_map_max_pool (g)] = 2*g floats.
        let mut pooled = vec![0.0_f32; g * 2];
        let mut own_cities = 0usize;
        pooled[g..2 * g].fill(f32::NEG_INFINITY);
        for i in 0..n {
            let hi = &h[i * g..(i + 1) * g];
            if map.own_city_mask[i] != 0 {
                own_cities += 1;
                for k in 0..g {
                    pooled[k] += hi[k];
                }
            }
            for k in 0..g {
                if hi[k] > pooled[g + k] {
                    pooled[g + k] = hi[k];
                }
            }
        }
        if own_cities > 0 {
            let inv = 1.0 / (own_cities as f32);
            for k in 0..g {
                pooled[k] *= inv;
            }
        }
        pooled
    }
}

#[derive(Clone, Debug)]
pub struct ClashValueNet {
    pub in_dim: usize,
    pub hidden: usize,
    pub mid: usize,
    pub res_blocks_count: usize,
    mean: Vec<f32>,
    inv_std: Vec<f32>,
    gnn: Option<HexGnn>,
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
        if version != VERSION_V1 && version != VERSION_V2 {
            return Err(format!(
                "Unsupported COCVN version {version} (expected {VERSION_V1} or {VERSION_V2})"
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

        let (gnn, fc_in_dim) = if version == VERSION_V2 {
            let tile_dim = r.read_u32()? as usize;
            let gnn_dim = r.read_u32()? as usize;
            let gnn_layers_count = r.read_u32()? as usize;
            let _reserved = r.read_u32()?;
            if tile_dim == 0 || tile_dim > TILE_DIM {
                return Err(format!(
                    "COCVN v2 tile_dim mismatch: file has {tile_dim}, engine TILE_DIM is {TILE_DIM}"
                ));
            }
            let mean = r.read_f32_vec(in_dim)?;
            let inv_std = r.read_f32_vec(in_dim)?;
            let tile_mean = r.read_f32_vec(tile_dim)?;
            let tile_inv_std = r.read_f32_vec(tile_dim)?;
            let tile_proj = r.read_linear(tile_dim, gnn_dim)?;
            let mut layers = Vec::with_capacity(gnn_layers_count);
            for _ in 0..gnn_layers_count {
                layers.push(r.read_linear(gnn_dim * 4, gnn_dim)?);
            }
            let fc_in_dim = in_dim + gnn_dim * 2;
            let fc_in = r.read_linear(fc_in_dim, hidden)?;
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
                    "COCVN v2 trailing bytes: consumed {}, total {}",
                    r.pos,
                    bytes.len()
                ));
            }
            return Ok(Self {
                in_dim,
                hidden,
                mid,
                res_blocks_count,
                mean,
                inv_std,
                gnn: Some(HexGnn {
                    tile_dim,
                    gnn_dim,
                    tile_mean,
                    tile_inv_std,
                    tile_proj,
                    layers,
                }),
                fc_in,
                res_blocks,
                fc_mid,
                head,
            });
        } else {
            (None, in_dim)
        };

        let mean = r.read_f32_vec(in_dim)?;
        let inv_std = r.read_f32_vec(in_dim)?;
        let fc_in = r.read_linear(fc_in_dim, hidden)?;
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
            gnn,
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

    #[must_use]
    pub fn has_hex_gnn(&self) -> bool {
        self.gnn.is_some()
    }

    fn forward_mlp(&self, combined_in: &[f32]) -> [f32; 3] {
        let mut h = vec![0.0_f32; self.hidden];
        self.fc_in.forward(combined_in, &mut h);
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

    /// Forward pass returning raw `[win_logit, vp_margin_norm, own_vp_norm]` for `COCVN v1` flat models.
    #[must_use]
    pub fn predict(&self, x: &[f32; FEATURE_DIM]) -> [f32; 3] {
        let d = self.in_dim;
        let mut norm = [0.0_f32; FEATURE_DIM];
        for i in 0..d {
            norm[i] = ((x[i] - self.mean[i]) * self.inv_std[i]).clamp(-10.0, 10.0);
        }
        if let Some(ref gnn) = self.gnn {
            let mut combined = Vec::with_capacity(d + gnn.gnn_dim * 2);
            combined.extend_from_slice(&norm[..d]);
            combined.resize(d + gnn.gnn_dim * 2, 0.0);
            self.forward_mlp(&combined)
        } else {
            self.forward_mlp(&norm[..d])
        }
    }

    /// Forward pass returning raw `[win_logit, vp_margin_norm, own_vp_norm]` for `COCVN v2`
    /// spatial `HexGNN + Global ResMLP` models (falls back cleanly to `predict` for `v1`).
    #[must_use]
    pub fn predict_with_map(&self, x: &[f32; FEATURE_DIM], map: &HexMapFeatures) -> [f32; 3] {
        let d = self.in_dim;
        let mut norm = [0.0_f32; FEATURE_DIM];
        for i in 0..d {
            norm[i] = ((x[i] - self.mean[i]) * self.inv_std[i]).clamp(-10.0, 10.0);
        }
        if let Some(ref gnn) = self.gnn {
            let spatial = gnn.encode(map);
            let mut combined = Vec::with_capacity(d + spatial.len());
            combined.extend_from_slice(&norm[..d]);
            combined.extend_from_slice(&spatial);
            self.forward_mlp(&combined)
        } else {
            self.forward_mlp(&norm[..d])
        }
    }

    /// Scalar state value in heuristic-comparable units (win probability + VP margin + own VP).
    #[must_use]
    pub fn score_state(&self, game: &Game, seat: usize) -> f64 {
        let feats = extract_features(game, seat);
        let [win_logit, vp_margin_norm, own_vp_norm] = if self.gnn.is_some() {
            let map = extract_hex_map(game, seat);
            self.predict_with_map(&feats, &map)
        } else {
            self.predict(&feats)
        };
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
