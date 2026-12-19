// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reuse one composer, handle a typed resource error, and continue composing afterward.

use jlreq_core::{
    Cluster, Composer, CompositionLimits, CompositionResource, Frame, Paragraph, ShapedText, Size,
    Style,
};

const EXPECTED_LINE_COUNT: usize = 1;

fn paragraph(source: &str) -> Result<Paragraph, jlreq_core::InputError> {
    let mut scalars = source.char_indices();
    let clusters = std::iter::from_fn(|| {
        let (start, _) = scalars.next()?;
        Some(Cluster::new(
            start..scalars.offset(),
            jlreq_core::InlineExtent::from_units(1_000),
        ))
    });
    let text = ShapedText::new(source, Size::square(1_000)?, Frame::FullEm, clusters)?;
    Paragraph::builder(text, jlreq_core::InlineExtent::from_units(4_000)).build()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let first = paragraph("日本")?;
    let second = paragraph("組版")?;
    let mut composer = Composer::new();
    let first_layout = composer.compose(&first, &Style::jlreq_2020())?;
    let second_layout = composer.compose(&second, &Style::book_2020())?;
    for (name, layout) in [("first", first_layout), ("second", second_layout)] {
        if layout.lines().len() != EXPECTED_LINE_COUNT {
            return Err(format!(
                "{name}: expected one line, observed {}",
                layout.lines().len()
            )
            .into());
        }
    }

    composer.set_limits(CompositionLimits::default().with_max_clusters(1));
    let Err(error) = composer.compose(&first, &Style::jlreq_2020()) else {
        return Err("the two-cluster paragraph unexpectedly fit its configured limit".into());
    };
    if error.code() != "compose.cluster-limit" {
        return Err(format!("expected compose.cluster-limit, observed {}", error.code()).into());
    }
    let expected_limit = Some((CompositionResource::Clusters, 1, 2));
    if error.resource_limit() != expected_limit {
        return Err(format!(
            "expected {expected_limit:?}, observed {:?}",
            error.resource_limit()
        )
        .into());
    }

    composer.set_limits(CompositionLimits::default());
    let repaired = composer.compose(&first, &Style::jlreq_2020())?;
    if repaired.lines().len() != EXPECTED_LINE_COUNT {
        return Err(format!(
            "repaired: expected one line, observed {}",
            repaired.lines().len()
        )
        .into());
    }
    Ok(())
}
