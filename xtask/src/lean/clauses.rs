// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keep the premises of the line composition proofs attached to the dated Note.
//! A changed passage requires interpretation before the proof can count for it.

use super::catalogue::{CATALOGUE, Entry};

pub(super) const RESOLUTION: &str = "docs/adr/0007-two-scalars-and-the-fixed-point-unit.md";

fn independent_ceilings(decision: &str) -> bool {
    decision.contains("is ⌈*E* × *u* / 720⌉.")
        && decision.contains("Each stated amount is resolved independently.")
}

pub(crate) const LINE_START: [u8; 10] = [2, 3, 4, 5, 6, 7, 9, 10, 11, 29];
pub(crate) const LINE_END: [u8; 2] = [1, 28];

fn links(entries: &[Entry], theorem: &str, address: &str, model: &str) -> bool {
    let (rust, vectors) = match model {
        "monoLeading" => ("ruby_reading_plan", "ruby_reading_plan.tsv"),
        "sentenceEnd" => ("compose", "sentence_wrap.tsv"),
        "repeatedSource" => ("repeat_line_heads", "iteration_source.tsv"),
        "bookCommaGap" => ("compose", "book_comma_gap.tsv"),
        "finalDot" => ("compose", "final_dot.tsv"),
        "dotSteps" => ("append_table_reduction_sites", "dot_spacing.tsv"),
        "interiorSpace" => ("table_one_space_components", "dot_spacing.tsv"),
        "unadjustedEnd" => ("line_end_space_after", "line_end.tsv"),
        "tableOne" | "components" => ("table_one_space_components", "appendix_tables.tsv"),
        "tableTwo" => ("table_two_cell", "appendix_tables.tsv"),
        "reduction" | "note" => ("reduction_cell", "appendix_tables.tsv"),
        "expansion" => ("expansion_cell", "appendix_tables.tsv"),
        "layoutUnits" => ("scale_spec_units", "appendix_tables.tsv"),
        "breakClass" => ("reclassified_break_class", "break_class.tsv"),
        "exception" => match theorem {
            "Jlreq.LineComposition.same_kind_scope" => ("c_3_relaxes_boundary", "kinsoku.tsv"),
            "Jlreq.LineComposition.common_priority" => ("common_prohibition", "kinsoku.tsv"),
            "Jlreq.LineComposition.western_word" => ("class_pair_allows_break", "kinsoku.tsv"),
            _ => return false,
        },
        _ => return false,
    };
    entries.iter().any(|entry| {
        entry.name == theorem
            && entry.spec == address
            && entry.model == format!("{}.{model}", entry.module)
            && entry.vectors == vectors
            && entry.rust == rust
    })
}

pub(super) fn rounding(decision: &str, entries: &[Entry]) -> Vec<String> {
    let mut violations = Vec::new();
    if !independent_ceilings(decision) {
        violations.push(format!(
            "{RESOLUTION} no longer requires independent ceilings"
        ));
    }
    let rounding = "Jlreq.Appendix.least_units";
    if !links(entries, rounding, RESOLUTION, "layoutUnits") {
        violations.push(format!(
            "{CATALOGUE} must connect {rounding} to {RESOLUTION}"
        ));
    }
    violations
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_rounding_convention_is_the_project_decision() {
        let text = include_str!("../../../docs/adr/0007-two-scalars-and-the-fixed-point-unit.md");
        assert!(super::independent_ceilings(text));
        assert!(!super::independent_ceilings(&text.replace('⌈', "⌊")));
        assert!(!super::independent_ceilings(
            &text.replace("independently", "in aggregate")
        ));
    }
}
