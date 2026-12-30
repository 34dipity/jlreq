// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Paragraph input, search limits and trace size shared by the harness and the behavior lock.

use jlreq_core::{CompositionLimits, Style};

pub(crate) const MAX_TRACED_CLUSTERS: usize = 24;

/// Read from the start again when the index reaches the end of the input.
pub(crate) fn byte(data: &[u8], index: usize) -> u8 {
    data.get(index.checked_rem(data.len()).unwrap_or(0))
        .copied()
        .unwrap_or(0)
}

pub(crate) fn style(data: &[u8]) -> Style {
    match byte(data, 14) % 5 {
        0 => Style::jlreq_2020(),
        1 => Style::book_2020(),
        2 => Style::magazine_2020(),
        3 => Style::newspaper_2020(),
        _ => Style::jis_reading_2020(),
    }
}

pub(crate) fn limits(data: &[u8]) -> CompositionLimits {
    if byte(data, 12) & 1 == 0 {
        CompositionLimits::default()
    } else {
        CompositionLimits::default().with_max_search_transitions(usize::from(byte(data, 13)))
    }
}

#[test]
fn the_controls_repeat_from_the_first_byte() {
    let data = [1, 42, 3];
    assert_eq!(byte(&[], usize::MAX), 0);
    assert_eq!(byte(&data, usize::MAX), data[usize::MAX % 3]);
    assert_eq!(limits(&data).max_search_transitions(), 42);
    assert_eq!(limits(&[2]), CompositionLimits::default());
    assert_eq!(style(&data), Style::newspaper_2020());
}
