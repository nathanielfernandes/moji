#[cfg(feature = "shortcodes")]
use crate::Span;
use crate::tables;

#[cfg(feature = "shortcodes")]
#[inline(always)]
pub(crate) fn is_known_shortcode(name: &str) -> bool {
    tables::SHORTCODES.contains_key(name)
}

// resolve a bare (no colons) shortcode name to its emoji glyph
#[cfg(feature = "shortcodes")]
#[inline]
pub fn resolve_shortcode(name: &str) -> Option<&'static str> {
    tables::SHORTCODES.get(name).copied()
}

// same as resolve_shortcode() but unsafely unwraps the Option
#[cfg(feature = "shortcodes")]
#[inline]
pub unsafe fn resolve_shortcode_unchecked(name: &str) -> &'static str {
    unsafe { *tables::SHORTCODES.get(name).unwrap_unchecked() }
}

// byte-class bit in tables::BYTE_CLASS used by the shortcode matcher below
#[cfg(feature = "shortcodes")]
const BC_SHORTCODE_NAME: u8 = 0b010;

// assumes caller has verified b[start] == b':'
// returns the name span plus the total bytes consumed including delimiters
#[cfg(feature = "shortcodes")]
#[inline]
pub(crate) fn match_shortcode(b: &[u8], start: usize) -> Option<(Span, usize)> {
    let mut i = start + 1;
    let name_start = i;
    while let Some(&c) = b.get(i) {
        if tables::BYTE_CLASS[c as usize] & BC_SHORTCODE_NAME == 0 {
            break;
        }
        i += 1;
    }
    let name_end = i;
    if name_end == name_start {
        return None;
    }
    if *b.get(i)? != b':' {
        return None;
    }
    i += 1;
    Some((Span::new(name_start, name_end), i - start))
}
