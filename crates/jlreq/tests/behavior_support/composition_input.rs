// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Paragraph input, search limits and trace size shared by the harness and the behavior lock.

use jlreq_core::{
    Cluster, CompositionLimits, Construct, Frame, InputError, Ruby, RubyKind, RubyRun, ShapedText,
    Size, Style,
};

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

pub(crate) fn character_ranges(text: &str) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    let mut characters = text.char_indices();
    std::iter::from_fn(move || {
        let (start, _) = characters.next()?;
        Some(start..characters.offset())
    })
}

/// Use one 500-unit cluster per character of the annotation.
fn annotation(source: &str) -> Result<ShapedText, InputError> {
    let clusters = character_ranges(source)
        .map(|range| Cluster::new(range, jlreq_core::InlineExtent::from_units(500)));
    ShapedText::new(source, Size::square(500)?, Frame::FullEm, clusters)
}

/// A structured sample places one construct on the first cluster.
pub(crate) fn structure(data: &[u8], base_end: usize) -> Result<Option<Construct>, InputError> {
    if byte(data, 5) & 1 == 0 {
        return Ok(None);
    }
    let selector = byte(data, 6);
    let range = 0..base_end;
    Ok(Some(match selector % 9 {
        0 => {
            let reading = annotation("かな")?;
            let run = RubyRun::new(range.clone(), 0..reading.source().len());
            Construct::ruby(Ruby::new(RubyKind::Group, range, reading, [run])?)
        },
        1 => Construct::tate_chu_yoko(range),
        2 => Construct::emphasis_dots(range, '・'),
        3 => Construct::warichu(range),
        4 => Construct::furiwake(range, 1, jlreq_core::BlockExtent::zero()),
        5 => Construct::jidori(range, 2),
        6 => Construct::reference_mark(range, annotation("※")?),
        7 => Construct::script(range, annotation("注")?),
        _ => Construct::formula(range),
    }))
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

#[test]
fn the_selector_places_one_construct_on_the_first_cluster() {
    assert_eq!(structure(&[0], 3).expect("no construct"), None);
    for (selector, kind) in [(0, "ruby"), (5, "jidori"), (8, "formula"), (9, "ruby")] {
        let data = [0, 0, 0, 0, 0, 1, selector];
        let chosen = structure(&data, 3)
            .expect("valid annotation")
            .expect("enabled");
        assert_eq!(chosen.kind(), kind);
        assert_eq!(chosen.range(), 0..3);
    }
}
