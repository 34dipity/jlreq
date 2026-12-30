// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Paragraph input, search limits and trace size shared by the harness and the behavior lock.

#[cfg(test)]
use jlreq_core::{
    Alignment, Break, Paragraph, ParagraphBuilder, TabAlignment, TabStop, Widow, WritingMode,
};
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

fn character_ranges(text: &str) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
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

const fn composition_advance(selector: u8) -> i32 {
    match selector % 5 {
        0 => 0,
        1 => 1,
        2 => 500,
        3 => 1_000,
        _ => i32::MAX,
    }
}

pub(crate) fn shaped(data: &[u8]) -> Result<(ShapedText, usize), InputError> {
    let repeated = (0..=byte(data, 1) % 64).len();
    let source = match byte(data, 0) % 4 {
        0 => "日本Latin、組版。".repeat(repeated),
        1 => "12\t34".to_owned(),
        2 => super::byte_text(data),
        _ => "零幅病的入力".repeat(repeated),
    };
    let advance = composition_advance(byte(data, 2));
    let clusters: Vec<Cluster> = character_ranges(&source)
        .map(|range| Cluster::new(range, jlreq_core::InlineExtent::from_units(advance)))
        .collect();
    let base_end = clusters.first().map_or(0, |cluster| cluster.range().end);
    let text = ShapedText::new(
        source,
        Size::square(match byte(data, 3) % 3 {
            0 => 1,
            1 => 1_000,
            _ => i32::MAX,
        })?,
        if byte(data, 4) & 1 == 0 {
            Frame::FullEm
        } else {
            Frame::Proportional
        },
        clusters,
    )?;
    Ok((text, base_end))
}

#[cfg(test)]
fn breaks(source: &str, data: &[u8]) -> Vec<Break> {
    if byte(data, 5) & 1 != 0 {
        return Vec::new();
    }
    source
        .char_indices()
        .skip(1)
        .map(|(offset, _)| {
            if byte(data, offset).is_multiple_of(17) {
                Break::mandatory(offset)
            } else if byte(data, offset) & 1 == 0 {
                Break::allowed(offset)
            } else {
                Break::discretionary(offset)
            }
        })
        .collect()
}

#[cfg(test)]
fn tab(source: &str) -> Result<Option<TabStop>, InputError> {
    source
        .contains('\t')
        .then(|| {
            TabStop::new(
                jlreq_core::InlineExtent::from_units(2_000),
                TabAlignment::Character('.'),
            )
        })
        .transpose()
}

#[cfg(test)]
pub(crate) fn paragraph(
    data: &[u8],
    text: ShapedText,
    constructs: Option<Construct>,
) -> Result<ParagraphBuilder, InputError> {
    let source = text.source();
    let breaks = breaks(source, data);
    let tabs = tab(source)?;
    Ok(Paragraph::builder(
        text,
        jlreq_core::InlineExtent::from_units(match byte(data, 7) % 4 {
            0 => 1,
            1 => 1_000,
            2 => 20_000,
            _ => i32::MAX,
        }),
    )
    .breaks(breaks)
    .constructs(constructs)
    .tab_stops(tabs)
    .first_line_indent(jlreq_core::InlineExtent::from_units(
        if byte(data, 8) & 1 == 0 { 0 } else { i32::MAX },
    ))
    .alignment(match byte(data, 9) % 4 {
        0 => Alignment::Start,
        1 => Alignment::Center,
        2 => Alignment::End,
        _ => Alignment::Justify,
    })
    .widow(Widow::MinimumClusters(u16::from(byte(data, 10))))
    .writing_mode(if byte(data, 11) & 1 == 0 {
        WritingMode::HorizontalTb
    } else {
        WritingMode::VerticalRl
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

#[test]
fn the_first_cluster_keeps_its_byte_range_and_maximum_advance() {
    let (text, end) = shaped(&[0, 0, 4, 2, 1]).expect("valid text");
    assert_eq!(end, "日".len());
    assert_eq!(text.clusters()[0].advance().units(), i32::MAX);
    assert_eq!(text.frame(), Frame::Proportional);
    let (bytes, escaped_end) = shaped(&[2, 255]).expect("invalid UTF-8 is escaped");
    assert_eq!((bytes.source(), escaped_end), ("\u{10ffff}02ff", 4));
}

#[test]
fn breaks_follow_byte_offsets_and_a_tab_uses_the_character_stop() {
    let data = [0, 0, 0, 17, 2, 0, 3];
    let source = "木a\tbx";
    assert_eq!(
        breaks(source, &data),
        [
            Break::mandatory(3),
            Break::allowed(4),
            Break::mandatory(5),
            Break::discretionary(6)
        ]
    );
    assert_eq!(breaks(source, &[1]), []);
    let stop = tab(source).expect("valid stop").expect("tab");
    assert_eq!(stop.position().units(), 2_000);
    assert_eq!(stop.alignment(), TabAlignment::Character('.'));
    assert_eq!(tab("木").expect("no tab"), None);
}

#[test]
fn the_paragraph_preserves_the_frame_and_line_choices() {
    let data = [2, 0, 3, 1, 1, 0, 0, 2, 0, 1, 2, 1];
    let (text, _) = shaped(&data).expect("valid text");
    let plan = paragraph(&data, text, None)
        .expect("valid options")
        .build()
        .expect("valid paragraph");
    assert_eq!(plan.text().frame(), Frame::Proportional);
    assert_eq!(plan.line_extent().units(), 20_000);
    assert_eq!(plan.writing_mode(), WritingMode::VerticalRl);
    assert_eq!(plan.alignment(), Alignment::Center);
    assert_eq!(plan.widow(), Widow::MinimumClusters(2));
}
