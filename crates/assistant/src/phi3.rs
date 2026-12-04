//! D86: Phi-4-mini (GGUF architecture `phi3`) on the PC's processor.
//!
//! Adapted from candle-transformers 0.11 `models::quantized_phi3` (MIT OR Apache-2.0, © the candle
//! authors). That loader is written for Phi-3 and can't open Phi-4-mini, which differs in three
//! ways handled here:
//! * **tied output:** the file has no `output.weight`; the token embeddings are used for it;
//! * **partial rotary positions:** only the first `phi3.rope.dimension_count` (96) of each head's
//!   128 values are rotated, the rest pass through;
//! * **LongRoPE:** each rotary frequency is divided by `rope_factors_short` (prompts within the
//!   original 4,096-token context, which is all the assistant uses) and cos / sin are scaled by
//!   `phi3.rope.scaling.attn_factor`.
//!
//! Speed (D86): attention is worked out per key / value head group, so the cache is never copied
//! three times over for the 24 query heads; and the cache is a buffer that grows in steps and is
//! written in place, so adding one word never copies the whole conversation.
//!
//! Cloning: the engine keeps a copy primed with the instructions and clones it for each answer.
//! A clone shares the primed copy's buffer but only ever writes after the primed length, which the
//! primed copy never reads; writing anywhere else, or growing, uses a buffer of its own.

use candle_core::quantized::{gguf_file, QMatMul};
use candle_core::{DType, Device, IndexOp, Module, Result, Tensor, D};
use candle_nn::{Embedding, RmsNorm};
use std::collections::HashMap;

/// The assistant never reads or writes beyond the model's original context.
const MAX_SEQ_LEN: usize = 4_096;

#[derive(Debug, Clone)]
struct Mlp {
    ffn_up: QMatMul,
    ffn_down: QMatMul,
    i_size: usize,
}

impl Module for Mlp {
    fn forward(&self, xs: &Tensor) -> Result<Tensor> {
        let up_states = xs.apply(&self.ffn_up)?;
        let gate = up_states.narrow(D::Minus1, 0, self.i_size)?;
        let up_states = up_states.narrow(D::Minus1, self.i_size, self.i_size)?;
        let up_states = (up_states * gate.silu()?)?;
        up_states.apply(&self.ffn_down)
    }
}

#[derive(Debug, Clone)]
struct Layer {
    attn_qkv: QMatMul,
    attn_output: QMatMul,
    attn_norm: RmsNorm,
    ffn_norm: RmsNorm,
    mlp: Mlp,
    n_head: usize,
    n_kv_head: usize,
    head_dim: usize,
    rope_dim: usize,
    cos: Tensor,
    sin: Tensor,
    kv: Option<Kv>,
}

/// One layer's keys and values: buffers of shape (batch, kv heads, capacity, head_dim) of which
/// the first `len` positions are filled.
#[derive(Debug, Clone)]
struct Kv {
    k: Tensor,
    v: Tensor,
    len: usize,
}

/// Buffers grow in steps of this many positions.
const KV_STEP: usize = 512;

impl Kv {
    fn capacity(&self) -> usize {
        self.k.dim(2).unwrap_or(0)
    }
}

/// A new buffer holding the first `len` positions of `src` (if any), with room for `cap`.
fn kv_buffer(like: &Tensor, src: Option<&Tensor>, len: usize, cap: usize) -> Result<Tensor> {
    let (b, h, _, d) = like.dims4()?;
    let buf = Tensor::zeros((b, h, cap, d), like.dtype(), like.device())?;
    if let Some(src) = src.filter(|_| len > 0) {
        buf.slice_set(&src.narrow(2, 0, len)?.contiguous()?, 2, 0)?;
    }
    Ok(buf)
}

/// Adds `k` / `v` (positions `index_pos`…) to the cache and returns the whole filled part.
fn kv_append(kv: &mut Option<Kv>, k: &Tensor, v: &Tensor, index_pos: usize) -> Result<(Tensor, Tensor)> {
    let seq_len = k.dim(2)?;
    let needed = index_pos + seq_len;
    let round = |n: usize| n.div_ceil(KV_STEP).max(1).saturating_mul(KV_STEP).min(MAX_SEQ_LEN.max(n));
    // Starting again, or continuing from another point than this copy reached: a buffer of its
    // own, so a shared buffer is never overwritten where another copy reads.
    let fresh = kv.as_ref().is_none_or(|c| index_pos == 0 || index_pos != c.len);
    if fresh {
        let keep = match kv.as_ref() {
            Some(c) if index_pos > 0 && index_pos <= c.len => Some((c.k.clone(), c.v.clone())),
            _ if index_pos > 0 => candle_core::bail!("the model's memory does not reach position {index_pos}"),
            _ => None,
        };
        let cap = round(needed);
        *kv = Some(Kv {
            k: kv_buffer(k, keep.as_ref().map(|p| &p.0), index_pos, cap)?,
            v: kv_buffer(v, keep.as_ref().map(|p| &p.1), index_pos, cap)?,
            len: index_pos,
        });
    }
    let Some(c) = kv.as_mut() else { candle_core::bail!("no cache") };
    if needed > c.capacity() {
        let cap = round(needed.max(c.capacity() + KV_STEP));
        c.k = kv_buffer(k, Some(&c.k), c.len, cap)?;
        c.v = kv_buffer(v, Some(&c.v), c.len, cap)?;
    }
    c.k.slice_set(&k.contiguous()?, 2, c.len)?;
    c.v.slice_set(&v.contiguous()?, 2, c.len)?;
    c.len = needed;
    Ok((c.k.narrow(2, 0, needed)?, c.v.narrow(2, 0, needed)?))
}

impl Layer {
    /// Rotates the first `rope_dim` values of each head (NeoX layout); the rest pass through.
    fn rotate(&self, xs: &Tensor, index_pos: usize) -> Result<Tensor> {
        let (_b, _h, seq_len, _d) = xs.dims4()?;
        let cos = self.cos.narrow(0, index_pos, seq_len)?;
        let sin = self.sin.narrow(0, index_pos, seq_len)?;
        if self.rope_dim == self.head_dim {
            return candle_nn::rotary_emb::rope(&xs.contiguous()?, &cos, &sin);
        }
        let rot = xs.narrow(D::Minus1, 0, self.rope_dim)?.contiguous()?;
        let pass = xs.narrow(D::Minus1, self.rope_dim, self.head_dim - self.rope_dim)?;
        let rot = candle_nn::rotary_emb::rope(&rot, &cos, &sin)?;
        Tensor::cat(&[&rot, &pass], D::Minus1)
    }

    fn attention(&mut self, x: &Tensor, mask: Option<&Tensor>, index_pos: usize) -> Result<Tensor> {
        let (b, seq_len, n_embd) = x.dims3()?;
        let qkv = self.attn_qkv.forward(x)?;
        let q_len = self.n_head * self.head_dim;
        let kv_len = self.n_kv_head * self.head_dim;
        let q = qkv.narrow(D::Minus1, 0, q_len)?;
        let k = qkv.narrow(D::Minus1, q_len, kv_len)?;
        let v = qkv.narrow(D::Minus1, q_len + kv_len, kv_len)?;
        let q = q.reshape((b, seq_len, self.n_head, self.head_dim))?.transpose(1, 2)?;
        let k = k.reshape((b, seq_len, self.n_kv_head, self.head_dim))?.transpose(1, 2)?;
        let v = v.reshape((b, seq_len, self.n_kv_head, self.head_dim))?.transpose(1, 2)?.contiguous()?;
        let q = self.rotate(&q, index_pos)?.contiguous()?;
        let k = self.rotate(&k, index_pos)?.contiguous()?;

        let (k, v) = kv_append(&mut self.kv, &k, &v, index_pos)?;

        // Grouped attention: the query heads that share a key / value head are stacked as extra
        // rows (query head h uses kv head h / groups), so k and v are used as they are.
        let groups = self.n_head / self.n_kv_head;
        let q = q.reshape((b, self.n_kv_head, groups * seq_len, self.head_dim))?;
        // The model's own maths is float arithmetic; nothing here touches money.
        #[allow(clippy::float_arithmetic, clippy::cast_precision_loss)]
        let scale = 1.0 / (self.head_dim as f64).sqrt();
        let att = (q.matmul(&k.t()?)? * scale)?;
        let att = match mask {
            None => att,
            Some(m) => {
                let m = if groups > 1 { Tensor::cat(&vec![m; groups], 0)? } else { m.clone() };
                let m = m.broadcast_as(att.shape())?;
                let neg = Tensor::new(f32::NEG_INFINITY, att.device())?.broadcast_as(att.shape())?;
                m.where_cond(&neg, &att)?
            }
        };
        let att = candle_nn::ops::softmax_last_dim(&att)?;
        let y = att.matmul(&v)?;
        let y = y.reshape((b, self.n_head, seq_len, self.head_dim))?.transpose(1, 2)?.reshape((b, seq_len, n_embd))?;
        self.attn_output.forward(&y)
    }
}

#[derive(Debug, Clone)]
pub struct ModelWeights {
    tok_embeddings: Embedding,
    layers: Vec<Layer>,
    output_norm: RmsNorm,
    output: QMatMul,
    masks: HashMap<(usize, usize), Tensor>,
}

fn rms_norm(
    ct: &gguf_file::Content,
    r: &mut (impl std::io::Read + std::io::Seek),
    name: &str,
    eps: f64,
    device: &Device,
) -> Result<RmsNorm> {
    let w = ct.tensor(r, name, device)?.dequantize(device)?;
    Ok(RmsNorm::new(w, eps))
}

fn qmatmul(
    ct: &gguf_file::Content,
    r: &mut (impl std::io::Read + std::io::Seek),
    name: &str,
    device: &Device,
) -> Result<QMatMul> {
    QMatMul::from_qtensor(ct.tensor(r, name, device)?)
}

impl ModelWeights {
    pub fn from_gguf<R: std::io::Seek + std::io::Read>(
        ct: gguf_file::Content,
        reader: &mut R,
        device: &Device,
    ) -> Result<Self> {
        let md = |s: &str| match ct.metadata.get(s) {
            None => candle_core::bail!("cannot find {s} in metadata"),
            Some(v) => Ok(v),
        };
        let n_head = md("phi3.attention.head_count")?.to_u32()? as usize;
        let n_kv_head = md("phi3.attention.head_count_kv")?.to_u32()? as usize;
        let block_count = md("phi3.block_count")?.to_u32()? as usize;
        let n_embd = md("phi3.embedding_length")?.to_u32()? as usize;
        let i_size = md("phi3.feed_forward_length")?.to_u32()? as usize;
        let eps = f64::from(md("phi3.attention.layer_norm_rms_epsilon")?.to_f32()?);
        let head_dim = n_embd / n_head;
        let rope_dim = ct
            .metadata
            .get("phi3.rope.dimension_count")
            .map(|v| v.to_u32())
            .transpose()?
            .map_or(head_dim, |d| d as usize);
        let freq_base = ct.metadata.get("phi3.rope.freq_base").map(|v| v.to_f32()).transpose()?.unwrap_or(10_000.0);
        let attn_factor =
            ct.metadata.get("phi3.rope.scaling.attn_factor").map(|v| v.to_f32()).transpose()?.unwrap_or(1.0);

        // LongRoPE short factors (one per rotated pair), when the file has them.
        let factors: Option<Vec<f32>> = if ct.tensor_infos.contains_key("rope_factors_short.weight") {
            Some(
                ct.tensor(reader, "rope_factors_short.weight", device)?
                    .dequantize(device)?
                    .to_dtype(DType::F32)?
                    .flatten_all()?
                    .to_vec1()?,
            )
        } else {
            None
        };
        let (cos, sin) = rotary_tables(rope_dim, freq_base, factors.as_deref(), attn_factor, device)?;

        let embd_q = ct.tensor(reader, "token_embd.weight", device)?;
        let tok_embeddings = Embedding::new(embd_q.dequantize(device)?, n_embd);
        let output_norm = rms_norm(&ct, reader, "output_norm.weight", eps, device)?;
        let output = if ct.tensor_infos.contains_key("output.weight") {
            qmatmul(&ct, reader, "output.weight", device)?
        } else {
            QMatMul::from_qtensor(embd_q)?
        };

        let mut layers = Vec::with_capacity(block_count);
        for i in 0..block_count {
            let p = format!("blk.{i}");
            layers.push(Layer {
                attn_qkv: qmatmul(&ct, reader, &format!("{p}.attn_qkv.weight"), device)?,
                attn_output: qmatmul(&ct, reader, &format!("{p}.attn_output.weight"), device)?,
                attn_norm: rms_norm(&ct, reader, &format!("{p}.attn_norm.weight"), eps, device)?,
                ffn_norm: rms_norm(&ct, reader, &format!("{p}.ffn_norm.weight"), eps, device)?,
                mlp: Mlp {
                    ffn_up: qmatmul(&ct, reader, &format!("{p}.ffn_up.weight"), device)?,
                    ffn_down: qmatmul(&ct, reader, &format!("{p}.ffn_down.weight"), device)?,
                    i_size,
                },
                n_head,
                n_kv_head,
                head_dim,
                rope_dim,
                cos: cos.clone(),
                sin: sin.clone(),
                kv: None,
            });
        }
        Ok(Self { tok_embeddings, layers, output_norm, output, masks: HashMap::new() })
    }

    pub fn clear_kv_cache(&mut self) {
        for l in &mut self.layers {
            l.kv = None;
        }
    }

    fn mask(&mut self, seq_len: usize, index_pos: usize, device: &Device) -> Result<Tensor> {
        let key = (seq_len, index_pos + seq_len);
        if let Some(m) = self.masks.get(&key) {
            return Ok(m.clone());
        }
        let m = candle_transformers::utils::build_causal_mask(seq_len, index_pos, device)?;
        self.masks.insert(key, m.clone());
        Ok(m)
    }

    /// The next-token logits for the last position, shape `(1, vocab)`.
    pub fn forward(&mut self, xs: &Tensor, index_pos: usize) -> Result<Tensor> {
        let (_b, seq_len) = xs.dims2()?;
        if index_pos + seq_len > MAX_SEQ_LEN {
            candle_core::bail!("the chat is too long for the model ({} tokens)", index_pos + seq_len);
        }
        let mask = if seq_len == 1 { None } else { Some(self.mask(seq_len, index_pos, xs.device())?) };
        let mut xs = self.tok_embeddings.forward(xs)?;
        for layer in &mut self.layers {
            let ys = xs.apply(&layer.attn_norm)?;
            let ys = (layer.attention(&ys, mask.as_ref(), index_pos)? + &xs)?;
            let zs = ys.apply(&layer.ffn_norm)?.apply(&layer.mlp)?;
            xs = (zs + ys)?;
        }
        let xs = xs.apply(&self.output_norm)?.i((.., seq_len - 1, ..))?;
        self.output.forward(&xs)
    }
}

/// cos / sin tables for `MAX_SEQ_LEN` positions over `rope_dim / 2` frequencies.
#[allow(clippy::float_arithmetic, clippy::cast_precision_loss)]
fn rotary_tables(
    rope_dim: usize,
    base: f32,
    factors: Option<&[f32]>,
    attn_factor: f32,
    device: &Device,
) -> Result<(Tensor, Tensor)> {
    let half = rope_dim / 2;
    let inv: Vec<f32> = (0..half)
        .map(|i| {
            let f = factors.and_then(|v| v.get(i)).copied().unwrap_or(1.0);
            1.0 / (base.powf((2 * i) as f32 / rope_dim as f32) * f)
        })
        .collect();
    let inv = Tensor::new(inv.as_slice(), device)?.reshape((1, half))?;
    let pos = Tensor::arange(0u32, MAX_SEQ_LEN as u32, device)?.to_dtype(DType::F32)?.reshape((MAX_SEQ_LEN, 1))?;
    let freqs = pos.matmul(&inv)?;
    let scale = f64::from(attn_factor);
    Ok(((freqs.cos()? * scale)?, (freqs.sin()? * scale)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(vals: &[f32]) -> Tensor {
        Tensor::new(vals, &Device::Cpu).and_then(|x| x.reshape((1, 1, vals.len(), 1))).expect("tensor")
    }

    fn filled(x: &Tensor) -> Vec<f32> {
        x.flatten_all().and_then(|f| f.to_vec1()).expect("vec")
    }

    #[test]
    #[allow(clippy::cast_precision_loss)]
    fn the_cache_grows_in_place_and_a_clone_never_spoils_the_original() {
        let mut primed: Option<Kv> = None;
        let (k, _) = kv_append(&mut primed, &t(&[1.0, 2.0]), &t(&[1.0, 2.0]), 0).expect("first");
        assert_eq!(filled(&k), vec![1.0, 2.0]);
        // Two answers in turn, each from a clone of the primed copy.
        let mut a = primed.clone();
        let (k, _) = kv_append(&mut a, &t(&[3.0]), &t(&[3.0]), 2).expect("a");
        assert_eq!(filled(&k), vec![1.0, 2.0, 3.0]);
        let mut b = primed.clone();
        let (k, _) = kv_append(&mut b, &t(&[9.0, 8.0]), &t(&[9.0, 8.0]), 2).expect("b");
        assert_eq!(filled(&k), vec![1.0, 2.0, 9.0, 8.0]);
        let p = primed.as_ref().expect("primed");
        assert_eq!(filled(&p.k.narrow(2, 0, p.len).expect("narrow")), vec![1.0, 2.0]);
        // Going past the capacity moves to a bigger buffer with everything kept.
        let long: Vec<f32> = (0..KV_STEP).map(|i| i as f32).collect();
        let (k, _) = kv_append(&mut b, &t(&long), &t(&long), 4).expect("grow");
        assert_eq!(k.dim(2).expect("dim"), 4 + KV_STEP);
        assert_eq!(filled(&k)[..4], [1.0, 2.0, 9.0, 8.0]);
        // Continuing from an earlier point takes a buffer of its own.
        let mut c = primed.clone();
        let (k, _) = kv_append(&mut c, &t(&[5.0]), &t(&[5.0]), 1).expect("rewind");
        assert_eq!(filled(&k), vec![1.0, 5.0]);
        assert_eq!(filled(&p.k.narrow(2, 0, p.len).expect("narrow")), vec![1.0, 2.0]);
    }

    #[test]
    #[allow(clippy::float_arithmetic)]
    fn rotary_tables_apply_the_long_rope_factors_and_scale() {
        let dev = Device::Cpu;
        let (cos, sin) = rotary_tables(4, 10_000.0, Some(&[1.0, 2.0]), 1.5, &dev).expect("tables");
        assert_eq!(cos.dims(), &[MAX_SEQ_LEN, 2]);
        // Position 0: cos = scale, sin = 0.
        let c0: Vec<f32> = cos.i(0).expect("row").to_vec1().expect("vec");
        assert!(c0.iter().all(|v| (v - 1.5).abs() < 1e-6), "{c0:?}");
        // Position 1, second frequency: 1 / (10000^(2/4) * 2) = 0.005 radians.
        let s1: Vec<f32> = sin.i(1).expect("row").to_vec1().expect("vec");
        assert!((s1[1] - 1.5 * 0.005f32.sin()).abs() < 1e-6, "{s1:?}");
    }
}
