use crate::{peek_utf8, tables};

#[inline(always)]
fn in_ranges(ranges: &[(u32, u32)], cp: u32) -> bool {
    ranges
        .binary_search_by(|&(s, e)| {
            if cp < s {
                core::cmp::Ordering::Greater
            } else if cp > e {
                core::cmp::Ordering::Less
            } else {
                core::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

const CLASS_EMOJI: u8 = 0b01;
const CLASS_PRES: u8 = 0b10;

// fused classification, one call returns both Emoji and Emoji_Presentation, saves a redunant branch
#[inline(always)]
fn emoji_class(cp: u32) -> u8 {
    if cp < 0x10000 {
        let w = (cp >> 6) as usize;
        let bit = cp & 63;
        let pair = tables::EMOJI_BMP_PAIR[w];
        let e = ((pair[0] >> bit) & 1) as u8;
        let p = ((pair[1] >> bit) & 1) as u8;
        e | (p << 1)
    } else if cp >= tables::SMP_DENSE_LO && cp < tables::SMP_DENSE_HI {
        let off = cp - tables::SMP_DENSE_LO;
        let w = (off >> 6) as usize;
        let bit = off & 63;
        let pair = tables::EMOJI_SMP_DENSE_PAIR[w];
        let e = ((pair[0] >> bit) & 1) as u8;
        let p = ((pair[1] >> bit) & 1) as u8;
        e | (p << 1)
    } else {
        let e = in_ranges(tables::EMOJI_SMP, cp) as u8;
        let p = in_ranges(tables::EMOJI_PRESENTATION_SMP, cp) as u8;
        e | (p << 1)
    }
}

#[inline(always)]
fn is_emoji_modifier(cp: u32) -> bool {
    (0x1F3FB..=0x1F3FF).contains(&cp)
}

#[inline(always)]
fn is_regional_indicator(cp: u32) -> bool {
    (0x1F1E6..=0x1F1FF).contains(&cp)
}

#[inline(always)]
fn is_keycap_base(cp: u32) -> bool {
    matches!(cp, 0x30..=0x39 | 0x23 | 0x2A)
}

#[inline(always)]
fn is_tag_spec(cp: u32) -> bool {
    (0xE0020..=0xE007E).contains(&cp)
}

const ZWJ: u32 = 0x200D;
const VS16: u32 = 0xFE0F;
const KEYCAP: u32 = 0x20E3;
const TAG_END: u32 = 0xE007F;

#[inline]
pub(crate) fn match_unicode_emoji(
    bytes: &[u8],
    start: usize,
    first: u32,
    first_len: usize,
) -> Result<usize, usize> {
    let mut cur = start + first_len;

    // flag, regional indicator pair
    if is_regional_indicator(first) {
        if let Some((c2, l2)) = peek_utf8(bytes, cur) {
            if is_regional_indicator(c2) {
                return Ok((cur + l2) - start);
            }
        }
        return Err(first_len);
    }

    // keycap, base + VS16 + KEYCAP
    if is_keycap_base(first) {
        if let Some((VS16, l2)) = peek_utf8(bytes, cur) {
            if let Some((KEYCAP, l3)) = peek_utf8(bytes, cur + l2) {
                return Ok((cur + l2 + l3) - start);
            }
        }
        return Err(first_len);
    }

    let mut end = cur;

    let cls = emoji_class(first);
    if cls & CLASS_PRES != 0 {
        // emoji-presentation default, optionally consume VS16
        // gate on VS16's utf-8 lead byte (0xEF) to skip the decode in the common case where next char is not VS16
        if bytes.get(cur) == Some(&0xEF) {
            if let Some((VS16, l)) = peek_utf8(bytes, cur) {
                cur += l;
                end = cur;
            }
        }
    } else if cls & CLASS_EMOJI != 0 {
        // text-default emoji, requires VS16 to render as emoji
        match peek_utf8(bytes, cur) {
            Some((VS16, l)) => {
                cur += l;
                end = cur;
            }
            _ => return Err(first_len),
        }
    } else {
        return Err(first_len);
    }

    // optional skin-tone modifier, lead 0xF0 for U+1F3FB..1F3FF
    if bytes.get(cur) == Some(&0xF0) {
        if let Some((c, l)) = peek_utf8(bytes, cur) {
            if is_emoji_modifier(c) {
                cur += l;
                end = cur;
            }
        }
    }

    // tag sequence, all tag codepoints (U+E0020..E007F) share lead 0xF3
    if bytes.get(cur) == Some(&0xF3) {
        loop {
            match peek_utf8(bytes, cur) {
                Some((c, l)) if is_tag_spec(c) => {
                    cur += l;
                    end = cur;
                }
                Some((TAG_END, l)) => {
                    cur += l;
                    end = cur;
                    break;
                }
                _ => break,
            }
        }
    }

    // ZWJ sequences, ZWJ (U+200D) lead is 0xE2
    while bytes.get(cur) == Some(&0xE2) {
        let Some((zwj, lz)) = peek_utf8(bytes, cur) else {
            break;
        };
        if zwj != ZWJ {
            break;
        }
        let Some((nxt, ln)) = peek_utf8(bytes, cur + lz) else {
            break;
        };
        if emoji_class(nxt) == 0 {
            break;
        }
        cur += lz + ln;
        end = cur;

        if bytes.get(cur) == Some(&0xEF) {
            if let Some((VS16, l)) = peek_utf8(bytes, cur) {
                cur += l;
                end = cur;
            }
        }
        if bytes.get(cur) == Some(&0xF0) {
            if let Some((c, l)) = peek_utf8(bytes, cur) {
                if is_emoji_modifier(c) {
                    cur += l;
                    end = cur;
                }
            }
        }
    }

    Ok(end - start)
}
