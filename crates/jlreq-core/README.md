<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# jlreq-core

`jlreq-core` composes Japanese text that you have already shaped.
You supply UTF-8 byte ranges, cluster advances, and line break opportunities.
The core selects lines and places clusters and inline constructs in integer units.
Your app handles fonts, shaping, bidirectional text, and rendering.
Use the [`jlreq` façade](https://github.com/34dipity/jlreq/tree/main/crates/jlreq) if you need font loading and shaping.

The core declares `rust-version = "1.85"`.
It uses `no_std` with `alloc` and has no external dependencies.

## Compose a paragraph

Run `cargo run -p jlreq-core --example minimal` from the repository.
The example sets a break opportunity between each pair of adjacent characters in `日本語組版`.
Each character spans 1,000 units.
A line spans 4,000 units, so the five characters need two lines.

```rust
use jlreq_core::{Break, Cluster, Frame, InlineExtent, Paragraph, ShapedText, Size, Style};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = "日本語組版";
    let clusters = source.char_indices().map(|(start, ch)| {
        let end = start + ch.len_utf8();
        Cluster::new(start..end, InlineExtent::from_units(1_000))
    });
    let text = ShapedText::new(source, Size::square(1_000)?, Frame::FullEm, clusters)?;
    let breaks = source.char_indices().skip(1).map(|(at, _)| Break::allowed(at));
    let paragraph = Paragraph::builder(text, InlineExtent::from_units(4_000))
        .breaks(breaks)
        .build()?;
    let layout = jlreq_core::compose(&paragraph, &Style::book_2020())?;
    if layout.lines().len() != 2 {
        return Err("expected two lines".into());
    }
    Ok(())
}
```

## Results and limits

`compose` returns a complete `Layout` or a `ComposeError`.
The core uses exact search throughout composition.
Use `ComposeError::code()` to identify the failure and `ComposeError::message()` to explain it.
`PageError` and `Diagnostic` provide the same pair of methods.
`CompositionLimits` bounds clusters, break candidates, constructs, tab stops, and search transitions.
A `Composer` reuses its allocations across calls, even after an error.

## Examples

The [minimal example](https://github.com/34dipity/jlreq/blob/main/crates/jlreq-core/examples/minimal.rs) shows how to pass break opportunities to the builder.
You can also [reuse a composer and handle a resource limit](https://github.com/34dipity/jlreq/blob/main/crates/jlreq-core/examples/composer.rs) or [place text vertically](https://github.com/34dipity/jlreq/blob/main/crates/jlreq-core/examples/core_vertical.rs).
The [integration test](https://github.com/34dipity/jlreq/blob/main/crates/jlreq-conformance/tests/reference_integration.rs) uses ICU4X and HarfRust to prepare text for the core.

Run `cargo doc -p jlreq-core --open` to read the API reference.
See the [project contacts](https://github.com/34dipity/jlreq#contact) for bug reports, feature requests, and private inquiries.
