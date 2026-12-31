<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Using jlreq

`jlreq` lays out Japanese and mixed-script UTF-8 text from in-memory fonts.
It selects a font for each grapheme and shapes text with HarfRust.
It resolves bidirectional text under Unicode Standard Annex #9.
It finds line breaks under Unicode Standard Annex #14.
It uses [`jlreq-core`](https://github.com/34dipity/jlreq/tree/main/crates/jlreq-core) for Japanese composition.
The result gives your renderer glyphs in visual order with physical coordinates and source ranges.

## Work from source

Version 0.1.0 remains unreleased.
Use Rust 1.88 or later.
Check out the repository alongside your app directory.

```sh
git clone https://github.com/34dipity/jlreq.git
cd jlreq
mise install
```

Return to the app directory and add the local dependency.

```sh
cargo add --path ../jlreq/crates/jlreq
```

To discover fonts on the operating system, enable the `system-fonts` feature.

```sh
cargo add --path ../jlreq/crates/jlreq --features system-fonts
```

The crate doesn't include fonts.
Supply the bytes of a TrueType or OpenType font such as [Noto Sans JP](https://fonts.google.com/noto/specimen/Noto+Sans+JP).
The examples read a font path from their first argument.

The Unicode version in `jlreq_core::SPECIFICATION` identifies the tables in the layout core.
The [text libraries](https://github.com/34dipity/jlreq/blob/main/docs/adr/support-compatible-dependencies-and-check-unicode-data-by-operation.md) use separate data for shaping, bidirectional text, and segmentation.
`Cargo.lock` records the versions that Cargo chose for your project.

## Quick start

<!-- jlreq-example: quickstart -->
```rust no_run
use jlreq::{FontLibrary, FontSize, LayoutOptions, LineExtent};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("pass a font file, e.g. NotoSansJP-Regular.otf")?;

    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;

    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout("日本語組版 — draw-ready glyphs", &fonts, options)?;

    for glyph in layout.glyphs() {
        if let Some(font) = layout.font(glyph.font_id()) {
            // Everything a renderer needs to draw this glyph:
            let _draw = (
                font.bytes(),
                font.face_index(),
                glyph.glyph_id(),
                glyph.draw_origin(),
                glyph.font_size_26_6().units(),
                glyph.variations(),
                font.synthesis(),
                glyph.transform(),
            );
        }
    }
    Ok(())
}
```

`TextLayout` retains the font resources its glyphs use.
Your renderer can use the result after you drop `FontLibrary`.
Font identifiers can have gaps.
Resolve each `GlyphPlacement::font_id` with `TextLayout::font`.

Each placement preserves the UTF-8 byte range and the bidirectional level.
Use the draw origin, effective size, variation axes, and transform in visual order.
`GlyphPlacement::origin` returns a `Point`.
`advance` and `offset` each return a `Displacement`.
Use `glyph.advance().x()` for the horizontal advance in layout units.
Use `glyph.advance().x_26_6()` for the exact value in units of 1/64.
`GlyphPlacement::transform` returns the same `CoordinateTransform` as the core.

`FontResource` retains the default axes and the synthetic weight and skew.
Use `FontResource::metrics` to align underlines, strikethroughs, and baselines.
Your renderer handles rasterization, drawing, and output to PDF or a graphics device.

`GlyphPlacement::cell_bounds` gives the physical bounds of a layout cell.
The bounds of lines and layouts also include whitespace and annotation cells.
Use the selected font outline to compute ink bounds.

Reuse a `LayoutEngine` for repeated calls.
Call `engine.traced(&mut trace)` to record the decisions of `layout` or `layout_document`.
Use `DocumentBuilder` to set spans, paragraph styles, and breaks.
The builder also supports ruby and eight other inline constructs.
Call `build` to copy the current document and keep editing the builder.
For text that you have already shaped, use `jlreq::core` to set clusters and break opportunities.

Use `RegionPlan::builder` and `TextLayout::flow` to divide continuous text into frames.
Use `LayoutOptions::for_pages` to choose line and page breaks together.
A layout with a page format rejects a region plan.

Use `jlreq::replay::write` to save either request in `jlreq.replay/1`.
Read the report with `jlreq::replay::read` and supply the same fonts to `Bundle::replay`.

## Composition policy

`Style` controls line breaking, hanging punctuation, ruby overhang, and spacing.
Apply a policy with `LayoutOptions::with_style`.
The default profile is `Style::jlreq_2020()`.
You can also choose `book_2020()`, `magazine_2020()`, `newspaper_2020()`, or `jis_reading_2020()`.
Use `StyleBuilder` to override a single choice.

```rust no_run
use jlreq::{FontSize, LayoutOptions, LineExtent, Style};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?)
        .with_style(Style::book_2020());
    let _ = options.style();
    Ok(())
}
```

## Typed documents and vertical layout

The builder supports nine JLReq inline structures.
The engine shapes ruby, emphasis marks, reference marks, and scripts.
`mono_ruby` and `jukugo_ruby` take one reading per base grapheme.
For `漢字`, pass `["かん", "じ"]` so the line can break between the two characters.
The shaper keeps ligatures within a reading.
A combining mark belongs in the same reading as its base character.
Use `group_ruby` for a single reading that stays together, or `ruby` for explicit runs.
`furiwake` balances its sublines automatically.
Place `mandatory_break` inside the range to choose where to split.

<!-- jlreq-example: document -->
```rust no_run
use jlreq::{
    DocumentBuilder, FontLibrary, FontSize, LayoutOptions, LineExtent, ScriptPosition, WritingMode,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("pass a font file, e.g. NotoSansJP-Regular.otf")?;

    let text = "漢字12 注記 割注 振分け 字取り * H2O x+y\n漢字\n漢字";
    let mut document = DocumentBuilder::new(text);
    document.group_ruby(0..6, "かんじ")?;
    document.tate_chu_yoko(6..8)?;
    document.emphasis_dots(9..15, '・')?;
    document.warichu(16..22)?;
    document.furiwake(23..32, 2, 1.0)?;
    document.jidori(33..42, 4)?;
    document.reference_mark(43..44, "※")?;
    document.script(45..48, "2", ScriptPosition::Subscript)?;
    document.formula(49..52)?;
    document.mono_ruby(53..59, ["かん", "じ"])?;
    document.jukugo_ruby(60..66, ["かん", "じ"])?;

    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;
    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?)
        .with_writing_mode(WritingMode::VerticalRl);
    let layout = jlreq::layout_document(&document.build()?, &fonts, options)?;
    assert!(
        layout
            .lines()
            .iter()
            .all(|line| line.writing_mode() == WritingMode::VerticalRl)
    );
    Ok(())
}
```

## Paragraph styles

`LayoutOptions` sets defaults for the entire document.
Use `with_first_line_indent` to indent the first line.
Use `with_widow` and `with_tab_stops` for the widow policy and tab stops.
`ParagraphStyle` overrides the defaults for each paragraph inside the range.
You can also change the line length, alignment, and composition policy by paragraph.

```rust no_run
use jlreq::{
    Alignment, DocumentBuilder, FontLibrary, FontSize, LayoutOptions, LineExtent, ParagraphStyle,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("pass a font file, e.g. NotoSansJP-Regular.otf")?;

    let text = "見出し\n本文の段落です。";
    let mut document = DocumentBuilder::new(text);
    document.paragraph_style(
        0..9,
        ParagraphStyle::new().with_alignment(Alignment::Center),
    )?;
    document.paragraph_style(
        10..text.len(),
        ParagraphStyle::new().with_first_line_indent(16.0)?,
    )?;

    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;
    let options = LayoutOptions::new(LineExtent::try_new(320.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout_document(&document.build()?, &fonts, options)?;
    assert!(layout.lines().first().is_some_and(|line| {
        line.is_first_in_paragraph()
    }));
    Ok(())
}
```

## Editing geometry

Pass the affinity from `hit_test` to `caret_rect` to keep the selected visual edge.
The edge matters at line wraps, paragraph breaks, and bidirectional boundaries.
Use `next_visual_caret` to move in visual order and `caret_next_line` to move between lines.

The layout exposes grapheme, word, and sentence boundaries.
`word_range_at` uses a dictionary for Japanese word boundaries.
`GlyphPlacement::construct` identifies the enclosing structure.
Use `selection_rects_filled` to highlight a selection through the end of a line.

```rust no_run
use jlreq::{FontLibrary, FontSize, LayoutOptions, LineExtent, Point};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("pass a font file, e.g. NotoSansJP-Regular.otf")?;

    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;
    let options = LayoutOptions::new(LineExtent::try_new(160.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout(
        "日本語 abc العربية",
        &fonts,
        options,
    )?;

    let hit = layout.hit_test(Point::try_new(24.0, 12.0)?);
    if let Some(caret) = layout.caret_rect(hit.byte_offset(), hit.affinity()) {
        let _physical_caret = (caret.x(), caret.y(), caret.width(), caret.height());
    }
    let _word = layout.word_range_at(hit.byte_offset());
    let _next = layout.next_visual_caret(hit.byte_offset(), hit.affinity());
    let _visual_runs = layout.selection_rects(0.."日本語".len());
    Ok(())
}
```

## Diagnostics

`TextLayout::diagnostics` reports recoverable conditions in a complete layout.
`Diagnostic::severity` returns the `Severity` of each condition.
`Diagnostic::message` explains the warning.
Invalid input and exhausted limits return `LayoutError` without a partial result.
For `LayoutError::CoreComposition`, `message()` explains the failure.
Follow `std::error::Error::source` to the original `ComposeError`.
`font.missing-glyph` reports a grapheme that no registered face covers.
`font.unknown-family` reports a family that no registered face declares.

```rust no_run
use jlreq::{FontLibrary, FontSize, LayoutOptions, LineExtent};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let font_path = std::env::args()
        .nth(1)
        .ok_or("pass a font file, e.g. NotoSansJP-Regular.otf")?;

    let mut fonts = FontLibrary::new();
    fonts.register_font(std::fs::read(font_path)?)?;
    let options = LayoutOptions::new(LineExtent::try_new(240.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout("missing: \u{10ffff}", &fonts, options)?;
    for diagnostic in layout.diagnostics() {
        eprintln!(
            "{} {:?} {:?}: {}",
            diagnostic.code(),
            diagnostic.severity(),
            diagnostic.range(),
            diagnostic.message(),
        );
    }
    Ok(())
}
```

## System fonts

The `system-fonts` feature uses Fontique to find fonts on your operating system.
Explicit font bytes give repeatable results across supported operating systems.
Changes to the system font collection can affect font selection.

For each variation tag, the engine starts with the global value.
It applies the default from the system and then the value for the span.
The last value wins.

## License

Choose `MIT` or `Apache-2.0`.

See the [project contacts](https://github.com/34dipity/jlreq#contact) for bug reports, feature requests, and private inquiries.
