// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A document shares one core-operation budget across its paragraphs.

use std::sync::Arc;

use jlreq::{
    Alignment, DocumentBuilder, FontLibrary, LayoutEngine, LayoutError, LayoutOptions,
    ParagraphStyle, Resource, ResourceLimits, TextLayout, WritingMode,
};

mod boundary_support;

use boundary_support::FixtureError;

const LINE_EXTENT: f32 = 256.0;
const FONT_SIZE: f32 = 32.0;
const ONE_TRANSITION: usize = 1;
const TWO_TRANSITIONS: usize = 2;
const THREE_TRANSITIONS: usize = 3;

fn fonts() -> Result<FontLibrary, FixtureError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(
        font_test_data::NOTOSERIF_AUTOHINT_SHAPING,
    ))?;
    Ok(fonts)
}

fn options(mode: WritingMode, operations: usize) -> Result<LayoutOptions, LayoutError> {
    Ok(LayoutOptions::try_new(LINE_EXTENT, FONT_SIZE)?
        .with_writing_mode(mode)
        .with_limits(ResourceLimits::default().with_max_core_operations(operations)))
}

fn expect_core_limit(
    actual: Result<TextLayout, LayoutError>,
    limit: usize,
    observed: usize,
) -> Result<(), FixtureError> {
    match actual {
        Err(LayoutError::ResourceLimit {
            resource: Resource::CoreOperations,
            limit: actual_limit,
            observed: actual_observed,
        }) if actual_limit == limit && actual_observed == observed => Ok(()),
        Err(error) => Err(FixtureError::Mismatch(format!(
            "expected document core-operation limit {limit}, observed {observed}, got {error:?}"
        ))),
        Ok(layout) => Err(FixtureError::Mismatch(format!(
            "expected document core-operation limit {limit}, observed {observed}, but {} lines were produced",
            layout.lines().len()
        ))),
    }
}

#[test]
fn core_operation_budget_is_shared_by_all_paragraphs_in_one_call() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let mut engine = LayoutEngine::new();
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        engine.layout("f", &fonts, options(mode, ONE_TRANSITION)?)?;
        expect_core_limit(
            engine.layout("f\nf", &fonts, options(mode, ONE_TRANSITION)?),
            ONE_TRANSITION,
            TWO_TRANSITIONS,
        )?;
    }
    Ok(())
}

#[test]
fn traced_calls_share_the_budget_and_reusing_an_engine_starts_a_fresh_budget()
-> Result<(), FixtureError> {
    let fonts = fonts()?;
    let mut engine = LayoutEngine::new();
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        let mut trace = jlreq::trace::DocumentTrace::new();
        trace.set_max_events(0);
        expect_core_limit(
            engine.layout_traced(
                "f\nf",
                jlreq::LayoutContext::new(&fonts, options(mode, ONE_TRANSITION)?),
                &mut trace,
            ),
            ONE_TRANSITION,
            TWO_TRANSITIONS,
        )?;
        engine.layout("f", &fonts, options(mode, ONE_TRANSITION)?)?;
        engine.layout("f\nf", &fonts, options(mode, TWO_TRANSITIONS)?)?;
        expect_core_limit(
            engine.layout("f\nf\nf", &fonts, options(mode, TWO_TRANSITIONS)?),
            TWO_TRANSITIONS,
            THREE_TRANSITIONS,
        )?;
        engine.layout("f", &fonts, options(mode, ONE_TRANSITION)?)?;
    }
    Ok(())
}

#[test]
fn blank_paragraphs_do_not_spend_core_operations() -> Result<(), FixtureError> {
    let fonts = fonts()?;
    let mut engine = LayoutEngine::new();
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        for source in ["", "\n", "\n\n", "\r\n\r\n"] {
            engine.layout(source, &fonts, options(mode, 0)?)?;
        }
        engine.layout("\nf\n", &fonts, options(mode, ONE_TRANSITION)?)?;
        expect_core_limit(
            engine.layout("f\n\nf", &fonts, options(mode, ONE_TRANSITION)?),
            ONE_TRANSITION,
            TWO_TRANSITIONS,
        )?;
    }
    Ok(())
}

#[test]
fn paragraph_overrides_do_not_restart_the_document_budget() -> Result<(), FixtureError> {
    const SOURCE: &str = "f\nf";
    let fonts = fonts()?;
    let mut document = DocumentBuilder::new(SOURCE);
    document.paragraph_style(
        0..1,
        ParagraphStyle::new()
            .with_line_extent(LINE_EXTENT)?
            .with_alignment(Alignment::End),
    )?;
    document.paragraph_style(
        2..SOURCE.len(),
        ParagraphStyle::new()
            .with_style(jlreq::Style::book_2020())
            .with_first_line_indent(FONT_SIZE)?,
    )?;
    let document = document.build()?;
    let mut engine = LayoutEngine::new();
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        expect_core_limit(
            engine.layout_document(&document, &fonts, options(mode, ONE_TRANSITION)?),
            ONE_TRANSITION,
            TWO_TRANSITIONS,
        )?;
        engine.layout_document(&document, &fonts, options(mode, TWO_TRANSITIONS)?)?;
    }
    Ok(())
}

#[test]
fn special_element_inspections_are_charged_with_prior_paragraph_work() -> Result<(), FixtureError> {
    const SOURCE: &str = "f\nf";
    const COMPLETE_WORK: usize = 4;
    const INSUFFICIENT_WORK: usize = COMPLETE_WORK - 1;
    let fonts = fonts()?;
    let mut document = DocumentBuilder::new(SOURCE);
    document.formula(2..SOURCE.len())?;
    let document = document.build()?;
    let mut engine = LayoutEngine::new();
    for mode in [WritingMode::HorizontalTb, WritingMode::VerticalRl] {
        expect_core_limit(
            engine.layout_document(&document, &fonts, options(mode, INSUFFICIENT_WORK)?),
            INSUFFICIENT_WORK,
            COMPLETE_WORK,
        )?;
        engine.layout_document(&document, &fonts, options(mode, COMPLETE_WORK)?)?;
    }
    Ok(())
}

#[test]
fn composer_reports_charged_work_after_success_refusal_and_empty_reuse() -> Result<(), FixtureError>
{
    use jlreq::core::{
        Cluster, Composer, CompositionLimits, CompositionResource, Frame, InlineExtent, Paragraph,
        ShapedText, Size,
    };

    const EM: i32 = 1_000;
    let size = Size::square(EM).map_err(LayoutError::from)?;
    let text = ShapedText::new(
        "f",
        size,
        Frame::Proportional,
        [Cluster::new(0..1, InlineExtent::from_units(EM))],
    )
    .map_err(LayoutError::from)?;
    let paragraph = Paragraph::builder(text, InlineExtent::from_units(EM))
        .build()
        .map_err(LayoutError::from)?;
    let limits = CompositionLimits::DEFAULT.with_max_search_transitions(ONE_TRANSITION);
    let mut composer = Composer::with_limits(limits);
    let mut observed_work = vec![composer.search_transitions()];
    composer
        .compose(&paragraph, &jlreq::Style::default())
        .map_err(LayoutError::from)?;
    observed_work.push(composer.search_transitions());

    composer.set_limits(limits.with_max_search_transitions(0));
    match composer.compose(&paragraph, &jlreq::Style::default()) {
        Err(error)
            if error.resource_limit()
                == Some((CompositionResource::SearchTransitions, 0, ONE_TRANSITION)) => {},
        Err(error) => {
            return Err(FixtureError::Mismatch(format!(
                "expected a zero-budget transition refusal, observed {error:?}"
            )));
        },
        Ok(_) => {
            return Err(FixtureError::Mismatch(
                "expected a zero-budget transition refusal, but composition succeeded".into(),
            ));
        },
    }
    observed_work.push(composer.search_transitions());
    composer.set_limits(limits);
    composer
        .compose(&paragraph, &jlreq::Style::default())
        .map_err(LayoutError::from)?;
    observed_work.push(composer.search_transitions());

    let empty = ShapedText::new("", size, Frame::Proportional, []).map_err(LayoutError::from)?;
    let empty = Paragraph::builder(empty, InlineExtent::from_units(EM))
        .build()
        .map_err(LayoutError::from)?;
    composer
        .compose(&empty, &jlreq::Style::default())
        .map_err(LayoutError::from)?;
    observed_work.push(composer.search_transitions());
    let expected_work = [0, ONE_TRANSITION, 0, ONE_TRANSITION, 0];
    if observed_work != expected_work {
        return Err(FixtureError::Mismatch(format!(
            "charged work across constructor, success, refusal, reuse and empty input: observed {observed_work:?}, expected {expected_work:?}"
        )));
    }
    Ok(())
}
