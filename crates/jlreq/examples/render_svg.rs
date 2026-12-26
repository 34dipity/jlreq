// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Draw a layout, so the coordinate contract can be checked by looking at it.
//!
//! Usage: `cargo run -p jlreq --example render_svg -- <font.otf> [out.svg]`
//!
//! Every rectangle is a cell the layout reported and every glyph is placed at the point [`baseline_origin`] derives, so a wrong reading of the contract is visible rather than merely arguable: the text would sit off its own cells.
//!
//! Each line is drawn twice.
//! The solid box is the line's **composed box** — its origin plus the extents it reports — which is the claim, and the dashed one,
//! drawn only when it differs, is [`jlreq::TextLine::bounds`], the union of every cell in the line.
//! Drawing only the union would hide the very thing this file exists to show: a union contains every cell by construction, so a cell that left its line would still look enclosed.
//! Ruby stands outside the solid box on purpose; a body cell outside it is a defect, and `jlreq::verify` names it.

mod arguments;

use std::error::Error;
use std::fmt::{self, Write as _};

use jlreq::{
    DocumentBuilder, FontLibrary, FontMetrics, FontResource, FontSize, GlyphPlacement,
    GlyphTransform, LayoutOptions, LineExtent, Point, TextLayout, WritingMode,
};

const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";

#[derive(Debug)]
enum SvgError {
    Format(fmt::Error),
    InvalidCoordinate,
}

impl From<fmt::Error> for SvgError {
    fn from(error: fmt::Error) -> Self {
        Self::Format(error)
    }
}

impl fmt::Display for SvgError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(error) => error.fmt(output),
            Self::InvalidCoordinate => {
                output.write_str("SVG line coordinate exceeds the fixed-point range")
            },
        }
    }
}

impl Error for SvgError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Format(error) => Some(error),
            Self::InvalidCoordinate => None,
        }
    }
}

/// The annotation stream of each construct this example adds, by ordinal.
///
/// An annotation glyph's `source_range` indexes its construct's own stream rather than the paragraph, so nothing but the writer of the document can turn one back into characters.
/// Only the ruby has a stream; a tate-chu-yoko run and a warichu are body text set differently.
const ANNOTATIONS: [&str; 3] = ["にほんご", "", ""];

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = arguments::read();
    let path = arguments.next().ok_or("pass a TTF, OTF, or TTC path")?;
    let out = arguments.next().unwrap_or_else(|| "layout.svg".to_owned());

    let face = std::fs::read(&path)?;
    let mut fonts = FontLibrary::new();
    fonts.register_font(face.clone())?;

    let text = "日本語組版の座標系\n漢字と12と割注。";
    let mut document = DocumentBuilder::new(text);
    document.group_ruby(0..9, ANNOTATIONS[0])?;
    document.tate_chu_yoko(37..39)?;
    document.warichu(42..48)?;
    let document = document.build()?;

    let options = LayoutOptions::new(LineExtent::try_new(180.0)?, FontSize::try_new(24.0)?)
        .with_line_gap(8.0)?;
    let horizontal = jlreq::layout_document(&document, &fonts, options.clone())?;
    let vertical = jlreq::layout_document(
        &document,
        &fonts,
        options.clone().with_writing_mode(WritingMode::VerticalRl),
    )?;

    let condensed = jlreq::layout_document(
        &document,
        &fonts,
        options.with_ruby_scale(jlreq::RubyScale::THIRD),
    )?;

    let mut svg = String::new();
    writeln!(
        svg,
        "<svg xmlns=\"{SVG_NAMESPACE}\" width=\"760\" height=\"560\" \
         viewBox=\"0 0 760 560\">"
    )?;
    writeln!(
        svg,
        "<rect width=\"100%\" height=\"100%\" fill=\"#fbfbf8\"/>"
    )?;

    writeln!(
        svg,
        "<style>@font-face{{font-family:jlreq-fixture;src:url(data:font/otf;base64,{});}}\
         text{{font-family:jlreq-fixture,sans-serif}}</style>",
        base64(&face)?
    )?;

    draw(
        &mut svg,
        &horizontal,
        Point::try_new(60.0, 70.0)?,
        "horizontal-tb",
    )?;
    draw(
        &mut svg,
        &vertical,
        Point::try_new(700.0, 70.0)?,
        "vertical-rl",
    )?;
    draw(
        &mut svg,
        &condensed,
        Point::try_new(60.0, 340.0)?,
        "horizontal-tb, RubyScale::THIRD (三分ルビ)",
    )?;

    writeln!(svg, "</svg>")?;
    #[expect(
        clippy::disallowed_methods,
        reason = "The SVG example writes the drawing to its selected output path."
    )]
    std::fs::write(&out, svg)?;
    println!("wrote {out}");
    Ok(())
}

/// The box a line claims: its origin plus the extents it reports, in 26.6.
///
/// Not [`jlreq::TextLine::bounds`], which unions in every cell it is asked about and so can never show one leaving.
fn composed_box(line: &jlreq::TextLine) -> Result<(i32, i32, i32, i32), SvgError> {
    let (x, y) = (line.origin().x_26_6(), line.origin().y_26_6());
    let (inline, block) = (
        line.inline_extent_fixed().units(),
        line.block_extent_fixed().units(),
    );
    if line.writing_mode() == WritingMode::VerticalRl {
        Ok((
            x.checked_sub(block).ok_or(SvgError::InvalidCoordinate)?,
            y,
            block,
            inline,
        ))
    } else {
        Ok((x, y, inline, block))
    }
}

/// 26.6 fixed point as the number an SVG attribute takes.
fn fixed(value: i32) -> f64 {
    f64::from(value) / 64.0
}

/// Translate one layout's own coordinates onto the page and draw every cell, then the text itself at the point the drawing contract names.
fn draw(svg: &mut String, layout: &TextLayout, origin: Point, label: &str) -> Result<(), SvgError> {
    let (origin_x, origin_y) = (origin.x(), origin.y());
    writeln!(svg, "<g transform=\"translate({origin_x},{origin_y})\">")?;
    writeln!(
        svg,
        "<text x=\"0\" y=\"-16\" font-size=\"13\" fill=\"#777\" \
         font-family=\"sans-serif\">{label}</text>"
    )?;

    for line in layout.lines() {
        let claimed = composed_box(line)?;
        writeln!(
            svg,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" \
             stroke=\"#7fa8d0\" stroke-width=\"1\"/>",
            fixed(claimed.0),
            fixed(claimed.1),
            fixed(claimed.2),
            fixed(claimed.3)
        )?;
        let bounds = line.bounds().as_26_6();
        if bounds != claimed {
            writeln!(
                svg,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" \
                 stroke=\"#b9b9c8\" stroke-width=\"0.7\" stroke-dasharray=\"3 2\"/>",
                fixed(bounds.0),
                fixed(bounds.1),
                fixed(bounds.2),
                fixed(bounds.3)
            )?;
        }
    }

    for glyph in layout.glyphs() {
        let cell = glyph.cell_bounds();
        writeln!(
            svg,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{}\" \
             stroke-width=\"0.6\"/>",
            cell.x(),
            cell.y(),
            cell.width(),
            cell.height(),
            if glyph.annotation().is_some() {
                "#d09090"
            } else {
                "#8fbf8f"
            }
        )?;
    }

    draw_text(svg, layout)?;
    writeln!(svg, "</g>")?;
    Ok(())
}

fn draw_text(svg: &mut String, layout: &TextLayout) -> Result<(), SvgError> {
    for line in layout.lines() {
        for glyph in line.glyphs() {
            let Some(text) = glyph_text(layout, glyph) else {
                continue;
            };
            let (x, y) = text_origin(layout, glyph);

            let mut operations = Vec::new();
            if glyph.transform() == GlyphTransform::RotateClockwise {
                operations.push(format!("rotate(90 {x} {y})"));
            }

            if let Some(factor) = condensation(glyph) {
                let scale = narrowing(glyph.writing_mode(), factor);
                operations.push(format!(
                    "translate({x} {y}) scale({scale}) translate({} {})",
                    -x, -y
                ));
            }
            let transform = if operations.is_empty() {
                String::new()
            } else {
                format!(" transform=\"{}\"", operations.join(" "))
            };
            writeln!(
                svg,
                "<text x=\"{x}\" y=\"{y}\" font-size=\"{}\" fill=\"#1a1a1a\"{transform}>{}</text>",
                glyph.font_size(),
                escape(text)
            )?;
            writeln!(
                svg,
                "<circle cx=\"{x}\" cy=\"{y}\" r=\"1.3\" fill=\"#c04040\"/>"
            )?;
        }
    }

    Ok(())
}

/// Where to put the glyph so that it lands on its own cell.
///
/// [`GlyphPlacement::origin`] is the cell's inline-start, block-end corner — not the font's baseline.
/// For horizontal text the baseline is one em-relative descent away from that corner, and `FontMetrics::descent` is negative, which is exactly the correction.
/// For vertical text the cell is what an upright glyph is centered in, so the example places it from the cell and says so rather than pretending a horizontal baseline is meaningful there.
fn text_origin(layout: &TextLayout, glyph: &GlyphPlacement) -> (f32, f32) {
    let cell = glyph.cell_bounds();
    let descent = layout
        .font(glyph.font_id())
        .and_then(FontResource::metrics)
        .map_or(0.0, FontMetrics::descent);
    let offset = descent * glyph.font_size();
    (cell.x(), cell.y() + cell.height() + offset)
}

fn glyph_text<'a>(layout: &'a TextLayout, glyph: &GlyphPlacement) -> Option<&'a str> {
    let Some(annotation) = glyph.annotation() else {
        return layout.source().get(glyph.source_range());
    };

    ANNOTATIONS
        .get(annotation.construct())
        .and_then(|stream: &&str| stream.get(annotation.range()))
}

/// Minimal RFC 4648 encoder, so the example keeps the workspace's no-extra-dependency rule.
fn base64(bytes: &[u8]) -> std::io::Result<String> {
    const BYTES_PER_GROUP: usize = 3;
    const SHIFTS: [usize; 4] = [18, 12, 6, 0];
    const ALPHABET_LEN: usize = 64;
    const ALPHABET: &[u8; ALPHABET_LEN] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    const FIRST_OCTET_SHIFT: usize = 16;
    const SECOND_OCTET_SHIFT: usize = 8;
    const SYMBOL_MASK: usize = 0x3f;
    let mut out = String::with_capacity(
        bytes
            .len()
            .div_ceil(BYTES_PER_GROUP)
            .checked_mul(SHIFTS.len())
            .ok_or_else(|| std::io::Error::other("encoded font exceeds the address space"))?,
    );
    for chunk in bytes.chunks(BYTES_PER_GROUP) {
        let mut block = [0_u8; BYTES_PER_GROUP];
        for (slot, &byte) in block.iter_mut().zip(chunk) {
            *slot = byte;
        }
        let [first, second, third] = block;
        let packed = (usize::from(first) << FIRST_OCTET_SHIFT)
            | (usize::from(second) << SECOND_OCTET_SHIFT)
            | usize::from(third);
        for (index, shift) in SHIFTS.into_iter().enumerate() {
            if index <= chunk.len() {
                let value = (packed >> shift) & SYMBOL_MASK;
                let symbol = ALPHABET
                    .get(value)
                    .ok_or_else(|| std::io::Error::other("invalid Base64 symbol"))?;
                out.push(char::from(*symbol));
            } else {
                out.push('=');
            }
        }
    }
    Ok(out)
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// How far the inline axis is narrowed, where it is narrowed at all.
///
/// `None` for a square size, which is every glyph unless the caller declared a [`jlreq::RubyScale`] that is not `HALF`.
/// `docs/design/geometry.md` states the ratio; this is that sentence, executed.
fn condensation(glyph: &GlyphPlacement) -> Option<f32> {
    let block = glyph.font_size_fixed().units();
    let inline = glyph.inline_size_fixed().units();
    if inline == block || block <= 0 {
        return None;
    }
    Some(glyph.inline_size() / glyph.font_size())
}

/// The two factors of an SVG `scale` that narrows a glyph along its line.
fn narrowing(mode: WritingMode, factor: f32) -> String {
    match mode {
        WritingMode::HorizontalTb => format!("{factor} 1"),
        WritingMode::VerticalRl => format!("1 {factor}"),
    }
}

#[test]
fn a_condensed_glyph_narrows_along_its_line() {
    let scales = WritingMode::ALL.map(|mode| narrowing(mode, 0.5));
    assert_eq!(scales, ["0.5 1", "1 0.5"]);
}
