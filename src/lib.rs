#![no_std]

use crate::unicode::match_unicode_emoji;

mod tables {
    include!(concat!(env!("OUT_DIR"), "/tables.rs"));
}
mod unicode;

#[cfg(feature = "shortcodes")]
mod shortcode;
#[cfg(feature = "shortcodes")]
pub use shortcode::{resolve_shortcode, resolve_shortcode_unchecked};

#[cfg(feature = "discord")]
mod discord;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    #[inline(always)]
    fn new(start: usize, end: usize) -> Self {
        Span {
            start: start as u32,
            end: end as u32,
        }
    }

    #[inline(always)]
    pub fn range(self) -> core::ops::Range<usize> {
        self.start as usize..self.end as usize
    }

    #[inline(always)]
    pub fn text(self, input: &str) -> &str {
        &input[self.start as usize..self.end as usize]
    }

    // same as text() but skips bounds and utf-8 boundary checks
    #[inline(always)]
    pub unsafe fn text_unchecked(self, input: &str) -> &str {
        unsafe { input.get_unchecked(self.start as usize..self.end as usize) }
    }

    // resolve this span to an emoji glyph, treating its text as a bare shortcode
    #[cfg(feature = "shortcodes")]
    #[inline]
    pub fn shortcode(self, input: &str) -> Option<&'static str> {
        resolve_shortcode(self.text(input))
    }

    // same as shortcode() but skips bounds and utf-8 boundary checks
    #[cfg(feature = "shortcodes")]
    #[inline]
    pub unsafe fn shortcode_unchecked(self, input: &str) -> Option<&'static str> {
        resolve_shortcode(unsafe { self.text_unchecked(input) })
    }

    // same as shortcode_unchecked but unsafely unwraps the Option, returning the emoji glyph
    #[cfg(feature = "shortcodes")]
    #[inline]
    pub unsafe fn shortcode_unwrap_unchecked(self, input: &str) -> &'static str {
        unsafe { resolve_shortcode_unchecked(self.text_unchecked(input)) }
    }

    #[inline(always)]
    pub fn is_empty(self) -> bool {
        self.start == self.end
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextSpan {
    Text(Span),
    UnicodeEmoji(Span),
    #[cfg(feature = "shortcodes")]
    ShortcodeEmoji(Span),
    #[cfg(feature = "discord")]
    DiscordEmoji {
        name: Span,
        id: Span,
        animated: bool,
    },
}

// decode one codepoint from a known valid utf-8 byte slice.
#[inline(always)]
fn peek_utf8(bytes: &[u8], pos: usize) -> Option<(u32, usize)> {
    let b0 = *bytes.get(pos)?;
    if b0 < 0x80 {
        return Some((b0 as u32, 1));
    }
    if b0 < 0xE0 {
        let b1 = *bytes.get(pos + 1)? as u32;
        let cp = ((b0 as u32 & 0x1F) << 6) | (b1 & 0x3F);
        Some((cp, 2))
    } else if b0 < 0xF0 {
        let b1 = *bytes.get(pos + 1)? as u32;
        let b2 = *bytes.get(pos + 2)? as u32;
        let cp = ((b0 as u32 & 0x0F) << 12) | ((b1 & 0x3F) << 6) | (b2 & 0x3F);
        Some((cp, 3))
    } else {
        let b1 = *bytes.get(pos + 1)? as u32;
        let b2 = *bytes.get(pos + 2)? as u32;
        let b3 = *bytes.get(pos + 3)? as u32;
        let cp =
            ((b0 as u32 & 0x07) << 18) | ((b1 & 0x3F) << 12) | ((b2 & 0x3F) << 6) | (b3 & 0x3F);
        Some((cp, 4))
    }
}

pub struct Spans<'a> {
    s: &'a str,
    pos: usize,
    text_start: usize,
    pending: Option<TextSpan>,

    #[cfg(feature = "discord")]
    parse_discord: bool,
    #[cfg(feature = "shortcodes")]
    parse_shortcodes: bool,
}

impl<'a> Spans<'a> {
    #[inline(always)]
    pub fn new(
        s: &'a str,
        #[cfg(feature = "discord")] parse_discord: bool,
        #[cfg(feature = "shortcodes")] parse_shortcodes: bool,
    ) -> Self {
        Spans {
            s,
            pos: 0,
            text_start: 0,
            pending: None,
            #[cfg(feature = "discord")]
            parse_discord,
            #[cfg(feature = "shortcodes")]
            parse_shortcodes,
        }
    }
}

impl<'a> Iterator for Spans<'a> {
    type Item = TextSpan;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(em) = self.pending.take() {
            return Some(em);
        }

        let bytes = self.s.as_bytes();
        let len = bytes.len();

        while self.pos < len {
            let b = bytes[self.pos];

            // ascii fast path, single lut lookup (non-ascii is also "set")
            if tables::ASCII_TRIGGER[b as usize] == 0 {
                self.pos += 1;
                continue;
            }

            #[cfg(feature = "discord")]
            if self.parse_discord && b == b'<' {
                if let Some(e) = discord::match_emoji(bytes, self.pos) {
                    let span = TextSpan::DiscordEmoji {
                        name: e.name,
                        id: e.id,
                        animated: e.animated,
                    };
                    return Some(self.emit_with_pending(e.total, span));
                }
                self.pos += 1;
                continue;
            }

            #[cfg(feature = "shortcodes")]
            if self.parse_shortcodes && b == b':' {
                if let Some((name, total)) = shortcode::match_shortcode(bytes, self.pos) {
                    if shortcode::is_known_shortcode(name.text(self.s)) {
                        return Some(self.emit_with_pending(total, TextSpan::ShortcodeEmoji(name)));
                    }
                }
                self.pos += 1;
                continue;
            }

            // remaining ASCII triggers are keycap bases (0-9, #, *)
            // a valid keycap requires VS16 next (lead byte 0xEF), skip otherwise to avoid a redundant emoji match
            if b < 0x80 && bytes.get(self.pos + 1) != Some(&0xEF) {
                self.pos += 1;
                continue;
            }

            // utf-8 lead byte, decode once and pass into the emoji matcher
            let (first, first_len) = match peek_utf8(bytes, self.pos) {
                Some(x) => x,
                None => {
                    self.pos += 1;
                    continue;
                }
            };

            match match_unicode_emoji(bytes, self.pos, first, first_len) {
                Ok(emoji_len) => {
                    let span = Span::new(self.pos, self.pos + emoji_len);
                    return Some(self.emit_with_pending(emoji_len, TextSpan::UnicodeEmoji(span)));
                }
                Err(skip) => {
                    self.pos += skip;
                }
            }
        }

        if self.text_start < self.pos {
            let t = Span::new(self.text_start, self.pos);
            self.text_start = self.pos;
            return Some(TextSpan::Text(t));
        }
        None
    }
}

impl<'a> Spans<'a> {
    #[inline]
    fn emit_with_pending(&mut self, eat: usize, emoji: TextSpan) -> TextSpan {
        let start = self.pos;
        self.pos += eat;
        if self.text_start < start {
            let t = Span::new(self.text_start, start);
            self.text_start = self.pos;
            self.pending = Some(emoji);
            TextSpan::Text(t)
        } else {
            self.text_start = self.pos;
            emoji
        }
    }
}

// visit spans (enables all parsing features)
pub fn visit_spans<F: FnMut(TextSpan)>(input: &str, f: F) {
    #[cfg(all(feature = "discord", feature = "shortcodes"))]
    return visit_spans_with(input, true, true, f);

    #[cfg(all(feature = "discord", not(feature = "shortcodes")))]
    return visit_spans_with(input, true, f);

    #[cfg(all(not(feature = "discord"), feature = "shortcodes"))]
    return visit_spans_with(input, false, true, f);

    #[cfg(all(not(feature = "discord"), not(feature = "shortcodes")))]
    return visit_spans_with(input, f);
}

// unicode-only span walk: discord and shortcode matching compiled out.
#[cfg(any(feature = "discord", feature = "shortcodes"))]
pub fn visit_unicode_spans<F: FnMut(TextSpan)>(input: &str, f: F) {
    #[cfg(all(feature = "discord", feature = "shortcodes"))]
    return visit_spans_with(input, false, false, f);

    #[cfg(all(feature = "discord", not(feature = "shortcodes")))]
    return visit_spans_with(input, false, f);

    #[cfg(all(not(feature = "discord"), feature = "shortcodes"))]
    return visit_spans_with(input, false, false, f);
}

pub fn visit_spans_with<F: FnMut(TextSpan)>(
    input: &str,
    #[cfg(feature = "discord")] parse_discord: bool,
    #[cfg(feature = "shortcodes")] parse_shortcodes: bool,
    mut f: F,
) {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut pos = 0;
    let mut text_start = 0;

    macro_rules! flush_text {
        ($end:expr) => {
            if text_start < $end {
                f(TextSpan::Text(Span::new(text_start, $end)));
            }
        };
    }

    while pos < len {
        let b = bytes[pos];

        // ascii fast path: stay in the text run
        if tables::ASCII_TRIGGER[b as usize] == 0 {
            pos += 1;
            continue;
        }

        #[cfg(feature = "discord")]
        if parse_discord && b == b'<' {
            if let Some(e) = discord::match_emoji(bytes, pos) {
                flush_text!(pos);
                f(TextSpan::DiscordEmoji {
                    name: e.name,
                    id: e.id,
                    animated: e.animated,
                });
                pos += e.total;
                text_start = pos;
                continue;
            }
            pos += 1;
            continue;
        }

        #[cfg(feature = "shortcodes")]
        if parse_shortcodes && b == b':' {
            if let Some((name, total)) = shortcode::match_shortcode(bytes, pos) {
                if shortcode::is_known_shortcode(name.text(input)) {
                    flush_text!(pos);
                    f(TextSpan::ShortcodeEmoji(name));
                    pos += total;
                    text_start = pos;
                    continue;
                }
            }
            pos += 1;
            continue;
        }

        // keycap short-circuit: only worth a full emoji match if next byte is VS16's lead (0xEF)
        if b < 0x80 && bytes.get(pos + 1) != Some(&0xEF) {
            pos += 1;
            continue;
        }

        let (first, first_len) = match peek_utf8(bytes, pos) {
            Some(x) => x,
            None => {
                pos += 1;
                continue;
            }
        };
        match match_unicode_emoji(bytes, pos, first, first_len) {
            Ok(emoji_len) => {
                flush_text!(pos);
                f(TextSpan::UnicodeEmoji(Span::new(pos, pos + emoji_len)));
                pos += emoji_len;
                text_start = pos;
            }
            Err(_) => {
                pos += first_len;
            }
        }
    }

    flush_text!(pos);
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;

    #[derive(Debug, PartialEq, Eq)]
    #[allow(dead_code)]
    enum S<'a> {
        Text(&'a str),
        UnicodeEmoji(&'a str),
        ShortcodeEmoji(&'a str),
        Discord {
            name: &'a str,
            id: &'a str,
            animated: bool,
        },
    }

    fn res_span(sp: TextSpan, input: &str) -> S<'_> {
        match sp {
            TextSpan::Text(r) => S::Text(r.text(input)),
            TextSpan::UnicodeEmoji(r) => S::UnicodeEmoji(r.text(input)),
            #[cfg(feature = "shortcodes")]
            TextSpan::ShortcodeEmoji(r) => S::ShortcodeEmoji(r.text(input)),
            #[cfg(feature = "discord")]
            TextSpan::DiscordEmoji { name, id, animated } => S::Discord {
                name: name.text(input),
                id: id.text(input),
                animated,
            },
        }
    }

    fn collect(s: &str) -> Vec<S<'_>> {
        Spans::new(
            s,
            #[cfg(feature = "discord")]
            true,
            #[cfg(feature = "shortcodes")]
            true,
        )
        .map(|sp| res_span(sp, s))
        .collect()
    }

    #[test]
    fn plain_text() {
        assert_eq!(collect("hello world"), vec![S::Text("hello world")]);
    }

    #[test]
    fn single_emoji() {
        let v = collect("a😀b");
        assert_eq!(v[0], S::Text("a"));
        assert_eq!(v[1], S::UnicodeEmoji("😀"));
        assert_eq!(v[2], S::Text("b"));
    }

    #[test]
    fn skin_tone() {
        assert_eq!(collect("👋🏽"), vec![S::UnicodeEmoji("👋🏽")]);
    }

    #[test]
    fn flag() {
        let v = collect("🇨🇦x");
        assert_eq!(v[0], S::UnicodeEmoji("🇨🇦"));
        assert_eq!(v[1], S::Text("x"));
    }

    #[test]
    fn keycap() {
        let v = collect("1\u{FE0F}\u{20E3}");
        assert_eq!(v, vec![S::UnicodeEmoji("1\u{FE0F}\u{20E3}")]);
    }

    #[test]
    fn zwj_family() {
        let s = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        assert_eq!(collect(s), vec![S::UnicodeEmoji(s)]);
    }

    #[cfg(feature = "shortcodes")]
    #[test]
    fn shortcode() {
        let v = collect("hi :smile: !");
        assert_eq!(v[0], S::Text("hi "));
        assert_eq!(v[1], S::ShortcodeEmoji("smile"));
        assert_eq!(v[2], S::Text(" !"));
    }

    #[cfg(feature = "shortcodes")]
    #[test]
    fn unknown_shortcode_stays_text() {
        assert_eq!(collect(":notarealemoji:"), vec![S::Text(":notarealemoji:")]);
    }

    #[cfg(feature = "shortcodes")]
    #[test]
    fn resolve_shortcode_to_glyph() {
        assert_eq!(super::resolve_shortcode("smile"), Some("\u{1F604}"));
        assert_eq!(super::resolve_shortcode("notarealemoji"), None);
    }

    #[cfg(feature = "shortcodes")]
    #[test]
    fn resolve_shortcode_from_span() {
        let input = "hi :smile: !";
        let span = Spans::new(
            input,
            #[cfg(feature = "discord")]
            false,
            #[cfg(feature = "shortcodes")]
            true,
        )
        .find_map(|sp| match sp {
            TextSpan::ShortcodeEmoji(s) => Some(s),
            _ => None,
        })
        .expect("expected a shortcode span");
        assert_eq!(span.shortcode(input), Some("\u{1F604}"));
        unsafe {
            assert_eq!(span.text_unchecked(input), "smile");
            assert_eq!(span.shortcode_unchecked(input), Some("\u{1F604}"));
            assert_eq!(span.shortcode_unwrap_unchecked(input), "\u{1F604}");
            assert_eq!(resolve_shortcode_unchecked("smile"), "\u{1F604}");
        }
    }

    #[cfg(feature = "discord")]
    #[test]
    fn discord() {
        assert_eq!(
            collect("<:wave:123>"),
            vec![S::Discord {
                name: "wave",
                id: "123",
                animated: false,
            }]
        );
    }

    #[cfg(feature = "discord")]
    #[test]
    fn discord_animated() {
        let v = collect("x<a:wave:456>y");
        assert_eq!(v[0], S::Text("x"));
        assert_eq!(
            v[1],
            S::Discord {
                name: "wave",
                id: "456",
                animated: true,
            }
        );
        assert_eq!(v[2], S::Text("y"));
    }

    #[cfg(feature = "discord")]
    #[test]
    fn discord_mentions_roles_channels_stay_text() {
        // only custom emoji is parsed; everything else stays text
        assert_eq!(collect("<@123>"), vec![S::Text("<@123>")]);
        assert_eq!(collect("<@!123>"), vec![S::Text("<@!123>")]);
        assert_eq!(collect("<@&456>"), vec![S::Text("<@&456>")]);
        assert_eq!(collect("<#789>"), vec![S::Text("<#789>")]);
    }

    #[cfg(feature = "discord")]
    #[test]
    fn malformed_emoji_stays_text() {
        assert_eq!(collect("<@>"), vec![S::Text("<@>")]);
        assert_eq!(collect("<:foo>"), vec![S::Text("<:foo>")]);
        assert_eq!(collect("<::123>"), vec![S::Text("<::123>")]);
    }

    #[cfg(feature = "shortcodes")]
    #[test]
    fn bare_colons_are_text() {
        assert_eq!(collect("a:nopenotreal:c"), vec![S::Text("a:nopenotreal:c")]);
    }

    #[test]
    fn vs16_promotes_text_default() {
        let v = collect("\u{2764}\u{FE0F}");
        assert_eq!(v, vec![S::UnicodeEmoji("\u{2764}\u{FE0F}")]);
    }

    fn collect_visit(s: &str) -> Vec<S<'_>> {
        let mut v = Vec::new();
        visit_spans(s, |sp| v.push(res_span(sp, s)));
        v
    }

    #[test]
    fn visit_spans_matches_spans_iterator() {
        // raw spans (byte ranges) must match between the iterator and push API
        let inputs = [
            "",
            "hello world",
            "a😀b",
            "👋🏽 hi :smile: :notreal: <:wave:123> <a:dance:456> 🇨🇦",
            "1\u{FE0F}\u{20E3} \u{2764}\u{FE0F}",
            "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467} text after",
            ":only:colons:",
            "<:foo>",
        ];
        for s in inputs {
            let from_iter: Vec<_> = Spans::new(
                s,
                #[cfg(feature = "discord")]
                false,
                #[cfg(feature = "shortcodes")]
                true,
            )
            .collect();
            let mut from_visit = Vec::new();
            visit_spans(s, |sp| from_visit.push(sp));
            assert_eq!(from_iter, from_visit, "mismatch on input {:?}", s);
        }
    }

    #[test]
    fn visit_spans_coalesces_text() {
        let v = collect_visit("hello world");
        assert_eq!(v, vec![S::Text("hello world")]);
    }

    #[test]
    fn visit_spans_unicode_only_skips_discord_and_shortcodes() {
        let mut v = Vec::new();
        let s = "a😀<:wave:1>:smile:";
        visit_unicode_spans(s, |sp| v.push(res_span(sp, s)));
        assert_eq!(v[0], S::Text("a"));
        assert_eq!(v[1], S::UnicodeEmoji("😀"));
        assert_eq!(v[2], S::Text("<:wave:1>:smile:"));
    }

    #[test]
    fn markdown_punctuation_stays_text() {
        // moji no longer parses markdown; emphasis/code/link punctuation is
        // just text. (`*` is still a keycap base but isn't followed by VS16.)
        assert_eq!(
            collect("**b** `c` [t](u)"),
            vec![S::Text("**b** `c` [t](u)")]
        );
    }

    #[test]
    fn span_offsets_are_absolute() {
        // ranges index the original input, not a copy
        let s = "a😀b";
        let v: Vec<_> = Spans::new(
            s,
            #[cfg(feature = "discord")]
            false,
            #[cfg(feature = "shortcodes")]
            true,
        )
        .collect();
        assert_eq!(v[1], TextSpan::UnicodeEmoji(Span { start: 1, end: 5 }));
        if let TextSpan::UnicodeEmoji(sp) = v[1] {
            assert_eq!(sp.text(s), "😀");
        }
    }
}
