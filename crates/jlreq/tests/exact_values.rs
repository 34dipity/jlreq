// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Each length of a result has an exact form with the suffix `_26_6`.

use std::sync::Arc;

use jlreq::{
    DocumentBuilder, Flow, FontLibrary, FontSize, LayoutError, LayoutOptions, LineExtent,
    RegionPlan, RubyKind, RubyOptions, TextLayout,
};

/// A line that holds a ruby and a comma, and its division into one region.
fn divided_line() -> Result<(TextLayout, Flow), LayoutError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    let mut builder = DocumentBuilder::new("日、本");
    builder.ruby(0..3, "に", RubyOptions::new(RubyKind::Mono))?;
    let options = LayoutOptions::new(LineExtent::try_new(64.0)?, FontSize::try_new(16.0)?);
    let layout = jlreq::layout_document(&builder.build()?, &fonts, options)?;
    let flow = layout.flow(&RegionPlan::builder(64.0)?.build()?)?;
    Ok((layout, flow))
}

/// Compare each exact value with its `f32` form, which counts units of 64.
fn assert_exact(values: &[(i32, f32)]) {
    for (exact, value) in values {
        assert_eq!(
            f64::from(*exact).to_bits(),
            (f64::from(*value) * 64.0).to_bits()
        );
    }
}

/// How often a source defines one of these accessors.
fn definitions(source: &str, names: &[&str]) -> usize {
    names.iter().map(|name| source.matches(name).count()).sum()
}

#[test]
fn a_result_has_one_name_for_each_value() {
    let names = ["_fixed(&self)", "fn as_26_6(", "fn amount_f32("];
    let sources = [
        include_str!("../src/result.rs"),
        include_str!("../src/flow.rs"),
    ];
    assert_eq!(sources.map(|source| definitions(source, &names)), [0; 2]);
}

#[test]
fn an_exact_value_is_its_f32_form_times_64() {
    let (layout, flow) = divided_line().expect("the text fits the extent");
    assert!(layout.glyphs().any(|glyph| glyph.annotation().is_some()));
    let region = &flow.regions()[0];
    let line = &layout.lines()[0];
    let trim = &line.trims()[0];
    let bounds = line.bounds();
    assert_exact(&[
        (bounds.x_26_6(), bounds.x()),
        (bounds.y_26_6(), bounds.y()),
        (bounds.width_26_6(), bounds.width()),
        (bounds.height_26_6(), bounds.height()),
        (line.inline_extent_26_6().units(), line.inline_extent()),
        (line.block_extent_26_6().units(), line.block_extent()),
        (trim.amount_26_6(), trim.amount()),
        (region.block_extent_26_6().units(), region.block_extent()),
        (region.offered_26_6().units(), region.offered()),
    ]);
    for glyph in line.glyphs() {
        let (origin, advance, offset) = (glyph.origin(), glyph.advance(), glyph.offset());
        assert_exact(&[
            (origin.x_26_6(), origin.x()),
            (origin.y_26_6(), origin.y()),
            (advance.x_26_6(), advance.x()),
            (advance.y_26_6(), advance.y()),
            (offset.x_26_6(), offset.x()),
            (offset.y_26_6(), offset.y()),
            (glyph.font_size_26_6().units(), glyph.font_size()),
            (glyph.inline_size_26_6().units(), glyph.inline_size()),
        ]);
    }
}
