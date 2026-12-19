// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::{vec, vec::Vec};
use core::ops::Range;

use super::{mapped_text, text};
use crate::axis::{BlockExtent, InlineExtent};
use crate::construct::{Construct, Ruby, RubyKind, RubyRun};
use crate::model::{Cluster, Frame, WritingMode};
use crate::paragraph::{Alignment, Paragraph, TabAlignment, TabStop};
use crate::style::Style;

const SOURCE: &str = "あ\tb cうえX";
const TAB_TARGET: InlineExtent = InlineExtent::from_units(4_000);
const LINE_MEASURE: InlineExtent = InlineExtent::from_units(8_000);
const SHAPED_WORD_SPACE: InlineExtent = InlineExtent::from_units(200);
const SHAPED_TAB: InlineExtent = InlineExtent::from_units(123);
const SUBLINE_COUNT: u16 = 2;
const MIXED_SOURCE: &str = "あい\tうえ\tかきX";
const MIXED_LINE_MEASURE: InlineExtent = InlineExtent::from_units(9_000);
const END_TAB_TARGET: InlineExtent = InlineExtent::from_units(7_000);
const CHARACTER_SOURCE: &str = "あい\tうえ\tかきくX";
const CHARACTER_LINE_MEASURE: InlineExtent = InlineExtent::from_units(11_000);
const CHARACTER_TAB_TARGET: InlineExtent = InlineExtent::from_units(8_000);
const MISSING_MARKER_SOURCE: &str = "あい\tうえ\tかX";
const MISSING_MARKER_EXTENT: InlineExtent = InlineExtent::from_units(8_000);
const EXPANDED_MIDDLE_FOLLOWER: InlineExtent = InlineExtent::from_units(6_000);
const PARALLEL_MARKER_SOURCE: &str = "あい\tうえ\tかきくけX";
const PARALLEL_MARKER_MEASURE: InlineExtent = InlineExtent::from_units(12_000);
const EXPANDED_PARALLEL_FOLLOWER: InlineExtent = InlineExtent::from_units(9_500);
const CENTER_SOURCE: &str = "あ\tいうえ\tおかX";
const CENTER_LINE_MEASURE: InlineExtent = InlineExtent::from_units(10_000);
const CENTER_TAB_TARGET: InlineExtent = InlineExtent::from_units(8_000);
const ODD_FIELD_TERMINAL_ADVANCE: InlineExtent = InlineExtent::from_units(1_001);
const PINNED_CENTER_FIELD_ORIGIN: InlineExtent = InlineExtent::from_units(6_001);
const CENTER_FLOOR_MEASURE: InlineExtent = InlineExtent::from_units(10_500);
const CENTER_FLOOR_ORIGIN: InlineExtent = InlineExtent::from_units(6_000);
const CENTER_FLOOR_OBSERVATION: InlineExtent = InlineExtent::from_units(8_250);
const PREFIX_CENTER_SOURCE: &str = "あ\tいうえ\tおX";
const PREFIX_CENTER_MEASURE: InlineExtent = InlineExtent::from_units(8_999);
const PREFIX_CENTER_SPACING: i64 = 1_999;
const PREFIX_CENTER_ORIGIN: InlineExtent = InlineExtent::from_units(7_999);
const PREFIX_CENTER_OBSERVATION: InlineExtent = InlineExtent::from_units(8_499);
const PREFIX_CENTER_SELECTOR_EDGE: InlineExtent = InlineExtent::from_units(9_000);
const NATURAL_SINGLE_CENTER_ORIGIN: InlineExtent = InlineExtent::from_units(7_500);
const NATURAL_SINGLE_CENTER_END: InlineExtent = InlineExtent::from_units(8_500);
const PREFIX_CENTER_NO_CAPACITY_SOURCE: &str = "あ\tい\tおX";
const PREFIX_CENTER_END_SOURCE: &str = "あ\tいう\tおX";
const PREFIX_CENTER_FLOOR_SOURCE: &str = "あ\tいうえかきく\tおX";
const PREFIX_CENTER_FLOOR_MIDPOINT: InlineExtent = InlineExtent::from_units(4_499);
const BOUNDED_CENTER_SOURCE: &str = "あ\tいうえ\t（ ）X";
const BOUNDED_CENTER_MEASURE: InlineExtent = InlineExtent::from_units(9_499);
const BOUNDED_CENTER_ORIGIN: InlineExtent = InlineExtent::from_units(7_499);
const BOUNDED_CENTER_OBSERVATION: InlineExtent = InlineExtent::from_units(8_499);
const BOUNDED_WORD_SPACE_CAPACITY: i32 = 300;
const THREE_TAB_SOURCE: &str = "あ\tいう\tえおか\tきX";
const THREE_TAB_MIDDLE: InlineExtent = InlineExtent::from_units(7_000);
const THREE_TAB_CENTER: InlineExtent = InlineExtent::from_units(13_000);
const THREE_TAB_MEASURE: InlineExtent = InlineExtent::from_units(13_999);
const THREE_TAB_FIELD_ORIGIN: InlineExtent = InlineExtent::from_units(12_999);
const THREE_TAB_FIRST_FIELD_LAST: InlineExtent = InlineExtent::from_units(5_000);

#[derive(Clone, Copy)]
enum LeadingAnchor {
    Start,
    Character(char),
    End(char, InlineExtent),
    Center(FieldCenter),
}

impl LeadingAnchor {
    const fn alignment(self) -> TabAlignment {
        match self {
            Self::Start => TabAlignment::Start,
            Self::Character(character) => TabAlignment::Character(character),
            Self::End(_, _) => TabAlignment::End,
            Self::Center(_) => TabAlignment::Center,
        }
    }
}

#[derive(Clone, Copy)]
struct FieldCenter {
    first: char,
    last: char,
    target: InlineExtent,
}

#[derive(Clone, Copy)]
struct TabExpansionCase {
    source: &'static str,
    measure: InlineExtent,
    expected: InlineExtent,
    leading: LeadingAnchor,
    marker: Option<(char, InlineExtent)>,
    follower: Option<(char, InlineExtent)>,
    center: Option<FieldCenter>,
    terminal_advance: Option<InlineExtent>,
}

#[derive(Clone, Copy)]
struct TabExpansionRun {
    mode: WritingMode,
    joint: bool,
}

const CONSUMED_EXPANSION_CASE: TabExpansionCase = TabExpansionCase {
    source: SOURCE,
    measure: LINE_MEASURE,
    expected: LINE_MEASURE,
    leading: LeadingAnchor::Start,
    marker: None,
    follower: None,
    center: None,
    terminal_advance: None,
};

const MIXED_EXPANSION_CASE: TabExpansionCase = TabExpansionCase {
    source: MIXED_SOURCE,
    measure: MIXED_LINE_MEASURE,
    expected: MIXED_LINE_MEASURE,
    leading: LeadingAnchor::Start,
    marker: None,
    follower: None,
    center: None,
    terminal_advance: None,
};

const CHARACTER_EXPANSION_CASE: TabExpansionCase = TabExpansionCase {
    source: CHARACTER_SOURCE,
    measure: CHARACTER_LINE_MEASURE,
    expected: CHARACTER_LINE_MEASURE,
    leading: LeadingAnchor::Start,
    marker: Some(('き', CHARACTER_TAB_TARGET)),
    follower: None,
    center: None,
    terminal_advance: None,
};

const ZERO_MARKER_CASE: TabExpansionCase = TabExpansionCase {
    source: MIXED_SOURCE,
    measure: CHARACTER_LINE_MEASURE,
    expected: CHARACTER_LINE_MEASURE,
    leading: LeadingAnchor::Start,
    marker: Some(('か', CHARACTER_TAB_TARGET)),
    follower: None,
    center: None,
    terminal_advance: None,
};

const MISSING_MARKER_CASE: TabExpansionCase = TabExpansionCase {
    source: MISSING_MARKER_SOURCE,
    measure: MIXED_LINE_MEASURE,
    expected: MISSING_MARKER_EXTENT,
    leading: LeadingAnchor::Start,
    marker: None,
    follower: Some(('え', EXPANDED_MIDDLE_FOLLOWER)),
    center: None,
    terminal_advance: None,
};

const PARALLEL_MARKER_CASE: TabExpansionCase = TabExpansionCase {
    source: PARALLEL_MARKER_SOURCE,
    measure: PARALLEL_MARKER_MEASURE,
    expected: PARALLEL_MARKER_MEASURE,
    leading: LeadingAnchor::Start,
    marker: Some(('き', CHARACTER_TAB_TARGET)),
    follower: Some(('く', EXPANDED_PARALLEL_FOLLOWER)),
    center: None,
    terminal_advance: None,
};

const CENTER_EXPANSION_CASE: TabExpansionCase = TabExpansionCase {
    source: CENTER_SOURCE,
    measure: CENTER_LINE_MEASURE,
    expected: CENTER_LINE_MEASURE,
    leading: LeadingAnchor::Character('う'),
    marker: None,
    follower: Some(('お', PINNED_CENTER_FIELD_ORIGIN)),
    center: Some(FieldCenter {
        first: 'お',
        last: 'か',
        target: CENTER_TAB_TARGET,
    }),
    terminal_advance: None,
};

const ODD_CENTER_EXPANSION_CASE: TabExpansionCase = TabExpansionCase {
    terminal_advance: Some(ODD_FIELD_TERMINAL_ADVANCE),
    ..CENTER_EXPANSION_CASE
};

const FLOOR_CENTER_EXPANSION_CASE: TabExpansionCase = TabExpansionCase {
    measure: CENTER_FLOOR_MEASURE,
    expected: CENTER_FLOOR_MEASURE,
    follower: Some(('お', CENTER_FLOOR_ORIGIN)),
    center: Some(FieldCenter {
        first: 'お',
        last: 'か',
        target: CENTER_FLOOR_OBSERVATION,
    }),
    ..CENTER_EXPANSION_CASE
};

const PREFIX_CENTER_EXPANSION_CASE: TabExpansionCase = TabExpansionCase {
    source: PREFIX_CENTER_SOURCE,
    measure: PREFIX_CENTER_MEASURE,
    expected: PREFIX_CENTER_MEASURE,
    follower: Some(('お', PREFIX_CENTER_ORIGIN)),
    center: Some(FieldCenter {
        first: 'お',
        last: 'お',
        target: PREFIX_CENTER_OBSERVATION,
    }),
    ..CENTER_EXPANSION_CASE
};

#[derive(Debug)]
enum TabExpansionError {
    Input(crate::InputError),
    Compose(crate::ComposeError),
    Style(crate::style::StyleError),
    Sites(Vec<crate::pipeline::composition::ExpansionSite>),
    Missing(&'static str),
    Lines(Vec<Range<usize>>),
    Diagnostics(Vec<&'static str>),
    Unsound(crate::verify::Report),
    Position {
        character: char,
        actual: InlineExtent,
        expected: InlineExtent,
    },
    Extent {
        mode: WritingMode,
        joint: bool,
        actual: InlineExtent,
        expected: InlineExtent,
    },
}

impl core::fmt::Display for TabExpansionError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Input(error) => error.fmt(formatter),
            Self::Compose(error) => error.fmt(formatter),
            Self::Style(error) => error.fmt(formatter),
            Self::Sites(sites) => write!(formatter, "unexpected expansion sites: {sites:?}"),
            Self::Missing(message) => formatter.write_str(message),
            Self::Lines(ranges) => write!(formatter, "unexpected line ranges: {ranges:?}"),
            Self::Diagnostics(codes) => write!(formatter, "unexpected diagnostics: {codes:?}"),
            Self::Unsound(report) => write!(formatter, "unsound layout: {report:?}"),
            Self::Position {
                character,
                actual,
                expected,
            } => write!(
                formatter,
                "unexpected position for {character:?}: {actual:?}, expected {expected:?}"
            ),
            Self::Extent {
                mode,
                joint,
                actual,
                expected,
            } => formatter
                .debug_struct("Extent")
                .field("mode", mode)
                .field("joint", joint)
                .field("actual", actual)
                .field("expected", expected)
                .finish(),
        }
    }
}

impl From<crate::InputError> for TabExpansionError {
    fn from(error: crate::InputError) -> Self {
        Self::Input(error)
    }
}

impl From<crate::ComposeError> for TabExpansionError {
    fn from(error: crate::ComposeError) -> Self {
        Self::Compose(error)
    }
}

impl From<crate::style::StyleError> for TabExpansionError {
    fn from(error: crate::style::StyleError) -> Self {
        Self::Style(error)
    }
}

#[test]
fn start_tab_expansion_uses_only_consumed_unit_tail_boundaries() -> Result<(), TabExpansionError> {
    let unit_start = SOURCE
        .find('b')
        .ok_or(TabExpansionError::Missing("the parallel unit start"))?;
    let unit_end = SOURCE
        .find('う')
        .ok_or(TabExpansionError::Missing("the ordinary suffix"))?;
    for mode in WritingMode::ALL {
        for joint in [false, true] {
            for unit in [
                Construct::warichu(unit_start..unit_end),
                Construct::furiwake(unit_start..unit_end, SUBLINE_COUNT, BlockExtent::zero()),
            ] {
                check_consumed_expansion(mode, joint, unit)?;
            }
        }
    }
    Ok(())
}

#[test]
fn later_end_tab_keeps_the_attained_start_expansion_boundary() -> Result<(), TabExpansionError> {
    for mode in WritingMode::ALL {
        for joint in [false, true] {
            let paragraph = mixed_tab_paragraph(
                mode,
                joint,
                MIXED_EXPANSION_CASE,
                TabStop::new(END_TAB_TARGET, TabAlignment::End)?,
            )?;
            check_expansion_layout(mode, joint, MIXED_EXPANSION_CASE, &paragraph)?;
        }
    }
    Ok(())
}

#[test]
fn character_tab_expansion_fills_the_line_after_its_actual_marker() -> Result<(), TabExpansionError>
{
    for mode in WritingMode::ALL {
        for joint in [false, true] {
            let paragraph = mixed_tab_paragraph(
                mode,
                joint,
                CHARACTER_EXPANSION_CASE,
                TabStop::new(CHARACTER_TAB_TARGET, TabAlignment::Character('き'))?,
            )?;
            check_expansion_layout(mode, joint, CHARACTER_EXPANSION_CASE, &paragraph)?;
        }
    }
    Ok(())
}

#[test]
fn character_then_center_tab_fills_the_line_and_keeps_both_anchors() -> Result<(), TabExpansionError>
{
    check_center_expansion_case(CENTER_EXPANSION_CASE)
}

#[test]
fn center_tab_expansion_preserves_native_parity_for_an_odd_field() -> Result<(), TabExpansionError>
{
    check_center_expansion_case(ODD_CENTER_EXPANSION_CASE)
}

#[test]
fn center_tab_expansion_crosses_its_gap_floor_without_extra_padding()
-> Result<(), TabExpansionError> {
    check_center_expansion_case(FLOOR_CENTER_EXPANSION_CASE)
}

#[test]
fn center_tab_without_suffix_capacity_uses_legal_post_marker_prefix_spacing()
-> Result<(), TabExpansionError> {
    check_center_expansion_case(PREFIX_CENTER_EXPANSION_CASE)
}

#[test]
fn center_prefix_spacing_keeps_the_strict_selector_at_its_capacity_edge()
-> Result<(), TabExpansionError> {
    check_center_expansion_case(TabExpansionCase {
        measure: PREFIX_CENTER_SELECTOR_EDGE,
        ..PREFIX_CENTER_EXPANSION_CASE
    })
}

#[test]
fn center_prefix_spacing_uses_the_attained_start_field() -> Result<(), TabExpansionError> {
    check_center_expansion_case(TabExpansionCase {
        leading: LeadingAnchor::Start,
        ..PREFIX_CENTER_EXPANSION_CASE
    })
}

#[test]
fn center_prefix_spacing_keeps_a_shortfall_without_any_legal_capacity()
-> Result<(), TabExpansionError> {
    check_center_expansion_case(TabExpansionCase {
        source: PREFIX_CENTER_NO_CAPACITY_SOURCE,
        expected: NATURAL_SINGLE_CENTER_END,
        leading: LeadingAnchor::Character('い'),
        follower: Some(('お', NATURAL_SINGLE_CENTER_ORIGIN)),
        center: Some(FieldCenter {
            first: 'お',
            last: 'お',
            target: CENTER_TAB_TARGET,
        }),
        ..PREFIX_CENTER_EXPANSION_CASE
    })
}

#[test]
fn center_prefix_spacing_does_not_count_an_attained_end_gap_as_linear_capacity()
-> Result<(), TabExpansionError> {
    check_center_expansion_case(TabExpansionCase {
        source: PREFIX_CENTER_END_SOURCE,
        expected: NATURAL_SINGLE_CENTER_END,
        leading: LeadingAnchor::End('う', TAB_TARGET),
        follower: Some(('お', NATURAL_SINGLE_CENTER_ORIGIN)),
        center: Some(FieldCenter {
            first: 'お',
            last: 'お',
            target: CENTER_TAB_TARGET,
        }),
        ..PREFIX_CENTER_EXPANSION_CASE
    })
}

#[test]
fn center_prefix_spacing_does_not_count_an_attained_center_gap_as_linear_capacity()
-> Result<(), TabExpansionError> {
    check_center_expansion_case(TabExpansionCase {
        expected: NATURAL_SINGLE_CENTER_END,
        leading: LeadingAnchor::Center(FieldCenter {
            first: 'い',
            last: 'え',
            target: TAB_TARGET,
        }),
        follower: Some(('お', NATURAL_SINGLE_CENTER_ORIGIN)),
        center: Some(FieldCenter {
            first: 'お',
            last: 'お',
            target: CENTER_TAB_TARGET,
        }),
        ..PREFIX_CENTER_EXPANSION_CASE
    })
}

#[test]
fn center_prefix_spacing_uses_an_end_field_already_on_its_fixed_floor()
-> Result<(), TabExpansionError> {
    check_center_expansion_case(TabExpansionCase {
        leading: LeadingAnchor::End('え', PREFIX_CENTER_ORIGIN),
        ..PREFIX_CENTER_EXPANSION_CASE
    })
}

#[test]
fn center_prefix_spacing_uses_a_center_field_already_on_its_fixed_floor()
-> Result<(), TabExpansionError> {
    check_center_expansion_case(TabExpansionCase {
        source: PREFIX_CENTER_FLOOR_SOURCE,
        leading: LeadingAnchor::Center(FieldCenter {
            first: 'い',
            last: 'く',
            target: PREFIX_CENTER_FLOOR_MIDPOINT,
        }),
        ..PREFIX_CENTER_EXPANSION_CASE
    })
}

#[test]
fn center_prefix_spacing_combines_a_bounded_suffix_with_legal_prefix_capacity()
-> Result<(), TabExpansionError> {
    let case = TabExpansionCase {
        source: BOUNDED_CENTER_SOURCE,
        measure: BOUNDED_CENTER_MEASURE,
        expected: BOUNDED_CENTER_MEASURE,
        follower: Some(('（', BOUNDED_CENTER_ORIGIN)),
        center: Some(FieldCenter {
            first: '（',
            last: '）',
            target: BOUNDED_CENTER_OBSERVATION,
        }),
        ..PREFIX_CENTER_EXPANSION_CASE
    };
    for remainder in [
        crate::style::Remainder::Leading,
        crate::style::Remainder::Trailing,
    ] {
        match remainder {
            crate::style::Remainder::Leading | crate::style::Remainder::Trailing => {},
        }
        let style = Style::builder()
            .expansion_order(crate::style::ExpansionOrder::Jis)
            .remainder(remainder)
            .build()?;
        for mode in WritingMode::ALL {
            let paragraph = mixed_tab_paragraph(
                mode,
                false,
                case,
                TabStop::new(CENTER_TAB_TARGET, TabAlignment::Center)?,
            )?;
            let field_byte = case
                .source
                .find('（')
                .ok_or(TabExpansionError::Missing("the bounded suffix source"))?;
            let field_start = paragraph
                .text
                .clusters()
                .iter()
                .position(|cluster| cluster.range().start == field_byte)
                .ok_or(TabExpansionError::Missing("the bounded suffix start"))?;
            let field_end_byte = case
                .source
                .find('）')
                .ok_or(TabExpansionError::Missing("the bounded suffix source end"))?;
            let field_end = paragraph
                .text
                .clusters()
                .iter()
                .position(|cluster| cluster.range().start == field_end_byte)
                .ok_or(TabExpansionError::Missing("the bounded suffix end"))?;
            let sites: Vec<_> = (field_start..field_end)
                .map(|boundary| {
                    crate::pipeline::adjustment::boundary_expansion_site(
                        &paragraph, &style, boundary,
                    )
                })
                .collect();
            let [before, after] = sites.as_slice() else {
                return Err(TabExpansionError::Sites(sites));
            };
            if *before != crate::pipeline::composition::ExpansionSite::None
                || !matches!(
                    after,
                    crate::pipeline::composition::ExpansionSite::Site {
                        bounded: Some((BOUNDED_WORD_SPACE_CAPACITY, 1)),
                        residual: false,
                        ..
                    }
                )
            {
                return Err(TabExpansionError::Sites(sites));
            }
        }
        check_center_expansion_case_with_style(case, &style)?;
    }
    Ok(())
}

#[test]
fn center_prefix_spacing_cannot_reopen_sites_before_the_last_hard_start_anchor()
-> Result<(), TabExpansionError> {
    let case = TabExpansionCase {
        source: THREE_TAB_SOURCE,
        measure: THREE_TAB_MEASURE,
        expected: THREE_TAB_MEASURE,
        leading: LeadingAnchor::Start,
        marker: Some(('え', THREE_TAB_MIDDLE)),
        follower: Some(('き', THREE_TAB_FIELD_ORIGIN)),
        center: None,
        ..PREFIX_CENTER_EXPANSION_CASE
    };
    let first_line_end = case.source.find('X').ok_or(TabExpansionError::Missing(
        "the mandatory three-tab line end",
    ))?;
    for mode in WritingMode::ALL {
        for joint in [false, true] {
            let mut constructs = Vec::new();
            append_prefix_group_ruby(&mut constructs, joint)?;
            let paragraph = Paragraph::builder(tabbed_fixture_text(case)?, case.measure)
                .writing_mode(mode)
                .alignment(Alignment::Justify)
                .constructs(constructs)
                .breaks([crate::Break::mandatory(first_line_end)])
                .tab_stops([
                    TabStop::new(TAB_TARGET, TabAlignment::Start)?,
                    TabStop::new(THREE_TAB_MIDDLE, TabAlignment::Start)?,
                    TabStop::new(THREE_TAB_CENTER, TabAlignment::Center)?,
                ])
                .build()?;
            let layout = check_expansion_layout(mode, joint, case, &paragraph)?;
            let line = check_line_ownership(&layout, case.source, joint)?;
            check_character_marker(line, case.source, ('う', THREE_TAB_FIRST_FIELD_LAST))?;
        }
    }
    Ok(())
}

fn check_center_expansion_case(case: TabExpansionCase) -> Result<(), TabExpansionError> {
    check_center_expansion_case_with_style(case, &Style::default())
}

fn check_center_expansion_case_with_style(
    case: TabExpansionCase,
    style: &Style,
) -> Result<(), TabExpansionError> {
    for mode in WritingMode::ALL {
        for joint in [false, true] {
            let paragraph = mixed_tab_paragraph(
                mode,
                joint,
                case,
                TabStop::new(CENTER_TAB_TARGET, TabAlignment::Center)?,
            )?;
            check_expansion_layout_with_style(
                TabExpansionRun { mode, joint },
                case,
                &paragraph,
                style,
            )?;
        }
    }
    Ok(())
}

#[test]
fn character_tab_found_marker_at_zero_field_offset_keeps_expansion() -> Result<(), TabExpansionError>
{
    for mode in WritingMode::ALL {
        for joint in [false, true] {
            let paragraph = mixed_tab_paragraph(
                mode,
                joint,
                ZERO_MARKER_CASE,
                TabStop::new(CHARACTER_TAB_TARGET, TabAlignment::Character('か'))?,
            )?;
            check_expansion_layout(mode, joint, ZERO_MARKER_CASE, &paragraph)?;
        }
    }
    Ok(())
}

#[test]
fn character_tab_missing_marker_keeps_end_fallback_and_lawful_shortfall()
-> Result<(), TabExpansionError> {
    if MISSING_MARKER_SOURCE.contains('き') || MISSING_MARKER_CASE.marker.is_some() {
        return Err(TabExpansionError::Missing("the absent alignment marker"));
    }
    for mode in WritingMode::ALL {
        for joint in [false, true] {
            let missing_paragraph = mixed_tab_paragraph(
                mode,
                joint,
                MISSING_MARKER_CASE,
                TabStop::new(CHARACTER_TAB_TARGET, TabAlignment::Character('き'))?,
            )?;
            let end_paragraph = mixed_tab_paragraph(
                mode,
                joint,
                MISSING_MARKER_CASE,
                TabStop::new(CHARACTER_TAB_TARGET, TabAlignment::End)?,
            )?;
            let missing =
                check_expansion_layout(mode, joint, MISSING_MARKER_CASE, &missing_paragraph)?;
            let end = check_expansion_layout(mode, joint, MISSING_MARKER_CASE, &end_paragraph)?;
            if missing != end {
                return Err(TabExpansionError::Missing(
                    "the unchanged End fallback layout",
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn character_tab_parallel_marker_keeps_the_consumed_unit_tail_expansion()
-> Result<(), TabExpansionError> {
    let unit_start = PARALLEL_MARKER_SOURCE
        .find('か')
        .ok_or(TabExpansionError::Missing("the parallel unit start"))?;
    let unit_end = PARALLEL_MARKER_SOURCE
        .find('く')
        .ok_or(TabExpansionError::Missing("the ordinary suffix"))?;
    for mode in WritingMode::ALL {
        for joint in [false, true] {
            for unit in [
                Construct::warichu(unit_start..unit_end),
                Construct::furiwake(unit_start..unit_end, SUBLINE_COUNT, BlockExtent::zero()),
            ] {
                let paragraph = parallel_marker_paragraph(mode, joint, unit)?;
                check_expansion_layout(mode, joint, PARALLEL_MARKER_CASE, &paragraph)?;
            }
        }
    }
    Ok(())
}

fn parallel_marker_paragraph(
    mode: WritingMode,
    joint: bool,
    unit: Construct,
) -> Result<Paragraph, TabExpansionError> {
    let first_line_end = PARALLEL_MARKER_SOURCE
        .find('X')
        .ok_or(TabExpansionError::Missing("the mandatory line end"))?;
    let split = if matches!(
        unit.structure(),
        crate::construct::ConstructKind::Furiwake { .. }
    ) {
        Some(crate::Break::allowed(
            PARALLEL_MARKER_SOURCE
                .find('き')
                .ok_or(TabExpansionError::Missing("the parallel marker subline"))?,
        ))
    } else {
        None
    };
    let mut constructs = vec![unit];
    append_prefix_group_ruby(&mut constructs, joint)?;
    Paragraph::builder(
        tabbed_fixture_text(PARALLEL_MARKER_CASE)?,
        PARALLEL_MARKER_MEASURE,
    )
    .writing_mode(mode)
    .alignment(Alignment::Justify)
    .constructs(constructs)
    .breaks(
        split
            .into_iter()
            .chain([crate::Break::mandatory(first_line_end)]),
    )
    .tab_stops([
        TabStop::new(TAB_TARGET, TabAlignment::Start)?,
        TabStop::new(CHARACTER_TAB_TARGET, TabAlignment::Character('き'))?,
    ])
    .build()
    .map_err(TabExpansionError::Input)
}

fn mixed_tab_paragraph(
    mode: WritingMode,
    joint: bool,
    case: TabExpansionCase,
    last_stop: TabStop,
) -> Result<Paragraph, TabExpansionError> {
    let first_line_end = case
        .source
        .find('X')
        .ok_or(TabExpansionError::Missing("the mandatory line end"))?;
    let mut constructs = Vec::new();
    append_prefix_group_ruby(&mut constructs, joint)?;
    Paragraph::builder(tabbed_fixture_text(case)?, case.measure)
        .writing_mode(mode)
        .alignment(Alignment::Justify)
        .constructs(constructs)
        .breaks([crate::Break::mandatory(first_line_end)])
        .tab_stops([
            TabStop::new(TAB_TARGET, case.leading.alignment())?,
            last_stop,
        ])
        .build()
        .map_err(TabExpansionError::Input)
}

fn tabbed_fixture_text(case: TabExpansionCase) -> Result<crate::ShapedText, crate::InputError> {
    let source = case.source;
    let terminal_end = source.find('X');
    mapped_text(source, Frame::FullEm, |_, cluster| {
        let advance = match source.as_bytes().get(cluster.range().start) {
            Some(b' ') => SHAPED_WORD_SPACE,
            Some(b'\t') => SHAPED_TAB,
            _ if terminal_end == Some(cluster.range().end) => {
                case.terminal_advance.unwrap_or_else(|| cluster.advance())
            },
            _ => cluster.advance(),
        };
        let shaped = Cluster::new(cluster.range(), advance);
        if source.as_bytes().get(shaped.range().start) == Some(&b' ') {
            shaped.with_frame(Frame::Proportional)
        } else {
            shaped
        }
    })
}

#[test]
fn center_prefix_spacing_has_an_actual_legal_allocator_and_renderer_witness()
-> Result<(), TabExpansionError> {
    for mode in WritingMode::ALL {
        let witness = prefix_witness(mode)?;
        let adjustments = allocate_prefix_witness(&witness)?;
        check_prefix_witness(&witness, &adjustments)?;
    }
    Ok(())
}

struct PrefixWitness {
    paragraph: Paragraph,
    context: crate::pipeline::composition::LineContext,
    marker: usize,
    terminal: usize,
}

fn prefix_witness(mode: WritingMode) -> Result<PrefixWitness, TabExpansionError> {
    let paragraph = mixed_tab_paragraph(
        mode,
        false,
        PREFIX_CENTER_EXPANSION_CASE,
        TabStop::new(CENTER_TAB_TARGET, TabAlignment::Center)?,
    )?;
    let clusters = paragraph.text.clusters();
    let member = |character| {
        let byte = PREFIX_CENTER_SOURCE
            .find(character)
            .ok_or(TabExpansionError::Missing("the witness source member"))?;
        clusters
            .iter()
            .position(|cluster| cluster.range().start == byte)
            .ok_or(TabExpansionError::Missing("the witness shaped member"))
    };
    let end = member('X')?;
    let marker = member('う')?;
    let terminal = member('お')?;
    Ok(PrefixWitness {
        paragraph,
        context: crate::pipeline::composition::LineContext {
            start: 0,
            end,
            index: 0,
        },
        marker,
        terminal,
    })
}

fn allocate_prefix_witness(witness: &PrefixWitness) -> Result<Vec<i32>, TabExpansionError> {
    use crate::pipeline::adjustment::{
        ExpansionPlan, ExpansionWindow, LineAdjustment, LineAdjustmentContext, LineRecorder,
        prepare_line_adjustments_with_scratch,
    };
    use crate::pipeline::composition::LineScratch;

    let mut adjustments = Vec::new();
    prepare_line_adjustments_with_scratch(
        LineAdjustmentContext {
            paragraph: &witness.paragraph,
            style: &Style::default(),
            recorder: LineRecorder {
                line: 0,
                start: 0,
                end: witness.context.end,
                trace: &mut crate::trace::Trace::off(),
            },
        },
        LineAdjustment::new(
            PREFIX_CENTER_SPACING,
            ExpansionPlan::linear(ExpansionWindow::FromBoundary {
                first: witness.marker,
            }),
        ),
        &mut adjustments,
        &mut LineScratch::new(),
    )?;
    if adjustments.iter().enumerate().any(|(boundary, amount)| {
        i64::from(*amount)
            != if boundary == witness.marker {
                PREFIX_CENTER_SPACING
            } else {
                0
            }
    }) {
        return Err(TabExpansionError::Missing("the legal post-marker spacing"));
    }
    Ok(adjustments)
}

fn check_prefix_witness(
    witness: &PrefixWitness,
    adjustments: &[i32],
) -> Result<(), TabExpansionError> {
    use crate::axis::{WideExtent, WideOffset};
    use crate::pipeline::composition::{LineBodyInput, render_line_body_with_pressure};
    use crate::pipeline::placement::{
        JointTabInputs, LineTabInputs, resolve_line_tabs_with_pressure,
    };

    let advances: Vec<_> = witness
        .paragraph
        .text
        .clusters()
        .iter()
        .take(witness.context.end)
        .map(Cluster::advance)
        .collect();
    let resolved = resolve_line_tabs_with_pressure(
        &witness.paragraph,
        witness.context,
        &JointTabInputs {
            ordinary: &LineTabInputs {
                style: &Style::default(),
                advances: &advances,
                reservations: &[],
                adjustments,
                origin: WideOffset::zero(),
            },
            charges: &[],
            reservations: &[],
        },
    )?;
    if !resolved.complete || resolved.stops.iter().flatten().copied().collect::<Vec<_>>() != [0, 1]
    {
        return Err(TabExpansionError::Missing("the unchanged selected stops"));
    }
    let rendered_advances: Vec<_> = resolved
        .advances
        .iter()
        .map(|value| value.units())
        .collect();
    let body = render_line_body_with_pressure(
        &LineBodyInput {
            style: &Style::default(),
            paragraph: &witness.paragraph,
            context: witness.context,
            advances: &rendered_advances,
            adjustments,
            initial_origin: WideOffset::zero(),
        },
        &[],
        &mut crate::trace::Trace::off(),
    )?;
    if body.placed.source_inline(witness.marker)
        != Some(WideOffset::zero().advanced_by(WideExtent::from_extent(TAB_TARGET)))
        || body.placed.source_inline(witness.terminal)
            != Some(WideOffset::zero().advanced_by(WideExtent::from_extent(PREFIX_CENTER_ORIGIN)))
        || body.cursor
            != WideOffset::zero().advanced_by(WideExtent::from_extent(PREFIX_CENTER_MEASURE))
    {
        return Err(TabExpansionError::Missing(
            "the actual prefix floor geometry",
        ));
    }
    Ok(())
}

fn append_prefix_group_ruby(
    constructs: &mut Vec<Construct>,
    joint: bool,
) -> Result<(), crate::InputError> {
    if joint {
        let base_end = 'あ'.len_utf8();
        let annotation_end = 'ル'.len_utf8();
        constructs.push(Construct::ruby(Ruby::new(
            RubyKind::Group,
            0..base_end,
            text("ル")?,
            vec![RubyRun::new(0..base_end, 0..annotation_end)],
        )?));
    }
    Ok(())
}

fn consumed_expansion_paragraph(
    mode: WritingMode,
    joint: bool,
    unit: Construct,
    first_line_end: usize,
) -> Result<Paragraph, TabExpansionError> {
    let space_start = SOURCE
        .find(' ')
        .ok_or(TabExpansionError::Missing("the internal word space"))?;
    let split = matches!(
        unit.structure(),
        crate::construct::ConstructKind::Furiwake { .. }
    )
    .then_some(crate::Break::allowed(space_start));
    let mut constructs = vec![unit];
    append_prefix_group_ruby(&mut constructs, joint)?;
    Paragraph::builder(tabbed_fixture_text(CONSUMED_EXPANSION_CASE)?, LINE_MEASURE)
        .writing_mode(mode)
        .alignment(Alignment::Justify)
        .constructs(constructs)
        .breaks(
            split
                .into_iter()
                .chain([crate::Break::mandatory(first_line_end)]),
        )
        .tab_stops([TabStop::new(TAB_TARGET, TabAlignment::Start)?])
        .build()
        .map_err(TabExpansionError::Input)
}

fn check_consumed_expansion(
    mode: WritingMode,
    joint: bool,
    unit: Construct,
) -> Result<(), TabExpansionError> {
    let first_line_end = SOURCE
        .find('X')
        .ok_or(TabExpansionError::Missing("the mandatory line end"))?;
    let paragraph = consumed_expansion_paragraph(mode, joint, unit, first_line_end)?;
    check_expansion_layout(mode, joint, CONSUMED_EXPANSION_CASE, &paragraph)?;
    Ok(())
}

fn check_expansion_layout(
    mode: WritingMode,
    joint: bool,
    case: TabExpansionCase,
    paragraph: &Paragraph,
) -> Result<crate::Layout, TabExpansionError> {
    check_expansion_layout_with_style(
        TabExpansionRun { mode, joint },
        case,
        paragraph,
        &Style::default(),
    )
}

fn check_expansion_layout_with_style(
    run: TabExpansionRun,
    case: TabExpansionCase,
    paragraph: &Paragraph,
    style: &Style,
) -> Result<crate::Layout, TabExpansionError> {
    let TabExpansionRun { mode, joint } = run;
    let TabExpansionCase {
        source,
        expected,
        leading,
        marker,
        follower,
        center,
        ..
    } = case;
    let layout = crate::compose(paragraph, style)?;
    let line = check_line_ownership(&layout, source, joint)?;
    check_leading_anchor(line, source, leading)?;
    let report = crate::verify::inspect(&layout, paragraph);
    if !report.is_sound() {
        return Err(TabExpansionError::Unsound(report));
    }
    if let Some(marker) = marker {
        check_character_marker(line, source, marker)?;
    }
    if let Some(follower) = follower {
        check_character_marker(line, source, follower)?;
    }
    if let Some(center) = center {
        check_field_center(line, source, center)?;
    }
    if line.inline_extent() != expected {
        return Err(TabExpansionError::Extent {
            mode,
            joint,
            actual: line.inline_extent(),
            expected,
        });
    }
    Ok(layout)
}

fn check_line_ownership<'a>(
    layout: &'a crate::Layout,
    source: &str,
    joint: bool,
) -> Result<&'a crate::Line, TabExpansionError> {
    let first_line_end = source
        .find('X')
        .ok_or(TabExpansionError::Missing("the mandatory line end"))?;
    let [line, final_line] = layout.lines() else {
        return Err(TabExpansionError::Lines(
            layout.lines().iter().map(crate::Line::range).collect(),
        ));
    };
    if !layout.diagnostics().is_empty() {
        return Err(TabExpansionError::Diagnostics(
            layout
                .diagnostics()
                .iter()
                .map(crate::Diagnostic::code)
                .collect(),
        ));
    }
    if line.range() != (0..first_line_end)
        || final_line.range() != (first_line_end..source.len())
        || line.attachments().len() != usize::from(joint)
    {
        return Err(TabExpansionError::Missing(
            "complete source ownership without diagnostics",
        ));
    }
    Ok(line)
}

fn check_leading_anchor(
    line: &crate::Line,
    source: &str,
    anchor: LeadingAnchor,
) -> Result<(), TabExpansionError> {
    match anchor {
        LeadingAnchor::Character(character) => {
            return check_character_marker(line, source, (character, TAB_TARGET));
        },
        LeadingAnchor::Center(center) => return check_field_center(line, source, center),
        LeadingAnchor::End(character, target) => {
            let member = source
                .find(character)
                .ok_or(TabExpansionError::Missing("the End field member"))?;
            let placement = line
                .clusters()
                .iter()
                .find(|placement| placement.range().start == member)
                .ok_or(TabExpansionError::Missing("the placed End field member"))?;
            if line
                .inline_origin()
                .extent_to(placement.inline().advanced_by(placement.advance()))
                != target
            {
                return Err(TabExpansionError::Missing("the End field position"));
            }
            return Ok(());
        },
        LeadingAnchor::Start => {},
    }
    let tab_start = source
        .find('\t')
        .ok_or(TabExpansionError::Missing("the absolute tab"))?;
    let tab = line
        .clusters()
        .iter()
        .find(|cluster| cluster.range().start == tab_start)
        .ok_or(TabExpansionError::Missing("the retained absolute tab"))?;
    let field_origin = tab.inline().advanced_by(tab.advance());
    if line.inline_origin().extent_to(field_origin) != TAB_TARGET {
        return Err(TabExpansionError::Missing(
            "the attainable absolute tab target",
        ));
    }
    Ok(())
}

fn check_field_center(
    line: &crate::Line,
    source: &str,
    center: FieldCenter,
) -> Result<(), TabExpansionError> {
    let first = source
        .find(center.first)
        .ok_or(TabExpansionError::Missing("the centered field start"))?;
    let last = source
        .find(center.last)
        .ok_or(TabExpansionError::Missing("the centered field end"))?;
    let placements = line.clusters();
    let first = placements
        .iter()
        .find(|cluster| cluster.range().start == first)
        .ok_or(TabExpansionError::Missing(
            "the retained centered field start",
        ))?;
    let last = placements
        .iter()
        .find(|cluster| cluster.range().start == last)
        .ok_or(TabExpansionError::Missing(
            "the retained centered field end",
        ))?;
    let end = last.inline().advanced_by(last.advance());
    let field_extent = first.inline().extent_to(end);
    let half = crate::axis::WideExtent::from_extent(field_extent)
        .half_trunc()
        .narrow();
    let midpoint = first.inline().advanced_by(half);
    if line.inline_origin().extent_to(midpoint) != center.target {
        return Err(TabExpansionError::Missing(
            "the attainable native center tab target",
        ));
    }
    Ok(())
}

fn check_character_marker(
    line: &crate::Line,
    source: &str,
    marker: (char, InlineExtent),
) -> Result<(), TabExpansionError> {
    let (character, expected) = marker;
    let marker_start = source
        .find(character)
        .ok_or(TabExpansionError::Missing("the alignment marker"))?;
    let placed = line
        .clusters()
        .iter()
        .find(|cluster| cluster.range().start == marker_start)
        .ok_or(TabExpansionError::Missing("the retained alignment marker"))?;
    let actual = line.inline_origin().extent_to(placed.inline());
    if actual != expected {
        return Err(TabExpansionError::Position {
            character,
            actual,
            expected,
        });
    }
    Ok(())
}
