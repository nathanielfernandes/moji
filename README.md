## moji

This crate aims to solve the simple problem of parsing out emojis from text really fast.

It can parse out unicode emojis and optionally shortcodes + discord custom emojis.

```rust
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
```

You can get spans two ways
```rust
visit_spans(input, |span| {
    match span {
        Text(t) => t.text(input) // get &str
        ..
    }
});

// slightly slower on my eyeball benchmarks
for span in Spans::new(s, true, true) {
    match span {
        Text(t) => t.text(input) // get &str
        ..
    }
}
```