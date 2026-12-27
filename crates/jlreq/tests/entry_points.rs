// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How a caller starts a layout, a trace, a region plan, and a document.

use std::sync::Arc;

use jlreq::trace::DocumentTrace;
use jlreq::{
    Document, DocumentBuilder, FontLibrary, FontSize, GridCounts, LayoutEngine, LayoutError,
    LayoutOptions, LineExtent, OptionKind, PageFormat, RegionPlan, TextLayout,
};

const TEXT: &str = "日本語の組版";

fn fonts() -> Result<FontLibrary, LayoutError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    Ok(fonts)
}

/// The option that each division refuses, for a layout without text and a layout of one page.
fn refused_options() -> Result<Vec<Option<OptionKind>>, LayoutError> {
    let counts = GridCounts {
        characters_per_line: 4,
        lines_per_column: 2,
        columns: 1,
    };
    let options = LayoutOptions::for_pages(PageFormat::try_new(FontSize::try_new(16.0)?, counts)?);
    let plan = RegionPlan::builder(64.0)?.build()?;
    let mut refused = Vec::new();
    for text in ["", TEXT] {
        let layout = jlreq::layout(text, &fonts()?, options.clone())?;
        for flow in [
            layout.flow(&plan),
            layout.flow_breaking_before(&plan, &[0_usize]),
        ] {
            refused.push(
                if let Err(LayoutError::InvalidOption { option, .. }) = flow {
                    Some(option)
                } else {
                    None
                },
            );
        }
    }
    Ok(refused)
}

/// The layouts of a plain call and of a traced call, and the count of recorded decisions.
fn layouts() -> Result<(TextLayout, TextLayout, usize), LayoutError> {
    let options = LayoutOptions::new(LineExtent::try_new(64.0)?, FontSize::try_new(16.0)?);
    let mut engine = LayoutEngine::new();
    let mut trace = DocumentTrace::new();
    let traced = engine
        .traced(&mut trace)
        .layout(TEXT, &fonts()?, options.clone())?;
    let plain = engine.layout(TEXT, &fonts()?, options)?;
    Ok((plain, traced, trace.events().len()))
}

#[test]
fn a_traced_text_has_the_layout_of_a_plain_call() {
    let (plain, traced, decisions) = layouts().expect("the text fits the extent");
    assert_eq!(plain, traced);
    assert_ne!(decisions, 0);
}

/// Two documents of one builder, the document of a chain, and the document after a change.
fn documents() -> Result<[Document; 4], LayoutError> {
    let mut builder = DocumentBuilder::new(TEXT);
    builder.group_ruby(0..6, "にほん")?;
    let first = builder.build()?;
    let second = builder.build()?;
    let chained = DocumentBuilder::new(TEXT)
        .group_ruby(0..6, "にほん")?
        .build()?;
    let changed = builder.mandatory_break(6)?.build()?;
    Ok([first, second, chained, changed])
}

#[test]
fn a_builder_keeps_its_content_and_ends_a_chain() {
    let [first, second, chained, changed] = documents().expect("each setter fits the text");
    assert!(matches!(
        first.construct(0),
        Some(jlreq::InlineConstruct::Ruby {
            kind: jlreq::RubyKind::Group,
            annotation: "にほん",
            runs: [],
            ..
        })
    ));
    assert_eq!(first, second);
    assert_eq!(first, chained);
    assert_ne!(first, changed);
}

#[test]
fn a_layout_with_pages_refuses_a_region_plan() {
    let refused = refused_options().expect("both layouts fit the page grid");
    assert_eq!(refused, [Some(OptionKind::PageFormat); 4]);
}
