use eyre::Context as _;
use eyre::Result;
use eyre::ensure;

const PROB_INIT: u16 = 1024;
const BIT_MODEL_BITS: u32 = 11;
const BIT_MODEL_TOTAL: u32 = 1 << BIT_MODEL_BITS;
const MOVE_BITS: u32 = 5;
const TOP_VALUE: u32 = 1 << 24;
const NUM_STATES: usize = 12;
const NUM_POS_STATES_MAX: usize = 16;
const MAX_DECOMPRESSED_BYTES: usize = 512 * 1024 * 1024;

/// Pure-Rust LZMA1 (`.lzma` standalone header) decompressor for Forge and `NeoForge`
/// binary patch bundles (`joined.lzma` and `patches.lzma`).
pub struct LzmaDecoder<'a> {
    input: &'a [u8],
    cursor: usize,
    range: u32,
    code: u32,
}

impl<'a> LzmaDecoder<'a> {
    /// Decompresses a standard 13-byte-header `.lzma` payload into memory.
    ///
    /// # Errors
    /// Returns an error if the header is invalid, the stream is truncated, or
    /// the decoded data references out-of-bounds dictionary offsets.
    #[expect(
        clippy::too_many_lines,
        reason = "LZMA1 decode loop keeps literal, match, rep, and EOS state transitions in one hot function."
    )]
    pub fn decompress(input: &'a [u8]) -> Result<Vec<u8>> {
        ensure!(
            input.len() >= 18,
            "LZMA stream is truncated (header < 18 bytes)"
        );
        let props = input[0];
        ensure!(props < 9 * 5 * 5, "Invalid LZMA properties byte {props}");
        let lc = usize::from(props % 9);
        let rem = props / 9;
        let lp = usize::from(rem % 5);
        let pb = usize::from(rem / 5);

        let dict_size = u32::from_le_bytes([input[1], input[2], input[3], input[4]]).max(4096);
        let uncompressed_size = u64::from_le_bytes([
            input[5], input[6], input[7], input[8], input[9], input[10], input[11], input[12],
        ]);
        let known_size = if uncompressed_size == u64::MAX {
            None
        } else {
            let size = usize::try_from(uncompressed_size)
                .wrap_err("LZMA uncompressed size overflows usize")?;
            ensure!(
                size <= MAX_DECOMPRESSED_BYTES,
                "LZMA declared size {size} exceeds bound"
            );
            Some(size)
        };

        ensure!(input[13] == 0, "Invalid LZMA range-coder leading byte");
        let code = u32::from_be_bytes([input[14], input[15], input[16], input[17]]);
        let mut decoder = Self {
            input,
            cursor: 18,
            range: u32::MAX,
            code,
        };

        let pos_mask = (1_usize << pb) - 1;
        let lp_mask = (1_usize << lp) - 1;

        let mut is_match = [PROB_INIT; NUM_STATES * NUM_POS_STATES_MAX];
        let mut is_rep = [PROB_INIT; NUM_STATES];
        let mut is_rep_g0 = [PROB_INIT; NUM_STATES];
        let mut is_rep_g1 = [PROB_INIT; NUM_STATES];
        let mut is_rep_g2 = [PROB_INIT; NUM_STATES];
        let mut is_rep0_long = [PROB_INIT; NUM_STATES * NUM_POS_STATES_MAX];
        let mut pos_slot_probs = [[PROB_INIT; 64]; 4];
        let mut pos_spec_probs: Vec<Vec<u16>> = (4_usize..14)
            .map(|slot| vec![PROB_INIT; 1_usize << ((slot >> 1) - 1)])
            .collect();
        let mut align_probs = [PROB_INIT; 16];
        let mut match_len = LenDecoder::new();
        let mut rep_len = LenDecoder::new();
        let mut literal_probs = vec![[PROB_INIT; 0x300]; 1_usize << (lc + lp)];

        let mut out = Vec::with_capacity(known_size.unwrap_or(64 * 1024).min(64 * 1024 * 1024));
        let mut state = 0_usize;
        let mut rep0 = 0_u32;
        let mut rep1 = 0_u32;
        let mut rep2 = 0_u32;
        let mut rep3 = 0_u32;

        while known_size.is_none_or(|target| out.len() < target) {
            let pos_state = out.len() & pos_mask;
            let match_idx = (state << 4) + pos_state;

            if decoder.decode_bit(&mut is_match[match_idx])? == 0 {
                let prev_byte = out.last().copied().unwrap_or(0);
                let lit_state =
                    ((out.len() & lp_mask) << lc) + (usize::from(prev_byte) >> (8 - lc));
                let lit_probs = &mut literal_probs[lit_state];
                let byte = if state < 7 {
                    decoder.decode_literal(lit_probs)?
                } else {
                    let match_byte = copy_byte_at(&out, rep0, dict_size)?;
                    decoder.decode_literal_matched(lit_probs, match_byte)?
                };
                out.push(byte);
                state = next_state_literal(state);
            } else {
                let len = if decoder.decode_bit(&mut is_rep[state])? == 1 {
                    if decoder.decode_bit(&mut is_rep_g0[state])? == 0 {
                        if decoder.decode_bit(&mut is_rep0_long[match_idx])? == 0 {
                            let byte = copy_byte_at(&out, rep0, dict_size)?;
                            out.push(byte);
                            state = next_state_short_rep(state);
                            continue;
                        }
                    } else {
                        let dist = if decoder.decode_bit(&mut is_rep_g1[state])? == 0 {
                            rep1
                        } else if decoder.decode_bit(&mut is_rep_g2[state])? == 0 {
                            let d = rep2;
                            rep2 = rep1;
                            d
                        } else {
                            let d = rep3;
                            rep3 = rep2;
                            rep2 = rep1;
                            d
                        };
                        rep1 = rep0;
                        rep0 = dist;
                    }
                    state = next_state_rep(state);
                    2 + rep_len.decode(&mut decoder, pos_state)?
                } else {
                    rep3 = rep2;
                    rep2 = rep1;
                    rep1 = rep0;
                    state = next_state_match(state);
                    let len = 2 + match_len.decode(&mut decoder, pos_state)?;
                    let len_state = (len - 2).min(3);
                    let pos_slot_u32 =
                        decoder.decode_bit_tree(&mut pos_slot_probs[len_state], 6)?;
                    let pos_slot = pos_slot_u32 as usize;
                    let dist = if pos_slot_u32 < 4 {
                        pos_slot_u32
                    } else {
                        let num_direct_bits = (pos_slot >> 1) - 1;
                        let base = (2 | (pos_slot_u32 & 1)) << num_direct_bits;
                        if pos_slot < 14 {
                            base + decoder.decode_reverse_bit_tree(
                                &mut pos_spec_probs[pos_slot - 4],
                                num_direct_bits,
                            )?
                        } else {
                            let high = decoder.decode_direct_bits(num_direct_bits - 4)? << 4;
                            let low = decoder.decode_reverse_bit_tree(&mut align_probs, 4)?;
                            base + high + low
                        }
                    };
                    if dist == u32::MAX {
                        break;
                    }
                    rep0 = dist;
                    len
                };

                let dist_usize = usize::try_from(rep0).wrap_err("LZMA distance overflows usize")?;
                ensure!(
                    dist_usize < out.len() && u64::from(rep0) < u64::from(dict_size),
                    "LZMA back-reference distance {rep0} exceeds output length {} (dict {dict_size})",
                    out.len()
                );
                let remaining_limit = known_size.unwrap_or(MAX_DECOMPRESSED_BYTES);
                ensure!(
                    out.len().saturating_add(len) <= remaining_limit,
                    "LZMA decoded length exceeds bound {remaining_limit}"
                );
                let start = out.len() - 1 - dist_usize;
                for offset in 0..len {
                    let byte = out[start + offset];
                    out.push(byte);
                }
            }
        }

        if let Some(expected) = known_size {
            ensure!(
                out.len() == expected,
                "LZMA decoded length {} differs from declared {expected}",
                out.len()
            );
        }
        Ok(out)
    }

    #[inline]
    fn normalize(&mut self) -> Result<()> {
        if self.range < TOP_VALUE {
            self.range <<= 8;
            let next = *self
                .input
                .get(self.cursor)
                .ok_or_else(|| eyre::eyre!("Unexpected EOF in LZMA range decoder"))?;
            self.cursor += 1;
            self.code = (self.code << 8) | u32::from(next);
        }
        Ok(())
    }

    #[inline]
    fn decode_bit(&mut self, prob: &mut u16) -> Result<u32> {
        let p = u32::from(*prob);
        let bound = (self.range >> BIT_MODEL_BITS) * p;
        if self.code < bound {
            self.range = bound;
            *prob += u16::try_from((BIT_MODEL_TOTAL - p) >> MOVE_BITS)
                .wrap_err("LZMA probability delta overflow")?;
            self.normalize()?;
            Ok(0)
        } else {
            self.range -= bound;
            self.code -= bound;
            *prob -= u16::try_from(p >> MOVE_BITS).wrap_err("LZMA probability delta overflow")?;
            self.normalize()?;
            Ok(1)
        }
    }

    fn decode_bit_tree(&mut self, probs: &mut [u16], num_bits: usize) -> Result<u32> {
        let mut m = 1_usize;
        for _ in 0..num_bits {
            let bit = self.decode_bit(&mut probs[m])? as usize;
            m = (m << 1) | bit;
        }
        u32::try_from(m - (1_usize << num_bits)).wrap_err("LZMA bit-tree symbol overflow")
    }

    fn decode_reverse_bit_tree(&mut self, probs: &mut [u16], num_bits: usize) -> Result<u32> {
        let mut m = 1_usize;
        let mut symbol = 0_u32;
        for bit_index in 0..num_bits {
            let bit = self.decode_bit(&mut probs[m])?;
            m = (m << 1) | (bit as usize);
            symbol |= bit << bit_index;
        }
        Ok(symbol)
    }

    fn decode_direct_bits(&mut self, num_bits: usize) -> Result<u32> {
        let mut result = 0_u32;
        for _ in 0..num_bits {
            self.range >>= 1;
            result <<= 1;
            if self.code >= self.range {
                self.code -= self.range;
                result |= 1;
            }
            self.normalize()?;
        }
        Ok(result)
    }

    fn decode_literal(&mut self, probs: &mut [u16; 0x300]) -> Result<u8> {
        let mut sym = 1_usize;
        while sym < 0x100 {
            let bit = self.decode_bit(&mut probs[sym])? as usize;
            sym = (sym << 1) | bit;
        }
        u8::try_from(sym & 0xFF).wrap_err("LZMA literal byte overflow")
    }

    fn decode_literal_matched(
        &mut self,
        probs: &mut [u16; 0x300],
        mut match_byte: u8,
    ) -> Result<u8> {
        let mut sym = 1_usize;
        while sym < 0x100 {
            let match_bit = usize::from((match_byte >> 7) & 1);
            match_byte <<= 1;
            let bit = self.decode_bit(&mut probs[((1 + match_bit) << 8) + sym])? as usize;
            sym = (sym << 1) | bit;
            if match_bit != bit {
                break;
            }
        }
        while sym < 0x100 {
            let bit = self.decode_bit(&mut probs[sym])? as usize;
            sym = (sym << 1) | bit;
        }
        u8::try_from(sym & 0xFF).wrap_err("LZMA matched literal byte overflow")
    }
}

struct LenDecoder {
    choice: u16,
    choice2: u16,
    low: [[u16; 8]; NUM_POS_STATES_MAX],
    mid: [[u16; 8]; NUM_POS_STATES_MAX],
    high: [u16; 256],
}

impl LenDecoder {
    fn new() -> Self {
        Self {
            choice: PROB_INIT,
            choice2: PROB_INIT,
            low: [[PROB_INIT; 8]; NUM_POS_STATES_MAX],
            mid: [[PROB_INIT; 8]; NUM_POS_STATES_MAX],
            high: [PROB_INIT; 256],
        }
    }

    fn decode(&mut self, decoder: &mut LzmaDecoder<'_>, pos_state: usize) -> Result<usize> {
        if decoder.decode_bit(&mut self.choice)? == 0 {
            Ok(decoder.decode_bit_tree(&mut self.low[pos_state], 3)? as usize)
        } else if decoder.decode_bit(&mut self.choice2)? == 0 {
            Ok(8 + decoder.decode_bit_tree(&mut self.mid[pos_state], 3)? as usize)
        } else {
            Ok(16 + decoder.decode_bit_tree(&mut self.high, 8)? as usize)
        }
    }
}

#[inline]
fn copy_byte_at(out: &[u8], rep0: u32, dict_size: u32) -> Result<u8> {
    let dist = usize::try_from(rep0).wrap_err("LZMA rep0 overflows usize")?;
    ensure!(
        dist < out.len() && rep0 < dict_size,
        "LZMA rep0 {rep0} out of range for output length {}",
        out.len()
    );
    Ok(out[out.len() - 1 - dist])
}

#[inline]
const fn next_state_literal(state: usize) -> usize {
    if state < 4 {
        0
    } else if state < 10 {
        state - 3
    } else {
        state - 6
    }
}

#[inline]
const fn next_state_match(state: usize) -> usize {
    if state < 7 { 7 } else { 10 }
}

#[inline]
const fn next_state_rep(state: usize) -> usize {
    if state < 7 { 8 } else { 11 }
}

#[inline]
const fn next_state_short_rep(state: usize) -> usize {
    if state < 7 { 9 } else { 11 }
}
