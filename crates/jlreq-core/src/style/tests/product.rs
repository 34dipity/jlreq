// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check every combination of the published policy choices.

use super::super::StyleBuilder;
use super::{EVERY_ANSWER, Style};
use crate::tests::FixtureError;
use alloc::format;
use core::ops::Range;

type Answers = [(&'static str, &'static str); Style::QUESTIONS];

const GROUPED: &str = "style.very-strict-grouped-numeral";
const RELAXATION: &str = "style.very-strict-relaxation";

#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    accepted: usize,
    grouped_numeral: usize,
    relaxation: usize,
}

fn refusal(answers: &Answers) -> Option<&'static str> {
    if !answers.contains(&("kinsoku.level", "very-strict")) {
        return None;
    }
    if answers.contains(&("kinsoku.grouped_numeral_before_western", "breakable")) {
        return Some(GROUPED);
    }
    answers
        .contains(&("kinsoku.relaxation_mechanism", "reclassify"))
        .then_some(RELAXATION)
}

#[derive(Default)]
struct Product {
    selected: Answers,
    next: usize,
    counts: Counts,
}

impl Product {
    fn check(&mut self, builder: StyleBuilder, domain: Range<usize>) -> Result<(), FixtureError> {
        let base = domain.start;
        if domain.len() != 1 || self.next != base {
            return Err(format!("style {domain:?}, expected index {}", self.next).into());
        }
        let actual = core::hint::black_box(builder).build();
        let expected = refusal(&self.selected);
        let code = match &actual {
            Ok(_) => None,
            Err(error) => Some(error.code()),
        };
        if code != expected {
            return Err(format!(
                "kinsoku.level #{base} {:?}, expected {expected:?}, got {code:?}, rerun just conform-styles",
                self.selected
            ).into());
        }
        let count = match actual {
            Ok(style) => {
                if style.answers() != self.selected {
                    return Err(format!(
                        "style #{base} expected {:?}, got {:?}, rerun just conform-styles",
                        self.selected,
                        style.answers()
                    )
                    .into());
                }
                &mut self.counts.accepted
            },
            Err(error) if error.code() == GROUPED => &mut self.counts.grouped_numeral,
            Err(_) => &mut self.counts.relaxation,
        };
        *count = count.checked_add(1).ok_or("style count overflow")?;
        self.next = self.next.checked_add(1).ok_or("style ordinal overflow")?;
        Ok(())
    }

    fn visit(
        &mut self,
        builder: StyleBuilder,
        depth: usize,
        domain: Range<usize>,
    ) -> Result<(), FixtureError> {
        let Some(&(name, values)) = EVERY_ANSWER.get(depth) else {
            return self.check(builder, domain);
        };
        let stride = domain
            .len()
            .checked_div(values.len())
            .ok_or("empty choice")?;
        let next = depth.checked_add(1).ok_or("question count overflow")?;
        for (digit, &value) in values.iter().enumerate() {
            let offset = digit.checked_mul(stride).ok_or("style stride overflow")?;
            let ordinal = domain
                .start
                .checked_add(offset)
                .ok_or("style index overflow")?;
            *self.selected.get_mut(depth).ok_or("unknown question")? = (name, value);
            let changed = builder.answer(name, value).map_err(|error| {
                format!("style #{ordinal} {name}={value} should be permitted, got {error}, rerun just conform-styles")
            })?;
            let stop = ordinal.checked_add(stride).ok_or("style range overflow")?;
            self.visit(changed, next, ordinal..stop)?;
        }
        Ok(())
    }
}

#[test]
#[ignore = "just conform-styles checks all 169869312 combinations in release mode"]
fn every_style_has_the_required_outcome() {
    let total: usize = EVERY_ANSWER
        .iter()
        .map(|(_, values)| values.len())
        .product();
    assert_eq!(total, 169_869_312);
    let mut product = Product::default();
    product
        .visit(Style::builder(), 0, 0..total)
        .expect("published style product");
    assert_eq!(product.next, total);
    assert_eq!(
        product.counts,
        Counts {
            accepted: 138_018_816,
            grouped_numeral: 21_233_664,
            relaxation: 10_616_832,
        }
    );
}
