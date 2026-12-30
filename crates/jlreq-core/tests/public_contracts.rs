// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the published limits, typed coordinates and page policies independently.

mod grid_support;

use grid_support::GridOfCells;

use jlreq_core::{
    BlockExtent, BlockHeading, Composer, CompositionLimits, Endnote, FlowLine, FootnotePlacement,
    Frame, InlineExtent, InlineHeading, InvariantId, PageError, PageGrid, PageLabels, PagePlan,
    Paragraph, ParallelNoteArea, ParallelNoteEdge, ShapedText, Size, Style, WritingMode,
    style::{LineEndFullStopComma, RubyAlignment, RubyOverhangKana},
    trace::Categories,
};

#[test]
fn unified_ideographs_follow_the_unicode_property_without_folding() {
    for scalar in ['\u{3400}', '國', '𠀀', '\u{fa0e}', '\u{33479}'] {
        assert!(jlreq_core::is_unified_ideograph(scalar), "{scalar:?}");
    }
    for scalar in [
        '\u{33ff}',
        '\u{fa10}',
        '\u{2f800}',
        '\u{3347a}',
        '々',
        '〻',
        '\u{e0101}',
        'A',
    ] {
        assert!(!jlreq_core::is_unified_ideograph(scalar), "{scalar:?}");
    }
}

/// The workspace contains the Unicode snapshot.
/// The packaged crate checks a sample of scalars on both sides of the property boundary.
#[test]
fn the_public_predicate_matches_every_scalar_in_the_unicode_snapshot() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if !root
        .join("xtask/Cargo.toml")
        .try_exists()
        .expect("workspace manifest")
    {
        return;
    }
    let source = std::fs::read_to_string(root.join("spec/snapshot/ucd/PropList.txt"))
        .expect("Unicode property data");
    let mut ranges = Vec::new();
    for line in source.lines() {
        let data = line.split_once('#').map_or(line, |(value, _)| value);
        let Some((range, property)) = data.split_once(';') else {
            continue;
        };
        if property.trim() == "Unified_Ideograph" {
            let range = range.trim();
            let (first, last) = range.split_once("..").unwrap_or((range, range));
            let from = u32::from_str_radix(first, 16).expect("first code point");
            let to = u32::from_str_radix(last, 16).expect("last code point");
            assert!(from <= to, "{range}");
            ranges.push(from..=to);
        }
    }
    assert_eq!(ranges.len(), 16);
    for code in 0..=u32::from(char::MAX) {
        if let Some(scalar) = char::from_u32(code) {
            let listed = ranges.iter().any(|range| range.contains(&code));
            assert_eq!(
                jlreq_core::is_unified_ideograph(scalar),
                listed,
                "U+{code:04X}"
            );
        }
    }
}

#[test]
fn extents_report_subtraction_overflow_and_clamp_sums() {
    for (units, sums) in [
        (i32::MIN, [i32::MIN, i32::MIN, -2_147_483_647]),
        (-1, [-2, -1, 0]),
        (0, [-1, 0, 1]),
        (1, [0, 1, 2]),
        (i32::MAX, [2_147_483_646, i32::MAX, i32::MAX]),
    ] {
        for (delta, sum) in [-1, 0, 1].into_iter().zip(sums) {
            let difference = units.checked_sub(delta);
            let inline = InlineExtent::from_units(units);
            let block = BlockExtent::from_units(units);
            let width = InlineExtent::from_units(delta);
            let height = BlockExtent::from_units(delta);
            assert_eq!(
                InlineExtent::checked_sub(inline, width),
                difference.map(InlineExtent::from_units)
            );
            assert_eq!(
                BlockExtent::checked_sub(block, height),
                difference.map(BlockExtent::from_units)
            );
            assert_eq!(InlineExtent::clamped_add(inline, width).units(), sum);
            assert_eq!(BlockExtent::clamped_add(block, height).units(), sum);
        }
    }
}

#[test]
fn composition_limits_match_the_published_defaults() {
    let limits = CompositionLimits::DEFAULT;
    assert_eq!(CompositionLimits::DEFAULT_MAX_CLUSTERS, 65_536);
    assert_eq!(CompositionLimits::DEFAULT_MAX_BREAK_CANDIDATES, 65_536);
    assert_eq!(CompositionLimits::DEFAULT_MAX_CONSTRUCTS, 4_096);
    assert_eq!(CompositionLimits::DEFAULT_MAX_TAB_STOPS, 4_096);
    assert_eq!(CompositionLimits::DEFAULT_MAX_SEARCH_TRANSITIONS, 8_000_000);
    assert_eq!(limits.max_clusters(), 65_536);
    assert_eq!(limits.max_break_candidates(), 65_536);
    assert_eq!(limits.max_constructs(), 4_096);
    assert_eq!(limits.max_tab_stops(), 4_096);
    assert_eq!(limits.max_search_transitions(), 8_000_000);
}

#[test]
fn page_composition_propagates_the_specific_budget_failure() {
    assert_eq!(jlreq_core::SPECIFICATION, "jlreq-2020-08-11+unicode-17.0.0");
    let limits = CompositionLimits::DEFAULT;
    let exceeded = limits.charge_search_transitions(8_000_000, 1).unwrap_err();
    assert_eq!(PageError::from(exceeded), PageError::Composition(exceeded));
    assert_eq!(PageError::from(exceeded).code(), "compose.transition-limit");
    assert_eq!(PageError::from(exceeded).message(), exceeded.message());
    assert_eq!(PageError::from(exceeded).to_string(), exceeded.to_string());
    assert_eq!(
        InvariantId::InlineReservationOverflow.as_str(),
        "geometry.inline-reservation-overflow"
    );
}

#[test]
fn page_failures_explain_which_object_could_not_be_placed() {
    for (error, message) in [
        (
            PageError::InvalidIllustrationAnchor,
            "illustration anchor is not a cluster start",
        ),
        (
            PageError::InvalidFootnoteAnchor,
            "a footnote requires a body cluster start",
        ),
        (
            PageError::InvalidTableAnchor,
            "a table requires a body cluster start",
        ),
        (PageError::TableDoesNotFit, "a table cannot fit its column"),
        (
            PageError::LabelDoesNotFit,
            "a label cannot fit its page margin",
        ),
        (
            PageError::NoPlacement,
            "no complete placement fits the page grid",
        ),
    ] {
        assert_eq!(error.message(), message);
        assert_eq!(error.to_string(), message);
    }
}

#[test]
fn the_preferred_readings_are_the_initial_policy() {
    use jlreq_core::style::{
        AdjustmentPreference, AmbiguousContext, ExpansionOrder, GroupedNumeralQualification,
        UnlistedCodePoint,
    };
    let style = Style::jlreq_2020();
    assert_eq!(
        style.adjustment_preference(),
        AdjustmentPreference::LeastAdjustment
    );
    assert_eq!(style.ambiguous_context(), AmbiguousContext::LowestClass);
    assert_eq!(style.expansion_order(), ExpansionOrder::Jis);
    assert_eq!(
        style.grouped_numeral_qualification(),
        GroupedNumeralQualification::ByWidth
    );
    assert_eq!(style.unlisted_code_point(), UnlistedCodePoint::ByFrame);
    let alternatives = style
        .to_builder()
        .line_end_punctuation(jlreq_core::style::LineEndPunctuation::HalfEm)
        .jukugo_ruby_layout(jlreq_core::style::JukugoRubyLayout::Group)
        .build()
        .unwrap();
    assert_eq!(
        alternatives.line_end_punctuation(),
        jlreq_core::style::LineEndPunctuation::HalfEm
    );
    assert_eq!(
        alternatives.jukugo_ruby_layout(),
        jlreq_core::style::JukugoRubyLayout::Group
    );
    assert_eq!(
        style.line_end_full_stop_comma(),
        LineEndFullStopComma::Preferred
    );
    assert_eq!(style.ruby_alignment(), RubyAlignment::Nakatsuki);
    assert_eq!(style.ruby_overhang_kana(), RubyOverhangKana::Kana);
}

#[test]
fn trace_filters_select_disjoint_published_bits() {
    use jlreq_core::trace::Trace;
    let trace = Trace::new();
    assert_eq!(Trace::DEFAULT_MAX_EVENTS, 100_000);
    assert_eq!(trace.max_events(), 100_000);
    for (category, expected) in [
        (Categories::EXPAND, 0x40),
        (Categories::HANGING, 0x80),
        (Categories::RUBY, 0x100),
        (Categories::STRUCTURE, 0x200),
    ] {
        assert_eq!(category.bits(), expected);
        assert!(trace.categories().contains(category));
    }
}

#[test]
fn heading_choices_preserve_their_separate_dimensions() {
    let heading = BlockHeading::new(3).unwrap();
    let start = jlreq_core::HeadingStart::Recto;
    assert_eq!(start.name(), "recto");
    assert_eq!(heading.with_start(start).start(), start);
    assert!(!heading.moves_from_even_page());
    let moved = heading.move_from_even_page();
    assert!(moved.moves_from_even_page());
    assert_eq!(moved.line_span(), 3);
    let run = InlineHeading::run_in();
    assert_eq!(
        run.with_gap(InlineExtent::from_units(7)).unwrap().gap(),
        Some(InlineExtent::from_units(7))
    );
    assert!(!run.is_cut_in());
    assert!(!run.uses_compact_foot());
    assert_eq!(run.cut_in_spacing(), None);
    let indent = InlineExtent::from_units(3);
    let gap = BlockExtent::from_units(7);
    let cut = InlineHeading::cut_in()
        .with_compact_foot()
        .unwrap()
        .with_cut_in_spacing(indent, gap)
        .unwrap();
    assert!(cut.is_cut_in());
    assert!(cut.uses_compact_foot());
    assert_eq!(cut.cut_in_spacing(), Some((indent, gap)));
}

#[test]
fn notes_distinguish_default_spacing_from_requested_lengths() {
    let base = Endnote::new();
    assert_eq!(base.continuation_indent(), 2);
    assert_eq!(base.first_line_characters(), None);
    assert_eq!(base.requested_line_gap(), None);
    let gap = BlockExtent::from_units(3);
    let note = base
        .with_first_line_characters(5)
        .unwrap()
        .with_single_cell_indent()
        .with_line_gap(gap)
        .unwrap();
    assert_eq!(note.first_line_characters(), Some(5));
    assert_eq!(note.continuation_indent(), 1);
    assert_eq!(note.requested_line_gap(), Some(gap));
    let side = ParallelNoteArea::new(ParallelNoteEdge::Right, 8, 5).unwrap();
    assert_eq!(ParallelNoteEdge::Right.name(), "right");
    assert_eq!(side.clearance(), None);
    let space = InlineExtent::from_units(6);
    assert_eq!(side.with_clearance(space).unwrap().clearance(), Some(space));
}

#[test]
fn page_plan_keeps_the_two_sides_of_a_column_break_independent() {
    let grid = PageGrid::of_cells(8, 10, 8, 1).unwrap();
    let orphan = PagePlan::new(grid).with_orphan(3);
    assert_eq!(orphan.orphan(), 3);
    assert_eq!(orphan.widow(), 1);
    let widow = PagePlan::new(grid).with_widow(2);
    assert_eq!(widow.orphan(), 1);
    assert_eq!(widow.widow(), 2);
    let both = widow.with_orphan(3);
    assert_eq!(both.orphan(), 3);
    assert_eq!(both.widow(), 2);
    let zero = both.with_orphan(0).with_widow(0);
    assert_eq!(zero.orphan(), 0);
    assert_eq!(zero.widow(), 0);
    let first = zero.with_orphan(u16::MAX);
    assert_eq!(first.orphan(), u16::MAX);
    assert_eq!(first.widow(), 0);
    let last = first.with_orphan(0).with_widow(u16::MAX);
    assert_eq!(last.orphan(), 0);
    assert_eq!(last.widow(), u16::MAX);
}

#[test]
fn suppressing_one_page_label_leaves_the_other_in_place() {
    let grid = PageGrid::of_cells(8, 10, 8, 1).unwrap();
    let size = Size::square(4).unwrap();
    let labels = PageLabels::new(Some(size), Some(size));
    assert_eq!(
        jlreq_core::LabelPosition::BottomCenter.name(),
        "bottom-center"
    );
    assert_eq!(jlreq_core::LabelPosition::TopCenter.name(), "top-center");
    let mode = WritingMode::HorizontalTb;
    let head = grid
        .place_labels(mode, 1, labels.without_page_number())
        .unwrap();
    assert!(head.running_head().is_some());
    assert_eq!(head.page_number(), None);
    let number = grid
        .place_labels(mode, 1, labels.without_running_head())
        .unwrap();
    assert_eq!(number.running_head(), None);
    assert!(number.page_number().is_some());
    let line = FlowLine::new(0..3, BlockExtent::from_units(8), 0).unwrap();
    assert_eq!(line.range(), 0..3);
    let plan = jlreq_core::RegionPlan::builder(BlockExtent::from_units(8))
        .build()
        .unwrap();
    assert_eq!(
        jlreq_core::flow(std::slice::from_ref(&line), &plan)
            .unwrap()
            .placed(),
        0..1
    );
    let placed = grid.place_footnotes(&[line], &[]).unwrap();
    assert!(matches!(
        placed.as_slice(),
        [FootnotePlacement::Body { index: 0, .. }]
    ));
}

#[test]
fn page_objects_name_both_the_registration_and_the_placement() {
    use core::any::TypeId;
    use jlreq_core::{PageLayout, PagePosition, Registered, RelativeIllustration, TableFragment};

    fn element<T: 'static>(_: fn(&PageLayout) -> &[T]) -> TypeId {
        TypeId::of::<T>()
    }

    let note = TypeId::of::<Registered<FootnotePlacement>>();
    let table = TypeId::of::<Registered<TableFragment>>();
    let picture = TypeId::of::<Registered<PagePosition>>();
    let relative = TypeId::of::<Registered<RelativeIllustration>>();
    assert_eq!(element(PageLayout::tables), table);
    assert_eq!(element(PageLayout::footnotes), note);
    assert_eq!(element(PageLayout::sidenotes), note);
    assert_eq!(element(PageLayout::illustrations), picture);
    assert_eq!(element(PageLayout::relative_illustrations), relative);
}

#[test]
fn the_blank_line_policy_reserves_a_trailing_empty_paragraph() {
    let grid = PageGrid::of_cells(8, 4, 3, 1).unwrap();
    let empty = ShapedText::new("", Size::square(8).unwrap(), Frame::FullEm, []).unwrap();
    let text = Paragraph::builder(empty, InlineExtent::from_units(32))
        .build()
        .unwrap();
    let style = Style::default();
    let plan = PagePlan::new(grid);
    let mut composer = Composer::new();
    let omitted = composer.compose_pages(&text, &style, &plan).unwrap();
    let kept = composer
        .compose_pages(&text, &style, &plan.with_blank_lines())
        .unwrap();
    assert_eq!(omitted.positions(), []);
    assert_eq!(kept.positions().len(), 1);
    assert_eq!(kept.layout().lines().len(), 1);
}

#[test]
fn an_exact_fit_keeps_the_input_frame_and_costs_nothing() {
    use jlreq_core::{Cluster, ClusterRole, trace::Fact};
    let width = InlineExtent::from_units(8);
    let cluster = Cluster::new(0..3, width).with_role(ClusterRole::Text);
    assert_eq!(cluster.role(), Some(ClusterRole::Text));
    let text = ShapedText::new("日", Size::square(8).unwrap(), Frame::FullEm, [cluster]).unwrap();
    assert_eq!(text.frame(), Frame::FullEm);
    let paragraph = Paragraph::builder(text, width).build().unwrap();
    let mut trace = jlreq_core::trace::Trace::with_categories(Categories::ALL);
    let layout = jlreq_core::compose_traced(&paragraph, &Style::default(), &mut trace).unwrap();
    let line = layout.lines().first().unwrap();
    assert_eq!(line.clusters().first().unwrap().frame(), Frame::FullEm);
    assert_eq!(
        line.clusters().first().unwrap().size(),
        Size::square(8).unwrap()
    );
    let cost = trace
        .events()
        .iter()
        .find_map(|event| {
            if let Fact::SearchCandidate {
                total_cost,
                accepted: true,
                ..
            } = event.fact()
            {
                Some(total_cost)
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(cost.overrun, 0);
    assert_eq!(cost.rest, 0);
}

#[test]
fn a_ruby_run_keeps_distinct_source_and_annotation_coordinates() {
    use jlreq_core::{Cluster, Ruby, RubyKind, RubyRun};
    let reading = ShapedText::new(
        "あ",
        Size::square(4).unwrap(),
        Frame::FullEm,
        [Cluster::new(0..3, InlineExtent::from_units(4))],
    )
    .unwrap();
    let run = RubyRun::new(3..9, 0..3);
    let ruby = Ruby::new(RubyKind::Group, 3..9, reading, [run]).unwrap();
    assert_eq!(ruby.annotation().source(), "あ");
    let part = ruby.runs().first().unwrap();
    assert_eq!(part.base(), 3..9);
    assert_eq!(part.annotation(), 0..3);
    assert_eq!(ruby.kind(), RubyKind::Group);
    assert_eq!(jlreq_core::Construct::ruby(ruby).kind(), "ruby");
}

#[test]
fn a_tab_position_and_illustration_keep_their_measured_units() {
    let position = InlineExtent::from_units(7);
    let stop = jlreq_core::TabStop::new(position, jlreq_core::TabAlignment::End).unwrap();
    assert_eq!(stop.position(), position);
    assert_eq!(stop.alignment(), jlreq_core::TabAlignment::End);
    let size = Size::new(position, BlockExtent::from_units(11)).unwrap();
    assert_eq!(jlreq_core::Illustration::new(size).size(), size);
}

#[test]
fn the_trace_keeps_both_class_numbers_of_a_spacing_rule() {
    use jlreq_core::Cluster;
    let cell = InlineExtent::from_units(8);
    let text = ShapedText::new(
        "日本",
        Size::square(8).unwrap(),
        Frame::FullEm,
        [Cluster::new(0..3, cell), Cluster::new(3..6, cell)],
    )
    .unwrap();
    let paragraph = Paragraph::builder(text, InlineExtent::from_units(16))
        .build()
        .unwrap();
    let mut trace = jlreq_core::trace::Trace::with_categories(Categories::ALL);
    jlreq_core::compose_traced(&paragraph, &Style::default(), &mut trace).unwrap();
    let addresses: Vec<_> = trace
        .events()
        .iter()
        .filter_map(|e| e.jlreq()?.cell())
        .collect();
    assert!(addresses.contains(&("B.1", 19, 19)), "{addresses:?}");
}

const fn offset<A: jlreq_core::Axis>(value: jlreq_core::Offset<A>) -> i32 {
    value.units()
}

const fn length<A: jlreq_core::axis::Axis>(value: jlreq_core::Extent<A>) -> i32 {
    value.units()
}

#[test]
fn both_axis_exports_accept_the_same_typed_coordinates() {
    assert_eq!(
        offset::<jlreq_core::Inline>(jlreq_core::InlineOffset::from_units(3)),
        3
    );
    assert_eq!(
        offset::<jlreq_core::Block>(jlreq_core::BlockOffset::from_units(-7)),
        -7
    );
    assert_eq!(
        length::<jlreq_core::axis::Inline>(InlineExtent::from_units(11)),
        11
    );
    assert_eq!(
        length::<jlreq_core::axis::Block>(BlockExtent::from_units(13)),
        13
    );
}

#[test]
fn placements_preserve_the_identity_of_heading_body_and_note() {
    use jlreq_core::{FootnoteLine, PageElement, PageElementKind};
    let grid = PageGrid::of_cells(8, 4, 8, 1).unwrap();
    let depth = BlockExtent::from_units(8);
    let note =
        FootnoteLine::new(1, InlineExtent::from_units(4), BlockExtent::from_units(4)).unwrap();
    let heading = [depth];
    let placed = grid
        .place_elements(
            WritingMode::HorizontalTb,
            &[
                PageElement::Heading(BlockHeading::new(1).unwrap(), &heading),
                PageElement::Line(depth),
                PageElement::Footnote(note),
            ],
        )
        .unwrap();
    let kinds: Vec<_> = placed.iter().map(jlreq_core::PlacedElement::kind).collect();
    assert!(
        matches!(
            kinds.as_slice(),
            [
                PageElementKind::Heading(0),
                PageElementKind::Line,
                PageElementKind::Footnote(Some(_))
            ]
        ),
        "{kinds:?}"
    );
}
