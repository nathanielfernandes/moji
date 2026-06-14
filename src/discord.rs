use crate::{Span, tables};

// byte-class bits in tables::BYTE_CLASS
const BC_DISCORD_NAME: u8 = 0b001; // [a-zA-Z0-9_]
const BC_DIGIT: u8 = 0b100; // [0-9]

pub(crate) struct Emoji {
    pub name: Span,
    pub id: Span,
    pub animated: bool,
    pub total: usize,
}

// assumes caller has verified b[start] == b'<'
// returns None for anything that doesn't match
#[inline]
pub(crate) fn match_emoji(b: &[u8], start: usize) -> Option<Emoji> {
    let mut i = start + 1;
    let animated = b.get(i) == Some(&b'a');
    if animated {
        i += 1;
    }
    if *b.get(i)? != b':' {
        return None;
    }
    i += 1;
    let name_start = i;
    while let Some(&c) = b.get(i) {
        if tables::BYTE_CLASS[c as usize] & BC_DISCORD_NAME == 0 {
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
    let id_start = i;
    while let Some(&c) = b.get(i) {
        if tables::BYTE_CLASS[c as usize] & BC_DIGIT == 0 {
            break;
        }
        i += 1;
    }
    let id_end = i;
    if id_end == id_start {
        return None;
    }
    if *b.get(i)? != b'>' {
        return None;
    }
    i += 1;
    Some(Emoji {
        name: Span::new(name_start, name_end),
        id: Span::new(id_start, id_end),
        animated,
        total: i - start,
    })
}
