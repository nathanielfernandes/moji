use std::collections::{BTreeMap};
use std::path::{Path, PathBuf};

const EMOJI_DATA_FILE: &str = "data/emoji-data.txt";
const EMOJI_DATA_URL: &str = "https://unicode.org/Public/UCD/latest/ucd/emoji/emoji-data.txt";

const WANTED: &[&str] = &["Emoji", "Emoji_Presentation"];

const SHORTCODE_PRESETS: &[&str] = &["joypixels", "emojibase", "github", "iamcal", "cldr"];
const SHORTCODE_BASE_URL: &str = "https://cdn.jsdelivr.net/npm/emojibase-data@latest/en/shortcodes";
const SHORTCODE_DIR: &str = "data/shortcodes";

const REFRESH_ENV: &str = "MOJI_REFRESH_DATA";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed={REFRESH_ENV}");

    let parse_shortcodes = std::env::var("CARGO_FEATURE_SHORTCODES").is_ok();
    let parse_discord = std::env::var("CARGO_FEATURE_DISCORD").is_ok();

    let should_refresh = std::env::var(REFRESH_ENV).is_ok();
    let manifest =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set"));

    let emoji_data = load_emoji_data(&manifest, should_refresh);
    let properties = parse_emoji_properties(&emoji_data);

    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR not set")).join("tables.rs");

    let shortcodes = if parse_shortcodes {
        Some(collect_shortcodes(&manifest, should_refresh))
    } else {
        None
    };

    let code = emit_tables(&properties, shortcodes.as_ref(), parse_discord);
    std::fs::write(&out, code).expect("failed to write tables.rs");
}

fn insert_if_valid(map: &mut BTreeMap<String, String>, shortcode: &str, glyph: &str) {
    if shortcode.is_empty() || glyph.is_empty() {
        return;
    }

    let mut norm = String::with_capacity(shortcode.len());
    for c in shortcode.chars() {
        let lc = c.to_ascii_lowercase();
        match lc {
            'a'..='z' | '0'..='9' | '_' | '+' | '-' => norm.push(lc),
            _ => return,
        }
    }

    map.entry(norm).or_insert_with(|| glyph.to_string());
}

fn hexcode_to_glyph(hexcode: &str) -> Option<String> {
    let mut s = String::new();
    for part in hexcode.split('-') {
        let codepoint = u32::from_str_radix(part, 16).ok()?;
        s.push(std::char::from_u32(codepoint)?);
    }
    Some(s)
}

fn parse_emoji_properties(data: &str) -> BTreeMap<&'static str, Vec<(u32, u32)>> {
    let mut out = BTreeMap::<&'static str, Vec<(u32, u32)>>::new();

    for w in WANTED {
        out.insert(w, Vec::new());
    }

    for line in data.lines() {
        // skip comments and empty lines
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }

        let mut parts = line.split(';').map(str::trim);
        let codepoint = parts.next().expect("missing codepoint");
        let property = parts.next().expect("missing property");

        let Some(slot) = WANTED.iter().find(|&&w| w == property) else {
            continue;
        };

        let (start, end) = match codepoint.split_once("..") {
            Some((start, end)) => (
                u32::from_str_radix(start, 16).expect("invalid codepoint"),
                u32::from_str_radix(end, 16).expect("invalid codepoint"),
            ),
            None => {
                let v = u32::from_str_radix(codepoint, 16).expect("invalid codepoint");
                (v, v)
            }
        };

        out.get_mut(slot).expect("missing slot").push((start, end));
    }

    // merge overlapping and adjacent ranges
    for v in out.values_mut() {
        v.sort_unstable();

        let mut merged = Vec::<(u32, u32)>::with_capacity(v.len());
        for &(start, end) in v.iter() {
            if let Some(last) = merged.last_mut() {
                if start <= last.1.saturating_add(1) {
                    last.1 = last.1.max(end);
                    continue;
                }
            }

            merged.push((start, end));
        }

        *v = merged;
    }

    out
}

fn collect_shortcodes(manifest: &Path, should_refresh: bool) -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> = BTreeMap::new();

    for emoji in emojis::iter() {
        let glyph = emoji.as_str();
        for shortcode in emoji.shortcodes() {
            insert_if_valid(&mut map, shortcode, glyph);
        }
    }

    let dir = manifest.join(SHORTCODE_DIR);
    std::fs::create_dir_all(&dir).ok();

    for preset in SHORTCODE_PRESETS {
        let data = load_shortcode_preset(&dir, preset, should_refresh);
        consume_preset(&mut map, &data);
    }

    map
}

fn fetch_data(url: &str) -> String {
    ureq::get(url)
        .call()
        .unwrap_or_else(|e| panic!("failed to fetch {}: {}", url, e))
        .body_mut()
        .read_to_string()
        .expect("response not valid utf-8")
}

fn load_emoji_data(manifest: &Path, should_refresh: bool) -> String {
    let path = manifest.join(EMOJI_DATA_FILE);
    if path.exists() && !should_refresh {
        return std::fs::read_to_string(&path).expect("failed to read emoji data file");
    }

    if !should_refresh {
        panic!(
            "emoji data file not found at {}. Run with {REFRESH_ENV}=1 to fetch it.",
            path.display()
        );
    }

    eprintln!("Fetching emoji data from {EMOJI_DATA_URL}...");

    let body = fetch_data(EMOJI_DATA_URL);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("failed to create directories for emoji data file");
    }

    std::fs::write(&path, &body).expect("failed to write emoji data file");

    body
}

fn load_shortcode_preset(dir: &Path, preset: &str, should_refresh: bool) -> String {
    let local = dir.join(format!("{}.json", preset));
    if local.exists() && !should_refresh {
        return std::fs::read_to_string(&local).expect("failed to read shortcode preset file");
    }

    if !should_refresh {
        panic!(
            "missing shortcode preset file for {preset} at {}. Run with {REFRESH_ENV}=1 to fetch it.",
            local.display()
        )
    }
    let url = format!("{SHORTCODE_BASE_URL}/{preset}.json");

    eprintln!("Fetching shortcode preset {preset} from {url}...");

    let body = fetch_data(&url);

    std::fs::write(&local, &body).expect("failed to write shortcode preset file");

    body
}

fn consume_preset(map: &mut BTreeMap<String, String>, data: &str) {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Val {
        One(String),
        Many(Vec<String>),
    }
    let json: std::collections::HashMap<String, Val> =
        serde_json::from_str(data).expect("failed to parse shortcode preset JSON");

    for (hexcode, val) in json {
        let Some(glyph) = hexcode_to_glyph(&hexcode) else {
            continue;
        };
        match val {
            Val::One(s) => insert_if_valid(map, &s, &glyph),
            Val::Many(v) => {
                for s in v {
                    insert_if_valid(map, &s, &glyph);
                }
            }
        }
    }
}

fn emit_tables(
    properties: &BTreeMap<&'static str, Vec<(u32, u32)>>,
    shortcodes: Option<&BTreeMap<String, String>>,
    parse_discord: bool,
) -> String {
    let mut s = String::new();
    s.push_str("// generated by build.rs, DO NOT EDIT\n\n");

    emit_smp_ranges(&mut s, properties);
    emit_smp_dense(&mut s, properties);
    emit_byte_class(&mut s);
    emit_ascii_trigger(&mut s, shortcodes.is_some(), parse_discord);
    emit_bmp_pair(&mut s, properties);

    if let Some(shortcodes) = shortcodes {
        emit_shortcodes(&mut s, shortcodes);
    }

    s
}

// supplementary multiligual plane (smp) only ranges (codepoints >= 0x10000)
fn emit_smp_ranges(s: &mut String, properties: &BTreeMap<&'static str, Vec<(u32, u32)>>) {
    let mut smp: Vec<(u32, u32)> = Vec::new();
    for (name, ranges) in properties {
        for &(start, end) in ranges {
            if end >= 0x10000 {
                smp.push((start, end));
            }
        }

        s.push_str(&format!(
            "pub(crate) static {}_SMP: &[(u32, u32)] = &[\n",
            name.to_uppercase(),
        ));

        for &(start, end) in &smp {
            s.push_str(&format!("    (0x{start:X}, 0x{end:X}),\n"));
        }

        s.push_str("];\n\n");
    }
}

// dense supplementary multiligual plane (smp) ranges
fn emit_smp_dense(s: &mut String, properties: &BTreeMap<&'static str, Vec<(u32, u32)>>) {
    const DENSE_LO: u32 = 0x1F000;
    const DENSE_HI: u32 = 0x20000;

    s.push_str(&format!(
        "pub const SMP_DENSE_LO: u32 = 0x{:X};\n",
        DENSE_LO
    ));

    s.push_str(&format!(
        "pub const SMP_DENSE_HI: u32 = 0x{:X};\n",
        DENSE_HI
    ));

    const DENSE_WORDS: usize = ((DENSE_HI - DENSE_LO) / 64) as usize;

    let build_dense = |property: &str| {
        let mut words = [0u64; DENSE_WORDS];
        for &(start, end) in properties.get(property).expect("missing property") {
            let lo = start.max(DENSE_LO);
            let hi = end.min(DENSE_HI - 1);
            if lo > hi {
                continue;
            }
            for codepoint in lo..=hi {
                let offset = (codepoint - DENSE_LO) as usize;
                words[offset / 64] |= 1u64 << (offset % 64);
            }
        }
        words
    };

    let emoji_dense = build_dense("Emoji");
    let presentation_dense = build_dense("Emoji_Presentation");

    s.push_str(&format!(
        "pub static EMOJI_SMP_DENSE_PAIR: &[[u64; 2]; {}] = &[\n",
        DENSE_WORDS
    ));

    for i in 0..DENSE_WORDS {
        s.push_str(&format!(
            "    [0x{:016X}, 0x{:016X}],\n",
            emoji_dense[i], presentation_dense[i]
        ));
    }

    s.push_str("];\n\n");
}

// byte-class lookup table for ASCII codepoints, used for parsing shortcodes
// bit 0 = discord name byte [a-zA-Z0-9_]
// bit 1 = other name byte [a-zA-Z0-9_+-]
// bit 2 = digit [0-9]
fn emit_byte_class(s: &mut String) {
    let mut byte_class = [0u8; 256];
    for c in 0u8..=255 {
        let mut mask = 0u8;
        let is_alnum = c.is_ascii_alphanumeric();

        if is_alnum || c == b'_' {
            mask |= 0b001;
        }
        if is_alnum || c == b'_' || c == b'-' || c == b'+' {
            mask |= 0b010;
        }
        if c.is_ascii_digit() {
            mask |= 0b100;
        }
        byte_class[c as usize] = mask;
    }

    s.push_str("pub(crate) static BYTE_CLASS: &[u8; 256] = &[\n");
    for chunk in byte_class.chunks(16) {
        s.push_str("    ");
        for &b in chunk {
            s.push_str(&format!("0x{:02X}, ", b));
        }
        s.push_str("\n");
    }

    s.push_str("];\n\n");
}

// trigger look up table
// ascii triggers mark bytes that may start a token (discord, shortcode, keycap base)
fn emit_ascii_trigger(s: &mut String, parse_shortcodes: bool, parse_discord: bool) {
    let mut lut = [0u8; 256];
    for b in b'0'..=b'9' {
        lut[b as usize] = 1;
    }
    lut[b'#' as usize] = 1;
    lut[b'*' as usize] = 1;

    if parse_shortcodes {
        lut[b':' as usize] = 1;
    }
    if parse_discord {
        lut[b'<' as usize] = 1;
    }

    for b in 0x80..=0xFFu16 {
        lut[b as usize] = 1;
    }

    s.push_str("pub(crate) static ASCII_TRIGGER: &[u8; 256] = &[\n");
    for chunk in lut.chunks(16) {
        s.push_str("    ");
        for &b in chunk {
            s.push_str(&format!("{}, ", b));
        }
        s.push_str("\n");
    }
    s.push_str("];\n\n");
}

// interleaved basic multilingual plane: emoji + emoji presentation
// lol so we can share a cache line
// entry [i] = (emoji_word, presentation_word) for the 64 codepoints at i*64.
fn emit_bmp_pair(s: &mut String, properties: &BTreeMap<&'static str, Vec<(u32, u32)>>) {
    let build_bmp = |property: &str| {
        let mut bmp = [0u64; 1024];

        for &(start, end) in properties.get(property).expect("missing property") {
            let hi = end.min(0xFFFF);
            if start > 0xFFFF {
                continue;
            }

            for codepoint in start..=hi {
                bmp[(codepoint / 64) as usize] |= 1u64 << (codepoint % 64);
            }
        }

        bmp
    };

    let emoji_bmp = build_bmp("Emoji");
    let presentation_bmp = build_bmp("Emoji_Presentation");

    s.push_str("pub static EMOJI_BMP_PAIR: &[[u64; 2]; 1024] = &[\n");
    for i in 0..1024 {
        s.push_str(&format!(
            "    [0x{:016X}, 0x{:016X}],\n",
            emoji_bmp[i], presentation_bmp[i]
        ));
    }
    s.push_str("];\n\n");
}

// shortcodes phf map
fn emit_shortcodes(s: &mut String, shortcodes: &BTreeMap<String, String>) {
    let mut map = phf_codegen::Map::<&str>::new();

    for (shortcode, glyph) in shortcodes {
        map.entry(shortcode, format!("{:?}", glyph));
    }

    s.push_str("pub static SHORTCODES: phf::Map<&'static str, &'static str> = ");
    s.push_str(&map.build().to_string());
    s.push_str(";\n\n");
}
