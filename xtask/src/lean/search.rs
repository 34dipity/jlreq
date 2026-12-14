// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Read the candidate order, the pruning predicate and the two-pass replacement rule.
//!
//! All ranks here are reachable candidates with nonnegative widths on a regular line.
//! The minimum applies to the predecessors offered at one endpoint.

use super::center::{Error, definitions, primitives, required};
use super::{Entry, Tree};
use crate::smt;

const ROOT: &str = "crates/jlreq-core/src/lib.rs";
const MODEL: &str = "proofs/lean/Jlreq/Search.lean";
const TRACE: &str = "crates/jlreq-core/src/trace.rs";
const PIPELINE: &str = "crates/jlreq-core/src/pipeline.rs";
const SEARCH: &str = "crates/jlreq-core/src/pipeline/search.rs";
const COST: &str = "crates/jlreq-core/src/pipeline/cost.rs";
const COMPOSER: &str = "crates/jlreq-core/src/pipeline/composition.rs";

pub(super) fn check(tree: &Tree, entries: &[Entry]) -> Result<(), Error> {
    if !tree.paths.contains(ROOT) && !tree.paths.contains(MODEL) {
        return Ok(());
    }
    for (suffix, binding) in [
        ("minimum", "search_candidate_precedes"),
        ("tie", "search_candidate_precedes"),
        ("pruning", "search_lower_bound_exceeds"),
        ("same_lines", "buy_off_a_widow"),
    ] {
        let name = format!("Jlreq.Search.{suffix}");
        if !entries
            .iter()
            .any(|entry| entry.name == name && entry.rust == binding)
        {
            return Err(Error::Missing(name));
        }
    }
    for module in ["search", "cost", "composition"] {
        smt::core_module_link(required(tree, PIPELINE)?, module)
            .map_err(|error| Error::Syntax(error.to_string()))?;
    }
    primitives(required(tree, TRACE)?, ORDER)?;
    primitives(required(tree, COST)?, OVERRUN)?;
    primitives(required(tree, COMPOSER)?, WIDOW)?;
    let search = required(tree, SEARCH)?;
    for comparison in ["<", ">"] {
        if primitives(search, &CANDIDATES.replace("COMPARE", comparison)).is_ok() {
            let projection = TERMS.replace("COMPARE", comparison);
            return definitions(tree, MODEL, "Search", &projection);
        }
    }
    Err(Error::Unsupported("candidate comparison or overrun bound"))
}

const TERMS: &str = "def precedes (a b : Nat × Nat × Nat) : Bool :=
  decide (a.1 COMPARE b.1 ∨ (a.1 = b.1 ∧
    (a.2.1 COMPARE b.2.1 ∨ (a.2.1 = b.2.1 ∧ a.2.2 COMPARE b.2.2))))

def best (head : Nat × Nat × Nat) (tail : List (Nat × Nat × Nat)) : Nat × Nat × Nat :=
  tail.foldl (fun old c => if precedes c old then c else old) head

def stop (width available best : Nat) : Bool :=
  decide (width > available ∧ min (width - available) (2 ^ 62 - 1) > best)

def replace (natural bought minimum last : Nat) : Bool :=
  decide (bought = natural ∧ last ≥ minimum)";

const ORDER: &str = r"
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[non_exhaustive]
pub struct SearchCost {
    /// How far the lines run past the measure, added up, in the paragraph's own length unit.
    pub overrun: u64,
    /// Everything else the lines are charged: how far each falls short of the measure, squared and weighted, and the charges for a discretionary break, a divided warichu (割注), a divided formula and a widow, in units of 1/518,400 of a squared em.
    pub rest: u64,
}
";

const OVERRUN: &str = r"
pub(super) const COST_CEILING: u64 = 4_611_686_018_427_387_903;
pub(super) fn line_overrun(delta: i64) -> u64 {
    match u64::try_from(delta) {
        Ok(_) => 0,
        Err(_) => delta.unsigned_abs().min(COST_CEILING),
    }
}
";

const CANDIDATES: &str = r"
pub(super) fn search_candidate_precedes(cost: SearchCost, start: usize, current: Node) -> bool {
    (cost, start) COMPARE (current.cost, current.previous)
}

pub(super) fn search_lower_bound_exceeds(
    minimum_width: i64,
    available: i64,
    best_cost: SearchCost,
) -> bool {
    minimum_width > available
        && line_overrun(available.saturating_sub(minimum_width)) > best_cost.overrun
}
";

const WIDOW: &str = r"
impl Composer {
    fn buy_off_a_widow(
        &mut self,
        paragraph: &Paragraph,
        style: &Style,
        trace: &mut Trace,
    ) -> Result<(), ComposeError> {
        let Widow::MinimumClusters(minimum) = paragraph.widow else {
            return Ok(());
        };
        if self.widow_is_satisfied(paragraph) {
            return Ok(());
        }
        let natural_clusters = self.last_line_clusters(paragraph);
        let natural = core::mem::take(&mut self.chosen);
        core::mem::swap(&mut self.nodes, &mut self.natural_nodes);
        self.search(ParagraphInput { paragraph, style }, trace, paragraph.widow)?;
        self.backtrack();
        let bought_clusters = self.last_line_clusters(paragraph);
        let bought = self.chosen.len() == natural.len() && self.widow_is_satisfied(paragraph);
        if trace.wants(Categories::WIDOW) {
            trace.push(
                Site::paragraph(
                    0..paragraph.text.clusters().len(),
                    0..paragraph.text.source().len(),
                ),
                Fact::WidowPass {
                    minimum: usize::from(minimum),
                    natural_clusters,
                    natural_lines: natural.len().saturating_sub(1),
                    bought_clusters,
                    bought_lines: self.chosen.len().saturating_sub(1),
                    bought,
                },
            );
        }
        if bought {
            return Ok(());
        }
        self.chosen = natural;
        core::mem::swap(&mut self.nodes, &mut self.natural_nodes);
        Ok(())
    }
    fn widow_is_satisfied(&self, paragraph: &Paragraph) -> bool {
        let Widow::MinimumClusters(minimum) = paragraph.widow else {
            return true;
        };
        let Some(last) = self.chosen.len().checked_sub(2) else {
            return true;
        };
        let start = self.candidates[self.chosen[last]].offset;
        let end = self.candidates[self.chosen[last.saturating_add(1)]].offset;
        let count = cluster_index_at_or_after(paragraph, end)
            .saturating_sub(cluster_index_at_or_after(paragraph, start));
        count >= usize::from(minimum)
    }
}
";
