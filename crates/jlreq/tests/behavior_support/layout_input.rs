// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Input text and layout settings used by the harness and the behavior lock.

use jlreq::{
    BaseDirection, FontSize, LayoutError, LayoutOptions, LineExtent, ResourceLimits, WritingMode,
};

const MAX_TEXT_BYTES: usize = 16 * 1024;

pub(crate) fn split(data: &[u8]) -> (&[u8], String) {
    let controls = data.get(..8).unwrap_or(data);
    let body = data.get(controls.len()..).unwrap_or_default();
    let bytes = body
        .get(..body.len().min(MAX_TEXT_BYTES))
        .unwrap_or_default();
    (controls, super::byte_text(bytes))
}

pub(crate) fn options(controls: &[u8], text_length: usize) -> Result<LayoutOptions, LayoutError> {
    let byte = |index: usize| controls.get(index).copied().unwrap_or_default();
    let line_extent = match byte(0) % 5 {
        0 => f32::NAN,
        1 => f32::INFINITY,
        2 => 0.0,
        3 => 1.0,
        _ => f32::from(byte(1)).mul_add(8.0, 16.0),
    };
    let font_size = match byte(2) % 4 {
        0 => f32::NEG_INFINITY,
        1 => 0.0,
        2 => 1.0,
        _ => f32::from(byte(3)).mul_add(0.25, 4.0),
    };
    let line_extent = LineExtent::try_new(line_extent)?;
    let font_size = FontSize::try_new(font_size)?;
    Ok(LayoutOptions::new(line_extent, font_size)
        .with_writing_mode(if byte(4) & 1 == 0 {
            WritingMode::HorizontalTb
        } else {
            WritingMode::VerticalRl
        })
        .with_base_direction(match byte(5) % 3 {
            0 => BaseDirection::Auto,
            1 => BaseDirection::LeftToRight,
            _ => BaseDirection::RightToLeft,
        })
        .with_limits(
            ResourceLimits::default()
                .with_max_input_bytes(text_length.max(MAX_TEXT_BYTES))
                .with_max_fonts(4)
                .with_max_font_bytes(2 * 1024 * 1024)
                .with_max_paragraphs(512)
                .with_max_runs(16 * 1024)
                .with_max_glyphs(64 * 1024)
                .with_max_constructs(512)
                .with_max_core_operations(250_000),
        ))
}

#[test]
fn the_text_limit_starts_after_the_control_bytes() {
    let data = vec![b'x'; 8 + MAX_TEXT_BYTES + 1];
    let (header, text) = split(&data);
    assert_eq!(header, b"xxxxxxxx");
    assert_eq!(text.len(), MAX_TEXT_BYTES);
}
