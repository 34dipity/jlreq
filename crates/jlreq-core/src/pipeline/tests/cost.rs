// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The line-break cost: its arithmetic held to `docs/decisions/line-break-cost.md`, and what that arithmetic makes the search choose.

use alloc::vec::Vec;
use core::ops::Range;

use super::{FixtureError, equal};
use crate::model::{Cluster, Frame, ShapedText, Size};
use crate::paragraph::{Break, Paragraph, Widow};
use crate::pipeline::cost::{
    COST_CEILING, DISCRETIONARY_CHARGE, FORMULA_BEFORE_OPERATOR_CHARGE,
    FORMULA_BEFORE_OTHER_CHARGE, WARICHU_IMBALANCE_CHARGE, WIDOW_SHORTFALL_CHARGE, component_sum,
    cost_sum, line_badness, line_overrun, line_shortfall, repeated_charge,
};
use crate::style::{AdjustmentPreference, Style};
use crate::trace::SearchCost;

/// Which kind of break a fixture offers after a cluster.
#[derive(Debug, Clone, Copy)]
enum Offer {
    /// A break the caller allows.
    Allowed,
    /// A break the caller allows at a cost.
    Discretionary,
    /// A break the caller requires.
    Mandatory,
}

/// A paragraph of ideographs, in the caller's unit.
#[derive(Debug, Clone)]
struct Fixture {
    /// The text.
    source: &'static str,
    /// The em, on both axes.
    em: i32,
    /// Each character's advance.
    advances: Vec<i32>,
    /// The measure.
    extent: i32,
    /// The break offered after each character but the last.
    offers: Vec<Offer>,
    /// The paragraph's widow minimum, if it states one.
    widow: Option<u16>,
}

impl Fixture {
    /// A fixture with no widow minimum.
    fn new(source: &'static str, em: i32, advances: &[i32], extent: i32) -> Self {
        Self {
            source,
            em,
            advances: advances.to_vec(),
            extent,
            offers: Vec::new(),
            widow: None,
        }
    }

    /// The same fixture offering these breaks.
    fn offering(mut self, offers: &[Offer]) -> Self {
        self.offers = offers.to_vec();
        self
    }

    /// The same paragraph with every length multiplied by `scale`.
    fn scaled(&self, scale: i32) -> Result<Self, FixtureError> {
        let times = |length: i32| {
            length
                .checked_mul(scale)
                .ok_or(FixtureError::Missing("the scaled length fits"))
        };
        Ok(Self {
            em: times(self.em)?,
            advances: self
                .advances
                .iter()
                .map(|advance| times(*advance))
                .collect::<Result<_, _>>()?,
            extent: times(self.extent)?,
            ..self.clone()
        })
    }

    /// The validated paragraph.
    fn paragraph(&self) -> Result<Paragraph, FixtureError> {
        let clusters: Vec<Cluster> = self
            .source
            .char_indices()
            .zip(&self.advances)
            .map(|((start, character), advance)| {
                let end = start
                    .checked_add(character.len_utf8())
                    .ok_or(FixtureError::Missing("a byte offset fits"))?;
                Ok(Cluster::new(
                    start..end,
                    crate::axis::InlineExtent::from_units(*advance),
                ))
            })
            .collect::<Result<_, FixtureError>>()?;
        let text = ShapedText::new(self.source, Size::square(self.em)?, Frame::FullEm, clusters)?;
        let breaks =
            self.source
                .char_indices()
                .skip(1)
                .zip(&self.offers)
                .map(|((offset, _), offer)| match offer {
                    Offer::Allowed => Break::allowed(offset),
                    Offer::Discretionary => Break::discretionary(offset),
                    Offer::Mandatory => Break::mandatory(offset),
                });
        let builder = Paragraph::builder(text, crate::axis::InlineExtent::from_units(self.extent))
            .breaks(breaks);
        Ok(match self.widow {
            Some(minimum) => builder.widow(Widow::MinimumClusters(minimum)),
            None => builder,
        }
        .build()?)
    }

    /// The byte ranges of the lines the paragraph is composed into under `style`.
    fn lines(&self, style: &Style) -> Result<Vec<Range<usize>>, FixtureError> {
        Ok(crate::compose(&self.paragraph()?, style)?
            .lines()
            .iter()
            .map(|line| line.range.clone())
            .collect())
    }
}

/// A search cost from its two components.
const fn cost(overrun: u64, rest: u64) -> SearchCost {
    SearchCost { overrun, rest }
}

#[test]
fn a_shortfall_is_counted_in_parts_of_720_to_the_em_rounded_half_up() {
    assert_eq!(
        line_shortfall(0, 1_000),
        0,
        "a line that fits is short by nothing"
    );
    assert_eq!(
        line_shortfall(-5, 1_000),
        0,
        "an overrun is not a shortfall"
    );
    assert_eq!(line_shortfall(1_000, 1_000), 720, "one em");
    assert_eq!(line_shortfall(100, 1_000), 72, "a tenth of an em is exact");
    assert_eq!(line_shortfall(99, 1_000), 71, "71.28 rounds down");
    assert_eq!(line_shortfall(1, 1_000), 1, "0.72 rounds up");
    assert_eq!(line_shortfall(1, 1_440), 1, "exactly a half rounds up");
    assert_eq!(line_shortfall(3, 1_440), 2, "one and a half rounds up");
    assert_eq!(line_shortfall(1, 1_441), 0, "just under a half rounds down");
    assert_eq!(
        line_shortfall(360, 720),
        360,
        "at 720 to the em the count is the shortfall"
    );
}

#[test]
fn a_shortfall_past_a_thousand_ems_counts_as_a_thousand() {
    assert_eq!(line_shortfall(1_000_000, 1_000), 720_000, "a thousand ems");
    assert_eq!(line_shortfall(1_000_001, 1_000), 720_000, "past the cap");
    assert_eq!(line_shortfall(i64::MAX, 1), 720_000, "far past the cap");
    assert_eq!(
        line_shortfall(i64::MAX, i32::MAX),
        720_000,
        "the largest em"
    );
    assert_eq!(
        line_shortfall(2_147_483_647, i32::MAX),
        720,
        "one em at the largest em"
    );
}

#[test]
fn a_shortfall_is_the_same_count_at_every_scale() {
    let shortfalls = (0_i64..3_000).step_by(7).chain([999_999, 1_000_000_000]);
    for shortfall in shortfalls {
        for em in [
            1_i32, 3_i32, 64_i32, 720_i32, 1_000_i32, 1_024_i32, 1_441_i32,
        ] {
            let at_one = line_shortfall(shortfall, em);
            for scale in [2_i32, 3_i32, 64_i32, 1_000_i32] {
                let scaled_em = em.checked_mul(scale).expect("the scaled em fits");
                let scaled_shortfall = shortfall
                    .checked_mul(i64::from(scale))
                    .expect("the scaled shortfall fits");
                assert_eq!(
                    line_shortfall(scaled_shortfall, scaled_em),
                    at_one,
                    "shortfall {shortfall} at {em} to the em, scaled by {scale}"
                );
            }
        }
    }
}

#[test]
fn an_overrun_is_counted_in_full_in_the_paragraph_unit() {
    assert_eq!(line_overrun(0), 0);
    assert_eq!(line_overrun(5), 0);
    assert_eq!(line_overrun(-1), 1);
    assert_eq!(line_overrun(-2_147_483_647), 2_147_483_647);
    assert_eq!(line_overrun(-4_611_686_018_427_387_903), COST_CEILING);
    assert_eq!(line_overrun(-4_611_686_018_427_387_904), COST_CEILING);
    assert_eq!(
        line_overrun(i64::MIN),
        COST_CEILING,
        "a line that cannot be measured"
    );
}

#[test]
fn badness_is_the_square_weighted_by_where_the_line_stands() {
    let least = AdjustmentPreference::LeastAdjustment;
    let even = AdjustmentPreference::EvenTexture;
    assert_eq!(line_badness(10, true, least), 100);
    assert_eq!(line_badness(10, true, even), 100);
    assert_eq!(line_badness(10, false, least), 10_000);
    assert_eq!(line_badness(10, false, even), 20_000);
    assert_eq!(line_badness(0, false, even), 0);
    assert_eq!(line_badness(720_000, false, even), 103_680_000_000_000);
    assert_eq!(line_badness(u64::MAX, false, even), COST_CEILING);
}

#[test]
fn every_charge_is_what_a_non_last_line_short_by_a_stated_amount_costs() {
    let short_by = |parts: u64| line_badness(parts, false, AdjustmentPreference::LeastAdjustment);
    assert_eq!(short_by(720), 51_840_000, "one em");
    assert_eq!(
        DISCRETIONARY_CHARGE, 5_184_000,
        "a tenth of one em short, squared"
    );
    assert!(short_by(227) < DISCRETIONARY_CHARGE && DISCRETIONARY_CHARGE < short_by(228));
    assert_eq!(WARICHU_IMBALANCE_CHARGE, short_by(720), "one em");
    assert_eq!(FORMULA_BEFORE_OPERATOR_CHARGE, short_by(7_200), "ten ems");
    assert_eq!(
        FORMULA_BEFORE_OTHER_CHARGE, 10_368_000_000,
        "twice the operator's"
    );
    assert_eq!(
        WIDOW_SHORTFALL_CHARGE, 51_840_000_000,
        "a thousand squared ems"
    );
}

#[test]
fn sums_stop_at_the_ceiling_whatever_the_order() {
    assert_eq!(COST_CEILING, 4_611_686_018_427_387_903, "2^62 - 1");
    assert_eq!(component_sum(2, 3), 5);
    assert_eq!(component_sum(4_611_686_018_427_387_902, 1), COST_CEILING);
    assert_eq!(component_sum(COST_CEILING, 1), COST_CEILING);
    assert_eq!(component_sum(COST_CEILING, COST_CEILING), COST_CEILING);
    let half = 2_305_843_009_213_693_951_u64;
    let terms = [half, half, 7, 11];
    let forward = terms.iter().fold(0, |sum, term| component_sum(sum, *term));
    let backward = terms
        .iter()
        .rev()
        .fold(0, |sum, term| component_sum(sum, *term));
    assert_eq!(forward, COST_CEILING);
    assert_eq!(backward, COST_CEILING);
    assert_eq!(
        cost_sum(cost(1, COST_CEILING), cost(2, 1)),
        cost(3, COST_CEILING)
    );
    assert_eq!(repeated_charge(3, WARICHU_IMBALANCE_CHARGE), 155_520_000);
    let largest_count = match u64::try_from(usize::MAX) {
        Ok(value) => value,
        Err(_) => u64::MAX,
    };
    assert_eq!(
        repeated_charge(usize::MAX, WARICHU_IMBALANCE_CHARGE),
        u64::try_from(
            (u128::from(largest_count) * u128::from(WARICHU_IMBALANCE_CHARGE))
                .min(u128::from(COST_CEILING)),
        )
        .expect("the cost ceiling fits u64")
    );
    assert_eq!(repeated_charge(usize::MAX, COST_CEILING), COST_CEILING);
    assert_eq!(
        repeated_charge(65_535, WIDOW_SHORTFALL_CHARGE),
        3_397_334_400_000_000
    );
}

#[test]
fn any_overrun_outweighs_everything_else_a_cost_can_hold() {
    assert!(cost(1, 0) > cost(0, COST_CEILING));
    assert!(cost(2, 0) > cost(1, COST_CEILING));
    assert!(cost(1, 1) > cost(1, 0));
}

#[test]
fn a_loose_line_is_taken_over_an_overrun() {
    let style = Style::default();
    let near =
        Fixture::new("亜以", 1_000, &[6_000_i32, 4_010_i32], 10_000).offering(&[Offer::Allowed]);
    assert_eq!(
        near.lines(&style).expect("near fixture composes"),
        [0_usize..3, 3..6]
    );

    let far = Fixture::new("亜以宇江", 1_000, &[1_000_000_001_i32; 4], 2_000_000_000)
        .offering(&[Offer::Allowed; 3]);
    assert_eq!(
        far.lines(&style).expect("far fixture composes"),
        [0_usize..3, 3..6, 6..9, 9..12],
        "three lines each short by a million ems cost less than two lines past the measure by two units"
    );
}

#[test]
fn the_arrangement_that_runs_least_far_past_the_measure_wins() {
    let wide = Fixture::new("亜以宇", 1_000, &[i32::MAX; 3], 1_000).offering(&[Offer::Allowed; 2]);
    let composed = crate::compose(
        &wide.paragraph().expect("valid wide paragraph"),
        &Style::default(),
    )
    .expect("the fixture composes");
    let ranges: Vec<Range<usize>> = composed
        .lines()
        .iter()
        .map(|line| line.range.clone())
        .collect();
    assert_eq!(
        ranges,
        [0_usize..3, 3..6, 6..9],
        "no line takes a second cluster past the measure"
    );
    assert!(
        composed
            .lines()
            .iter()
            .all(|line| line.inline_extent.units() == i32::MAX),
        "each line reports the whole of its width"
    );
}

#[test]
fn a_widow_is_never_bought_with_an_overrun() {
    let widowed = Fixture {
        widow: Some(2),
        ..Fixture::new("亜以宇", 1_000, &[500_i32, 1_500_i32, 600_i32], 2_000)
            .offering(&[Offer::Allowed; 2])
    };
    let layout = crate::compose(
        &widowed.paragraph().expect("valid widowed paragraph"),
        &Style::default(),
    )
    .expect("the fixture composes");
    let ranges: Vec<Range<usize>> = layout
        .lines()
        .iter()
        .map(|line| line.range.clone())
        .collect();
    assert_eq!(
        ranges,
        [0_usize..6, 6..9],
        "the only two lines whose last holds two clusters run past the measure"
    );
    let codes: Vec<&str> = layout
        .diagnostics()
        .iter()
        .map(crate::Diagnostic::code)
        .collect();
    assert_eq!(codes, ["layout.widow"]);
}

#[test]
fn a_first_arrangement_that_stands_is_reported_with_the_costs_that_chose_it() {
    let widowed = Fixture {
        widow: Some(2),
        ..Fixture::new("亜以宇", 1_000, &[500_i32, 1_500_i32, 600_i32], 2_000)
            .offering(&[Offer::Allowed; 2])
    };
    let mut trace = crate::trace::Trace::with_categories(crate::trace::Categories::SEARCH);
    crate::compose_traced(
        &widowed.paragraph().expect("valid widowed paragraph"),
        &Style::default(),
        &mut trace,
    )
    .expect("the fixture composes");
    let edges: Vec<SearchCost> = trace
        .events()
        .iter()
        .filter_map(|event| {
            if let crate::trace::Fact::LineChosen { edge_cost, .. } = *event.fact() {
                Some(edge_cost)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        edges,
        [cost(0, 0), cost(0, 1_016_064)],
        "the last line 1,400 short costs 1,008 squared, and no widow charge, since the second search was not taken"
    );
}

/// Advances between a quarter and one and a half ems of a thousand, a different sequence for each seed.
fn spread(seed: usize, count: usize) -> Vec<i32> {
    [250_i32, 500_i32, 750_i32, 1_000_i32, 1_250_i32]
        .iter()
        .cycle()
        .skip(seed)
        .step_by(2)
        .take(count)
        .copied()
        .collect()
}

/// Every paragraph the scale test composes: the published cases' inputs, and mixed prose with punctuation and every kind of break.
fn scale_fixtures() -> Vec<Fixture> {
    let mut fixtures = Vec::from([
        Fixture::new("亜以宇", 1_000, &[800_i32, 200_i32, 800_i32], 1_000)
            .offering(&[Offer::Allowed, Offer::Discretionary]),
        Fixture::new("亜以宇", 1_000, &[11_900_i32, 1_i32, 500_i32], 12_000)
            .offering(&[Offer::Allowed; 2]),
        Fixture::new("亜以", 1_000, &[6_000_i32, 4_010_i32], 10_000).offering(&[Offer::Allowed]),
    ]);
    let offers = [
        Offer::Allowed,
        Offer::Discretionary,
        Offer::Allowed,
        Offer::Allowed,
        Offer::Mandatory,
        Offer::Allowed,
        Offer::Discretionary,
        Offer::Allowed,
        Offer::Allowed,
        Offer::Allowed,
    ];
    let source = "日本、語「組」版。字文";
    for (seed, extent) in (0..10).zip((2_000_i32..).step_by(250)) {
        fixtures.push(
            Fixture::new(source, 1_000, &spread(seed, source.chars().count()), extent)
                .offering(&offers),
        );
    }
    fixtures
}

/// Hold `fixture` to breaking the same way under `style` at every scale the test tries.
fn assert_scale_free(fixture: &Fixture, style: &Style) -> Result<(), FixtureError> {
    let at_one = fixture.lines(style)?;
    for scale in [2_i32, 64_i32, 1_000_i32] {
        equal(
            &fixture.scaled(scale)?.lines(style)?,
            &at_one,
            alloc::format!("{fixture:?} scaled by {scale}"),
        )?;
    }
    Ok(())
}

/// Both answers `adjustment.preference` publishes.
///
/// The `match` beside the list stops compiling when a third answer is added, so the list cannot fall behind the enum.
fn preferences() -> [AdjustmentPreference; 2] {
    let answers = [
        AdjustmentPreference::LeastAdjustment,
        AdjustmentPreference::EvenTexture,
    ];
    for answer in answers {
        match answer {
            AdjustmentPreference::LeastAdjustment | AdjustmentPreference::EvenTexture => {},
        }
    }
    answers
}

#[test]
fn the_unit_a_paragraph_is_stated_in_changes_no_break() {
    for profile in [
        Style::jlreq_2020(),
        Style::book_2020(),
        Style::newspaper_2020(),
    ] {
        for preference in preferences() {
            let style = profile
                .to_builder()
                .adjustment_preference(preference)
                .build()
                .expect("a valid style");
            for fixture in scale_fixtures() {
                assert_scale_free(&fixture, &style)
                    .expect("all fixture scales preserve line ranges");
            }
        }
    }
}
