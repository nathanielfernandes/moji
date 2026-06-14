fn main() {
    let s = r#"
        hello 👋🏽 world :wave_tone3: <a:wave:123> 🇨🇦 👨‍👩‍👧 1\u{FE0F}\u{20E3} asdsad :slight_smile:
        
        my name is nathan `soup` and I like `rust 🦀 maow`


        **bold** *italic* ***`both`*** __underline__ ~~strikethough~~

        ```rust
        fn main() {
            println!("hello world");🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀🦀
        }
        ```🇨🇦 👨‍👩‍👧 🇨🇦 👨‍👩‍👧 🇨🇦 👨‍👩‍👧 🇨🇦 👨‍👩‍👧 🇨🇦 👨‍👩‍👧 🇨🇦 👨‍👩‍👧 🇨🇦 👨‍👩‍👧 

        [goop](https://example.com) https://example.com `inline code`
    "#;

    let mut out = String::with_capacity(s.len());

    let start = std::time::Instant::now();
    moji::visit_spans_with(s, true, true, |sp| {
        // inside a closure rn
        match sp {
            moji::TextSpan::Text(t) => out.push_str(t.text(s)),
            moji::TextSpan::UnicodeEmoji(e) => out.push_str(&format!("[{}]", e.text(s))),
            moji::TextSpan::ShortcodeEmoji(sc) => out.push_str(&format!("[{}]", sc.text(s))),
            moji::TextSpan::DiscordEmoji { name, id, animated } => {
                out.push_str(&format!("[{}:{}:{animated}]", name.text(s), id.text(s)))
            }
        }
    });
    let duration = start.elapsed();
    println!("duration: {duration:?}");
    println!("output: {out}");

    out.clear();
    let start = std::time::Instant::now();
    for span in moji::Spans::new(s, true, true) {
        match span {
            moji::TextSpan::Text(t) => out.push_str(t.text(s)),
            moji::TextSpan::UnicodeEmoji(e) => out.push_str(&format!("[{}]", e.text(s))),
            moji::TextSpan::ShortcodeEmoji(sc) => out.push_str(&format!("[{}]", sc.text(s))),
            moji::TextSpan::DiscordEmoji { name, id, animated } => {
                out.push_str(&format!("[{}:{}:{animated}]", name.text(s), id.text(s)))
            }
        }
    }
    let duration = start.elapsed();
    println!("duration: {duration:?}");
}
