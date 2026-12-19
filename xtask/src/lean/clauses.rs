// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keep the premises of the line composition proofs attached to the dated Note.
//! A changed passage requires interpretation before the proof can count for it.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use super::catalogue::{self, CATALOGUE, Entry};

type Prose = BTreeMap<String, [String; 2]>;

pub(super) const SNAPSHOT: &str = "spec/snapshot/index.html";
pub(super) const RESOLUTION: &str = "docs/adr/0007-two-scalars-and-the-fixed-point-unit.md";
pub(super) const TAB_POLICY: &str = "docs/decisions/tab-line-correspondence.md";
pub(super) const LINE_COST: &str = "docs/decisions/line-break-cost.md";

fn independent_ceilings(decision: &str) -> bool {
    decision.contains("is ⌈*E* × *u* / 720⌉.")
        && decision.contains("Each stated amount is resolved independently.")
}

fn pair_keys(source: &str) -> bool {
    let Some((_, tail)) = source.split_once(r#"<h3 id="cl-27">"#) else {
        return false;
    };
    let Some((table, _)) = tail.split_once("</section>") else {
        return false;
    };
    let mut rows = table
        .split("<tr>")
        .filter_map(|row| row.split_once("</tr>").map(|(first, _)| first));
    let single = rows.find(|row| row.contains("<td>02E5</td>"));
    single.is_some_and(|row| {
        row.contains("<td>MODIFIER LETTER EXTRA-HIGH TONE BAR</td>")
            && row.contains("<td>声調記号超高</td>")
    }) && rows.next().is_some_and(|row| {
        row.contains("<td>&lt;02E5, 02E9&gt;</td>")
            && row.contains("<td>&lt;MODIFIER LETTER EXTRA-HIGH TONE BAR, MODIFIER LETTER EXTRA-LOW TONE BAR&gt;</td>")
            && row.contains("<td>声調記号下降調</td>")
    })
}

/// Read the production filter and its ordered pair lookup before accepting the Lean projection.
pub(super) fn pair_lookup(tree: &super::Tree) -> Result<(), super::center::Error> {
    const RUST: &str = "crates/jlreq-core/src/spec.rs";
    const APPENDIX: &str = "proofs/lean/Jlreq/Appendix.lean";
    if !tree.paths.contains(RUST) && !tree.paths.contains(APPENDIX) {
        return Ok(());
    }
    let source = super::center::required(tree, RUST)?;
    super::center::primitives(source, PAIRS)?;
    super::center::primitives(source, OCCURRENCE)?;
    super::center::definitions(tree, APPENDIX, "Appendix", KEY_MODEL)
}

const OCCURRENCE: &str = r"fn occurrence_key(first: char, second: Option<char>) -> Option<[u32; MAX_KEY_LEN]> {
    if second == Some('\0') {
        return None;
    }
    Some([u32::from(first), second.map_or(0, u32::from)])
}

fn unlisted_class(frame: Frame, unlisted: UnlistedCodePoint) -> u8 {
    if unlisted == UnlistedCodePoint::Ideographic || frame != Frame::Proportional {
        IDEOGRAPH
    } else {
        27
    }
}

pub(crate) fn class_of(piece: &str, context: Classification) -> u8 {
    let Classification {
        frame,
        role,
        writing_mode,
        unlisted,
        ambiguous,
        grouped,
    } = context;
    let mut characters = piece.chars();
    let Some(first) = characters.next() else {
        return IDEOGRAPH;
    };
    let second = characters.next();
    if characters.next().is_some() {
        return unlisted_class(frame, unlisted);
    }
    let Some(key) = occurrence_key(first, second) else {
        return unlisted_class(frame, unlisted);
    };
    let rows = listings_for_candidate(key);
    let mut candidates = candidates(key, rows);
    if candidates.is_empty() {
        return unlisted_class(frame, unlisted);
    }
    candidates = narrow_by_usage(candidates, rows, writing_mode);
    candidates = narrow_by_frame(candidates, rows, frame);
    candidates = narrow_by_role(
        candidates,
        role,
        first,
        grouped == GroupedNumeralQualification::ByRole,
    );
    let select = |classes: ClassSet| {
        if ambiguous == AmbiguousContext::HighestClass {
            classes.last()
        } else {
            classes.first()
        }
    };
    select(candidates.without(CONSTRUCT_CLASSES))
        .or_else(|| select(candidates))
        .unwrap_or(IDEOGRAPH)
}";

const PAIRS: &str = r"/// Keep the two-scalar keys in the order of the validated Appendix A table.
const PAIR_KEYS: [[u32; 2]; 25] = {
    let mut keys = [[0, 0]; 25];
    let mut slots: &mut [[u32; 2]] = &mut keys;
    let mut listings = LISTINGS;
    while let [listing, tail @ ..] = listings {
        if listing.key_len == 2 {
            let [slot, rest @ ..] = slots else {
                break;
            };
            *slot = listing.key;
            slots = rest;
        }
        listings = tail;
    }
    assert!(listings.is_empty() && slots.is_empty());
    keys
};

pub(crate) fn is_pair(first: char, second: char) -> bool {
    PAIR_KEYS
        .binary_search(&[u32::from(first), u32::from(second)])
        .is_ok()
}";

const KEY_MODEL: &str = "def pairedKeys (rows : List (Nat × Nat × Nat)) : List (Nat × Nat) :=
  rows.filterMap fun row => if row.1 = 2 then some row.2 else none

def occurrenceKey (first : Nat) (second : Option Nat) : Option (Nat × Nat) :=
  if second = some 0 then none else some (first, second.getD 0)

def unlistedClass (proportional ideographic : Bool) : Nat :=
  if ideographic || !proportional then 19 else 27

def resolveOccurrence (lookup : Nat × Nat → Option Nat) (proportional ideographic : Bool)
    (first : Nat) (tail : List Nat) : Nat :=
  let key := if tail.length > 1 then none else occurrenceKey first tail.head?
  (key.bind lookup).getD (unlistedClass proportional ideographic)";

pub(crate) fn check_clauses(root: &Path) -> io::Result<Vec<String>> {
    let mut violations = Vec::new();
    let entries = catalogue::entries(&fs::read_to_string(root.join(CATALOGUE))?, &mut violations);
    let decision = fs::read_to_string(root.join(RESOLUTION))?;
    let source = fs::read_to_string(root.join(SNAPSHOT))?;
    let tabs = fs::read_to_string(root.join(TAB_POLICY))?;
    let cost = fs::read_to_string(root.join(LINE_COST))?;
    let policies = Policies {
        units: &decision,
        tabs: &tabs,
        cost: &cost,
    };
    violations.extend(check_sources(&source, policies, &entries));
    Ok(violations)
}

/// Project decisions that supply premises beyond the bilingual text.
#[derive(Clone, Copy)]
pub(super) struct Policies<'a> {
    pub(super) units: &'a str,
    pub(super) tabs: &'a str,
    pub(super) cost: &'a str,
}

pub(super) fn check_sources(
    source: &str,
    policies: Policies<'_>,
    entries: &[Entry],
) -> Vec<String> {
    let Policies { units, tabs, cost } = policies;
    let mut violations = match crate::inventory::prose(source) {
        Ok(prose) => compare(&prose, entries),
        Err(error) => vec![format!("{SNAPSHOT}: {error}")],
    };
    if !pair_keys(source) {
        violations.push("A.27 must distinguish the tone bar from its two-scalar key".to_owned());
    }
    if !tabs
        .contains("count of stops is enforced between mandatory breaks, and a surplus is allowed")
        || !tabs.contains("is read as a floor and not as an equality.")
    {
        violations.push(format!(
            "{TAB_POLICY} no longer states the mandatory span and surplus policy"
        ));
    }
    if !cost.contains(concat!(
        "strictly inside a formula construct that spans the whole of the paragraph's source ",
        "— §3.7.4's independent formula line — the charge is decided by the character ",
        "immediately after the break, asked in this order: 0 if it is a math symbol (cl-17), ",
        "5,184,000,000 if it is a math operator (cl-18), and 10,368,000,000 otherwise."
    )) || !cost.contains("the cluster that begins at *e*'s offset")
        || !cost.contains("its source text is exactly one scalar value")
        || !cost.contains("A cluster of two or more scalar values is neither")
    {
        violations.push(format!(
            "{LINE_COST} no longer fixes the display rates and cluster rule"
        ));
    }
    if !independent_ceilings(units) {
        violations.push(format!(
            "{RESOLUTION} no longer requires independent ceilings"
        ));
    }
    violations
}

pub(crate) const LINE_START: [u8; 10] = [2, 3, 4, 5, 6, 7, 9, 10, 11, 29];
pub(crate) const LINE_END: [u8; 2] = [1, 28];

/// The opening prohibition ends before the notes on looser practice.
fn names(lead: &str, expected: &[u8]) -> bool {
    let sentence = lead.split(['.', '．']).next().unwrap_or_default();
    exact_classes(sentence, expected)
}

fn exact_classes(text: &str, expected: &[u8]) -> bool {
    let classes = crate::policy::classes_named(text);
    classes.len() == expected.len()
        && expected
            .iter()
            .all(|id| classes.contains(format!("cl-{id:02}").as_str()))
}

fn figure_75(en: &str, ja: &str) -> bool {
    [(12_u8, "one em", "きたとき", "全角アキ"), (13, "no", "くるとき", "ベタ組")]
        .into_iter()
        .all(|(slot, space, occurs, setting)| {
            en.contains(&format!(
                "13 character widths and a dividing punctuation mark (cl-04) \
                 occurs in the {slot}th character position, {space} spacing"
            )) && ja.contains(&format!(
                "13倍とする．この場合，{slot}倍の位置に{occurs}は区切り約物（cl-04）の後ろを{setting}とする"
            ))
        }) && en.contains("do not carry over the one em space") && ja.contains("天付きとする")
}

fn parallel_method(theorem: &str, model: &str) -> Option<&'static str> {
    Some(match model {
        "parallelMeasure" | "parallelGap" => "new",
        "parallelLookup" => "reference",
        "parallelRows" => "measured_line",
        "parallelChoice" => "parallel",
        "parallelCharacters" => "characters_per_line",
        "parallelMode" => "check_parallel_area",
        "savedParallelArea" => "write",
        "parallelFrame" => "combined",
        "parallelBefore" => "leading",
        "parallelBands" => "column_origin",
        "parallelEdge" if theorem == "Jlreq.PageGrid.parallel_alignment" => "parallel_target",
        "parallelEdge" => "parallel_edge",
        "parallelSpacing" => "with_gaps",
        "parallelReservation" => "reservation",
        "parallelCount" | "parallelShifts" => "fill_page",
        "parallelTarget" => "goal",
        "parallelStart" => "align",
        "parallelLeaves" => "spread_pages",
        "parallelCut" => "spread_cut",
        "parallelLeafTarget" => "on_leaf",
        "parallelRequired" => "required_prefix",
        "parallelSplit" => "spread",
        _ => return None,
    })
}

fn page_method(theorem: &str, model: &str) -> Option<&'static str> {
    Some(match model {
        "pairInset" => "separate",
        "foreEdge" => "fore_edge",
        "leafCopy" | "labelExceptions" => "label_leaf",
        "selectedLeaves" => "finish_pages",
        "labelFrame" => "label_options",
        "numberAdjacent" => "adjacent",
        "numberOverlap" => "overlaps",
        "bookLabels" if theorem == "Jlreq.PageGrid.unnumbered_heads" => "finish_pages",
        "bookLabels" => "document_response",
        "marginGap" | "cutMeasure" => "clearance",
        "marginOrigin" => "horizontal",
        "markOrigin" => "place_attached_run",
        "bandDepth" => "from_bands",
        "lineOrigin" => "line_origin",
        "onPage" => "on_page",
        "markedSlot" => "at_page_point",
        "endnoteFirst" => "first_line",
        "endnoteLine" => "measure",
        "endnoteSlack" => "note_origin",
        "afterTable" => "insert",
        "tableHeader" => "includes_header",
        "tableCount" => "fragment",
        "dataPrefix" => "data_rows",
        "coveringLines" => "covering_cells",
        "weightedProduct" => "weighted",
        "columnAddress" | "spreadSide" | "keepsIllustration" => "position",
        "alignPage" | "pageStart" => "heading_start",
        "noteRoom" | "parallelRoom" => "take",
        "releases" | "atReference" => "release",
        "overlapsBand" => "intersects",
        "wrapMeasure" => "wrap_with",
        "movableOrigin" => "first_movable",
        "pictureRoom" => "relative_space",
        "pictureStream" => "collect",
        "displacedSlot" => "extend",
        "shiftedSlot" => "shifted",
        "reserveNotes" => "reserve_notes",
        "carriedNote" => "insert_note_line",
        "admitNote" => "note_room",
        "bodyLimit" => "bottom",
        "notePrefix" => "fill",
        "sideBand" if theorem == "Jlreq.PageGrid.sidenote_progress" => "finish_sidenotes",
        "sideBand" => "release_sidenotes",
        "sideOverflow" => "side_overflow",
        "sideSpace" => "side_space",
        "sideEdge" => "left_notes",
        "sideColumn" => "sidenote_column",
        "noteMeasure" => "footnote_measure",
        "closingHeight" => "closing_height",
        "runInLine" => "prefix",
        "cutRows" => "row_count",
        "spanColumn" => "first_column",
        "foldLine" => "line",
        "futureStart" => "window",
        "keepColumn" => "remember",
        "reservedRow" => "start",
        "columnRun" => "edge_distance",
        "firstOpening" => "next_fit",
        "headingLimit" | "headingColumn" => "ordinary_heading",
        "headingFoot" | "pictureFloor" => "over",
        "retryPage" => "turn",
        "cutSlots" => "slots",
        "headingLeading" => "leading",
        "headingFits" => "fits",
        "dimensions" => "dimensions",
        "span" | "checkedSpan" => "grid_span",
        _ => return parallel_method(theorem, model),
    })
}

fn links(entries: &[Entry], theorem: &str, address: &str, model: &str) -> bool {
    let (rust, vectors) = match model {
        "monoLeading" => ("ruby_reading_plan", "ruby_reading_plan.tsv"),
        "warichuSplit" if theorem == "Jlreq.LineComposition.warichu_prohibitions" => {
            ("choose_warichu_split", "warichu_prohibitions.tsv")
        },
        "warichuSplit" => ("choose_warichu_split", "warichu_split.tsv"),
        "tabRestart" => ("compose", "tab_restart.tsv"),
        "laneReach" => ("outside_lanes", "none"),
        "declaredSplits" => ("validate_construct_breaks", "none"),
        "displayFee" => ("formula_break_penalty", "none"),
        "intervalCounts" | "tabSupply" => ("validate_tabs", "none"),
        "nextTab" => ("select_tab_stop", "tab_positions.tsv"),
        "tcyEdge" => ("compose", "tcy_edges.tsv"),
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
        "pairedKeys" => ("is_pair", "none"),
        "occurrenceKey" => ("occurrence_key", "none"),
        "resolveOccurrence" => ("class_of", "none"),
        "layoutUnits" => ("scale_spec_units", "appendix_tables.tsv"),
        "breakClass" => ("reclassified_break_class", "break_class.tsv"),
        "groupedSpacing" => ("boundary_expansion_site", "grouped_signs.tsv"),
        "expansionClass" => ("expansion_class", "expansion_classes.tsv"),
        "occurrenceExpansion" => ("boundary_expansion_site", "occurrence_expansion.tsv"),
        "occurrenceBreak" => ("class_pair_allows_break", "occurrence_breaks.tsv"),
        "exception" => match theorem {
            "Jlreq.LineComposition.same_kind_scope" => ("c_3_relaxes_boundary", "kinsoku.tsv"),
            "Jlreq.LineComposition.common_priority" => ("common_prohibition", "kinsoku.tsv"),
            "Jlreq.LineComposition.western_word" => ("class_pair_allows_break", "kinsoku.tsv"),
            _ => return false,
        },
        _ => {
            let method = page_method(theorem, model);
            let Some(name) = method else {
                return false;
            };
            (name, "none")
        },
    };
    let Some((namespace, _)) = theorem.rsplit_once('.') else {
        return false;
    };
    let module = match theorem {
        "Jlreq.Wire.display_fee" | "Jlreq.Wire.display_priority" => "Jlreq.Wire.DisplayFormula",
        "Jlreq.Wire.declared_splits" | "Jlreq.Wire.interval_counts" | "Jlreq.Wire.tab_supply" => {
            "Jlreq.Wire.Breaks"
        },
        _ => namespace,
    };
    entries.iter().any(|entry| {
        entry.name == theorem
            && entry.spec == address
            && entry.module == module
            && entry.model == format!("{namespace}.{model}")
            && entry.vectors == vectors
            && entry.rust == rust
    })
}

fn final_dot_priority(en: &str, ja: &str) -> bool {
    en.contains("only Table 3")
        && en.contains("preceding and trailing conditional quarter em")
        && en.contains("priority order is the third")
        && ja.contains("表3に限るが，行末")
        && ja.contains("前及び後ろの四分アキを一緒にベタ組")
        && ja.contains("優先順位は第3段階")
}

type Premise = fn(&str, &str) -> bool;

fn head_and_space_notes(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "B.2#15",
        "Jlreq.LineComposition.prolonged_head",
        "occurrenceBreak",
        |en, ja| {
            en.contains("If it were allowed, the character shall be treated as part of the katakana (cl-16) class")
                && en.contains("a prolonged sound mark (cl-10) should be placed neither at the head of a line nor that of an inline cutting note")
                && ja.contains("長音記号（cl-10）は，片仮名（cl-16）に含ませる")
                && ja.contains("行頭又は割注行頭に長音記号（cl-10）を配置することは，原則として禁止")
        },
    );
    require(
        "B.2#16",
        "Jlreq.LineComposition.kana_head",
        "occurrenceBreak",
        |en, ja| {
            en.contains("HIRAGANA LETTER SMALL * shall be treated as part of the hiragana (cl-15) class")
                && en.contains("small kana (cl-11) should be placed neither at the head of a line nor that of an inline cutting note")
                && en.contains("KATAKANA LETTER SMALL * as part of the katakana (cl-16) class")
                && ja.contains("片仮名の“小書きの仮名”は片仮名（cl-16）に含ませる")
                && ja.contains("行頭又は割注行頭に小書きの仮名（cl-11）を配置することは，原則として禁止")
                && ja.contains("平仮名の“小書きの仮名”は平仮名（cl-15）")
        },
    );
    require(
        "C.2#4",
        "Jlreq.LineComposition.explicit_em",
        "sentenceEnd",
        |en, ja| {
            en.contains("full-width ideographic space (cl-14) can be used")
                && en.contains("default one em spacing after dividing punctuation marks (cl-04) at the end of a sentence")
                && ja.contains("和字間隔（cl-14）を配置して処理する方法がある")
                && ja.contains("文末に配置する区切り約物（cl-04）の後ろは，全角アキとする")
        },
    );
}

fn individual_breaks(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "C.2#5",
        "Jlreq.LineComposition.inseparable_cases",
        "occurrenceBreak",
        |en, ja| {
            en.contains("VERTICAL KANA REPEAT WITH VOICED SOUND MARK UPPER HALF")
                && en.contains("no line break opportunity")
                && en.contains("EM DASH \"―\", EM DASH \"―\"")
                && en.contains("HORIZONTAL ELLIPSIS \"…\", HORIZONTAL ELLIPSIS \"…\"")
                && en.contains("TWO DOT LEADER \"‥\", TWO DOT LEADER \"‥\"")
                && en.contains("VERTICAL KANA REPEAT MARK UPPER HALF \"〳\", VERTICAL KANA REPEAT MARK LOWER HALF \"〵\"")
                && en.contains("\"〴\", VERTICAL KANA REPEAT MARK LOWER HALF \"〵\"")
                && en.contains("is different each other, the two characters are separable")
                && ja.contains("次に示す組合せで連続した場合は，分割不可")
                && ja.contains("前にダッシュ（全角）[—] (EM DASH)と，後ろにダッシュ（全角）[—]")
                && ja.contains("前に三点リーダ[…] (HORIZONTAL ELLIPSIS)と，後ろに三点リーダ[…]")
                && ja.contains("前に二点リーダ[‥] (TWO DOT LEADER)と，後ろに二点リーダ[‥]")
                && ja.contains("前にくの字点上[〳] (VERTICAL KANA REPEAT MARK UPPER HALF)と，後ろにくの字点下[〵]")
                && ja.contains("前にくの字点上（濁点）[〴] (VERTICAL KANA REPEAT WITH VOICED SOUND MARK UPPER HALF)と，後ろにくの字点下[〵]")
                && ja.contains("上記とは異なる組合せの場合は，分割可")
        },
    );
    require(
        "C.2#9",
        "Jlreq.LineComposition.grouped_postfix",
        "occurrenceBreak",
        |en, ja| {
            en.contains("no line break opportunity between preceding grouped numerals (cl-24) and trailing postfixed abbreviations (cl-13)")
                && en.contains("alternative approach is to allow a line to break before trailing PERCENT SIGN")
                && en.contains("shall be treated as a member of the ideographic character (cl-19) class")
                && ja.contains("パーセント記号[％] (PERCENT SIGN)は，漢字等（cl-19）の文字クラスに含める")
                && ja.contains("連数字中の文字（cl-24）と後ろに配置する後置省略記号（cl-13）の字間では，分割不可")
                && ja.contains("連数字中の文字（cl-24）との字間で分割を許容する方法")
        },
    );
    require(
        "C.2#10",
        "Jlreq.LineComposition.grouped_western",
        "occurrenceBreak",
        |en, ja| {
            en.contains("one is to allow a line to break between preceding grouped numerals (cl-24) and trailing Western characters (cl-27), and the other is not to")
                && ja.contains("前に配置する連数字中の文字（cl-24）と後ろに配置する欧文用文字（cl-27）との字間では，分割可とする方法と，分割不可とする方法とがある．")
        },
    );
    require(
        "C.2#11",
        "Jlreq.LineComposition.western_postfix",
        "occurrenceBreak",
        |en, ja| {
            en.contains("a symbol of a quantity or a European numeral")
                && en.contains("line break opportunity generally exists between preceding Western characters (cl-27) and trailing postfixed abbreviations (cl-13)")
                && en.contains("in which case a line break is not allowed between them")
                && ja.contains("欧文用文字（cl-27）の後ろに後置省略記号（cl-13）を配置する場合は，一般に分割可")
                && ja.contains("量を示す記号（量記号）又はアラビア数字の場合は分割不可")
        },
    );
    require(
        "C.3",
        "Jlreq.LineComposition.relaxed_marks",
        "occurrenceBreak",
        |en, ja| {
            en.contains("Inseparable characters (cl-08) of the same kind")
                && en.contains("Between two consecutive HORIZONTAL ELLIPSIS \"…\" and between two consecutive TWO DOT LEADER \"‥\"")
                && en.contains("PERCENT SIGN \"%\"")
                && ja.contains("同一の種類の分離禁止文字（cl-08）")
                && ja.contains("と三点リーダ[…] (HORIZONTAL ELLIPSIS)の字間，及び二点リーダ[‥]")
                && ja.contains("パーセント[%] (PERCENT SIGN)")
        },
    );
}

fn grouped_sign(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "E.2#8",
        "Jlreq.Occurrence.grouped_sign",
        "groupedSpacing",
        |en, ja| {
            en.contains("in front of which inter-character spacing is expandable")
                && en.contains("no opportunity for inter-character spacing expansion between a preceding grouped numeral (cl-24) and a trailing postfixed abbreviation (cl-13)")
                && en.contains("unless the alternative approach is chosen which allows a line to break between a preceding grouped numeral (cl-24) and the trailing PERCENT SIGN")
                && en.contains("PERCENT SIGN \"%\" shall be treated as a member of the ideographic character (cl-19) class")
                && ja.contains("前に配置する連数字中の文字（cl-24）と後ろに配置する後置省略記号（cl-13）の字間は，空ける調整に使用できない")
                && ja.contains("パーセント記号[％] (PERCENT SIGN)については，前に配置する連数字中の文字（cl-24）との字間で2行に分割することを許容する方法")
                && ja.contains("漢字等（cl-19）の文字クラスに含めるので，空ける調整が可能な箇所になる")
        },
    );
}

fn expansion_classes(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "E.2#1",
        "Jlreq.Occurrence.iteration_expansion",
        "expansionClass",
        |en, ja| {
            en.contains("IDEOGRAPHIC ITERATION MARK \"々\" is allowed to appear at the head of a line or that of inline cutting note")
                && en.contains("member of the ideographic character (cl-19) class")
                && ja.contains("行頭又は割注行頭に配置することを許容する場合")
                && ja.contains("繰返し記号[々]")
                && ja.contains("漢字等（cl-19）の文字クラスに含める")
        },
    );
    require(
        "E.2#2",
        "Jlreq.Occurrence.sound_expansion",
        "expansionClass",
        |en, ja| {
            en.contains("prolonged sound mark (cl-10) is allowed to appear at the line head or that of inline cutting note")
                && en.contains("member of the katakana (cl-16) class")
                && ja.contains("片仮名（cl-16）の文字クラスに含める")
                && ja.contains("長音記号（cl-10）を行頭又は割注行頭に配置することを許容する場合")
        },
    );
    require(
        "E.2#3",
        "Jlreq.Occurrence.kana_expansion",
        "expansionClass",
        |en, ja| {
            en.contains("depending on the script type of the character")
                && en.contains("small kana (cl-11) are allowed to appear at the head of a line or that of inline cutting note")
                && en.contains("hiragana (cl-15) or katakana (cl-16) class")
                && ja.contains("小書きの平仮名は平仮名（cl-15）の文字クラスに含め")
                && ja.contains("小書きの仮名（cl-11）を行頭又は割注行頭に配置することを許容する場合")
                && ja.contains("小書きの片仮名は片仮名（cl-16）の文字クラスに含める")
        },
    );
}

fn expansion_notes(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "E.2#4",
        "Jlreq.Occurrence.mark_expansion",
        "occurrenceExpansion",
        |en, ja| {
            en.contains("inseparable characters (cl-08) which are of different kinds")
                && en.contains("third order opportunity")
                && en.contains("maximum of a quarter em space, with respect to the corresponding character size")
                && ja.contains("別の種類の文字の場合")
                && ja.contains("分離禁止文字（cl-08）")
                && ja.contains("優先順位が第3段階の最大で四分アキまで文字サイズ比で均等に空ける処理は可")
        },
    );
    require(
        "E.2#10",
        "Jlreq.Occurrence.postfix_expansion",
        "occurrenceExpansion",
        |en, ja| {
            en.contains("symbol of a quantity or a European numeral")
                && en.contains("third order opportunity")
                && en.contains("preceding Western character (cl-27) and a trailing postfixed abbreviation (cl-13)")
                && en.contains("no inter-character spacing expansion is allowed")
                && ja.contains("量を示す記号（量記号）又はアラビア数字の場合")
                && ja.contains("前に配置する欧文用文字（cl-27）と後ろに配置する後置省略記号（cl-13）")
                && ja.contains("優先順位は第3段階")
                && ja.contains("空ける調整箇所としてはならない")
        },
    );
    require(
        "E.2#11",
        "Jlreq.Occurrence.western_expansion",
        "occurrenceExpansion",
        |en, ja| {
            en.contains("alternative way to give a fourth order opportunity")
                && en.contains("with respect to the corresponding character size, between two consecutive Western characters (cl-27)")
                && ja.contains("優先順位が第4段階の文字サイズ比で均等に空ける処理は可とする方法もある")
                && ja.contains("前に配置する欧文用文字（cl-27）と後ろに配置する欧文用文字（cl-27）")
        },
    );
}

fn break_classes(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "C.2#1",
        "Jlreq.LineComposition.iteration_class",
        "breakClass",
        |en, ja| {
            en.contains("IDEOGRAPHIC ITERATION MARK \"々\" is allowed to appear at the line head")
                && en.contains(
                    "shall be treated as a member of the ideographic character (cl-19) class",
                )
                && ja.contains("行頭又は割注行頭に配置することを許容する場合")
                && ja.contains("は漢字等（cl-19）の文字クラスに含める")
        },
    );
    require(
        "C.2#2",
        "Jlreq.LineComposition.prolonged_class",
        "breakClass",
        |en, ja| {
            en.contains("a prolonged sound mark (cl-10) is allowed to appear at the head")
                && en.contains("shall be treated as a member of the katakana (cl-16) class")
                && ja.contains("長音記号（cl-10）を行頭又は割注行頭に配置することを許容する場合")
                && ja.contains("片仮名（cl-16）の文字クラスに含める")
        },
    );
    require(
        "C.2#3",
        "Jlreq.LineComposition.small_kana_class",
        "breakClass",
        |en, ja| {
            en.contains("small kana (cl-11) are allowed to appear at the head")
                && en.contains("hiragana (cl-15) or katakana (cl-16) classes accordingly, depending on the script")
                && ja.contains("小書きの平仮名は平仮名（cl-15）の文字クラスに含め")
                && ja.contains("小書きの片仮名は片仮名（cl-16）の文字クラスに含める")
        },
    );
    require(
        "C.3",
        "Jlreq.LineComposition.strictest_class",
        "breakClass",
        |en, ja| {
            en.contains("Very strict (General publications)")
                && en.contains(
                    "not allowed for any place where Table 2 prohibits it (no alternate rule",
                )
                && ja.contains("レベル4（一般の書籍）")
                && ja.contains("表2で禁止とされているすべての字間で2行に分割することを禁止")
                && ja.contains("で説明している許容はしない")
        },
    );
}

fn kinsoku(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "C.3",
        "Jlreq.LineComposition.same_kind_scope",
        "exception",
        |en, ja| {
            let classes = [3, 4, 5, 8, 9, 10, 11, 12, 13];
            let list = |text: &str, start: &str, end: &str, scope: &str| {
                text.split_once(start)
                    .and_then(|(_, tail)| tail.split_once(end))
                    .is_some_and(|(section, _)| {
                        section.contains(scope) && exact_classes(section, &classes)
                    })
            };
            list(
                en,
                "Very loose",
                "Loose (Magazines)",
                "Inseparable characters (cl-08) of the same kind",
            ) && list(
                ja,
                "レベル1",
                "レベル2",
                "同一の種類の分離禁止文字（cl-08）",
            )
        },
    );
    require(
        "C.3",
        "Jlreq.LineComposition.common_priority",
        "exception",
        |en, ja| {
            en.contains("after opening brackets (cl-01) and before closing brackets (cl-02), full stops (cl-06) or commas (cl-07) is prohibited at all levels")
            && ja.contains("どんなレベルでも，始め括弧類（cl-01）")
            && ja.contains("終わり括弧類（cl-02），句点類（cl-06）若しくは読点類（cl-07）")
            && ja.contains("分割することを許容することはない")
        },
    );
    require(
        "C.2#12",
        "Jlreq.LineComposition.western_word",
        "exception",
        |en, ja| {
            en.contains(
                "no line break opportunity between two consecutive Western characters (cl-27)",
            ) && en.contains("adding HYPHEN")
                && ja.contains("欧文用文字（cl-27）との字間では，分割不可")
                && ja.contains("行末にハイフン")
        },
    );
}

fn dot_priorities(en: &str, ja: &str) -> bool {
    en.contains("fourth in Table 3, and it is the second priority in Table 4")
        && ja.contains("表3の優先順位は第4段階，表4の優先順位は第2段階")
}

/// A revision of the conflicting English parenthesis in D.2 note 3 requires a fresh reading.
fn dot_notes(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "B.2#5",
        "Jlreq.Appendix.table_four_exception",
        "interiorSpace",
        |en, ja| {
            en.contains("JIS X 4051 classifies commas (cl-07) as a subset of closing brackets")
            && en.contains("just the quarter em spacing of the following middle dot")
            && ja.contains("読点類（cl-07）の後ろに中点類（cl-05）を配置する場合は，中点類（cl-05）の文字サイズの四分アキ")
        },
    );
    require(
        "D.2#1",
        "Jlreq.Appendix.consecutive_dot_steps",
        "dotSteps",
        |en, ja| {
            dot_priorities(en, ja)
                && en.contains("two instances of quarter em space to be reduced")
                && ja.contains("2つの四分アキをベタ組まで詰める")
        },
    );
    require(
        "D.2#2",
        "Jlreq.Appendix.stop_dot_steps",
        "dotSteps",
        |en, ja| {
            dot_priorities(en, ja)
                && en.contains(
                    "quarter em space accompanying the trailing middle dot (cl-05) to be reduced",
                )
                && ja.contains("後ろに配置する中点類（cl-05）の四分アキをベタ組まで詰める")
        },
    );
    require(
        "D.2#3",
        "Jlreq.Appendix.jis_comma_dot",
        "interiorSpace",
        |en, ja| {
            en.contains("in Table 4, the conditional half space accompanying preceding comma")
                && en.contains("trailing middle dot (cl-05) can be reduced to solid setting")
                && ja.contains("（表4では後ろに配置する中点類（cl-05）の文字サイズの四分アキ）")
                && ja.contains("表4では，後ろに配置する中点類（cl-05）の四分アキをベタ組まで詰める")
        },
    );
    require(
        "D.2#3",
        "Jlreq.Appendix.book_comma_floor",
        "bookCommaGap",
        |en, ja| {
            en.contains("Table 5 allows the conditional half em space accompanying preceding comma (cl-07) to be reduced to a quarter space as a minimum")
                && ja.contains("表5では，前に配置する読点類（cl-07）の二分アキを四分アキまで詰める調整が可能")
        },
    );
    require(
        "D.2#3",
        "Jlreq.Appendix.comma_dot_steps",
        "dotSteps",
        |en, ja| {
            en.contains("middle dots (cl-05) is the fourth in Table 3 and the second in Table 4")
                && en.contains("comma (cl-07) is the fifth in Table 3 and the third in Table 5")
                && en.contains("to be reduced to a quarter space as a minimum")
                && ja.contains("中点類（cl-05）の調整の優先順位は，表3は第4段階，表4は第2段階")
                && ja.contains("読点類（cl-07）の調整の優先順位は，表3は第5段階，表5は第3段階")
        },
    );
}

fn table_edges(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "D.1",
        "Jlreq.Appendix.no_head_reduction",
        "reduction",
        |en, ja| {
            en.contains("Tables 3, 4 and 5 all prohibit spacing reduction at line head")
                && ja.contains(
                    "行頭については，表3，表4及び表5ともに，詰める処理の対象箇所としていない",
                )
        },
    );
    require(
        "D.1",
        "Jlreq.Appendix.unit_symbol_order",
        "reduction",
        |en, ja| {
            en.contains(r#"labeled "before", lists preceding character classes"#)
                && en.contains(r#"labeled "after", lists trailing character classes"#)
                && ja.contains("“before”（表の左端）と示した欄に，前に配置する文字クラス")
                && ja.contains("“after”（表の上端）と示した欄に，後ろに配置する文字クラス")
        },
    );
    require(
        "E.1",
        "Jlreq.Appendix.blank_expansion",
        "expansion",
        |en, ja| {
            en.contains(
                "spacing expansion is not allowed because there is no line break opportunity",
            ) && ja.contains("無印：分割不可とする箇所であり，空ける処理の対象としない")
        },
    );
    require(
        "D.2#4",
        "Jlreq.Appendix.word_space_edges",
        "reduction",
        |en, ja| {
            en.contains("no opportunity for space reduction for a Western word space (cl-26)")
                && en.contains("line head or the line end of warichu")
                && ja.contains("空き量を0とするので，詰める処理の対象にならない")
                && ja.contains("割注の行頭又は行末")
        },
    );
    require(
        "B.2#13",
        "Jlreq.Appendix.prohibition_difference",
        "tableOne",
        |en, ja| {
            en.contains("no visible space occupied by Western word space (cl-26)")
                && en.contains("the line end and that of warichu")
                && ja.contains("行頭，割注行頭，行末及び割注行末の欧文間隔（cl-26）は，空き量を0")
        },
    );
    require(
        "D.1",
        "Jlreq.Appendix.discrete_scope",
        "reduction",
        |en, ja| {
            en.contains("Table 4 prohibits spacing reduction at line end")
                && en.contains("Tables 3 and 5 allow it for several character classes at line end")
                && ja.contains("行末については，表4では詰める処理の対象箇所としていない")
                && ja.contains("表3及び表5では，行末の一部の箇所で可能")
        },
    );
}

fn appendix(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "B.2#3",
        "Jlreq.Appendix.consecutive_dots",
        "tableOne",
        |en, ja| {
            en.contains("quarter em of the preceding")
                && en.contains("quarter em of the trailing")
                && ja.contains("四分アキ＋後ろに配置する中点類（cl-05）の文字サイズの四分アキ")
        },
    );
    require(
        "B.2#4",
        "Jlreq.Appendix.middle_dot_end",
        "unadjustedEnd",
        |en, ja| {
            en.contains("the line end is a quarter em")
                && en.contains("alternative is to set solid")
                && ja.contains("原則として四分アキ")
                && ja.contains("JIS X 4051ではベタ組")
        },
    );
    require(
        "B.2#5",
        "Jlreq.Appendix.stop_dot",
        "components",
        |en, ja| {
            en.contains("half em spacing of the full stop or comma")
                && en.contains("quarter em spacing of the middle dot")
                && ja.contains("二分アキ＋後ろに配置する中点類（cl-05）の文字サイズの四分アキ")
        },
    );
    require(
        "B.2#6",
        "Jlreq.Appendix.stop_and_comma_end",
        "unadjustedEnd",
        |en, ja| {
            en.contains("after full stop (cl-06) is a half em")
                && en.contains("after comma (cl-07) is solid")
                && ja.contains("句点類（cl-06）の後ろは二分アキ，読点類（cl-07）の後ろはベタ組")
        },
    );
    require("D.1", "Jlreq.Appendix.jis_end", "reduction", |en, ja| {
        en.contains("middle dots (cl-05) at the line end are supposed to have no spacing")
            && ja.contains("中点類（cl-05）を行末に配置する場合も，それらの後ろをベタ組")
    });
}

/// Check which text shares the line's tab stops, including the open end of each lane.
pub(super) fn tab_lanes(tree: &super::Tree) -> Result<(), super::center::Error> {
    const RUST: &str = "crates/jlreq-core/src/paragraph.rs";
    const MODEL: &str = "proofs/lean/Jlreq/LineComposition.lean";
    if !tree.paths.contains(RUST) && !tree.paths.contains(MODEL) {
        return Ok(());
    }
    super::center::primitives(super::center::required(tree, RUST)?, LINE_TABS)?;
    super::center::definitions(tree, MODEL, "LineComposition", LANE_MODEL)
}

const LINE_TABS: &str = r#"fn cluster_span(text: &ShapedText, range: &core::ops::Range<usize>) -> Option<(usize, usize)> {
    Some((
        text.cluster_ordinal(range.start)?,
        text.cluster_ordinal(range.end)?,
    ))
}

fn line_tab_mask(
    text: &ShapedText,
    constructs: &[Construct],
    writing_mode: WritingMode,
) -> Vec<bool> {
    let mut ends = vec![0_usize; text.clusters().len()];
    for construct in constructs {
        if !stacks_text_off_the_line(construct, writing_mode) {
            continue;
        }
        if let Some((start, end)) = cluster_span(text, &construct.range()) {
            if let Some(last) = ends.get_mut(start) {
                *last = (*last).max(end);
            }
        }
    }
    text.clusters()
        .iter()
        .zip(outside_lanes(&ends))
        .map(|(cluster, outside)| outside && text.source().get(cluster.range()) == Some("\t"))
        .collect()
}

/// A tab consumes a line stop once all lanes that started at or before its cluster have ended.
fn outside_lanes(ends: &[usize]) -> impl Iterator<Item = bool> {
    let mut reached = 0_usize;
    ends.iter().enumerate().map(move |(ordinal, &end)| {
        reached = reached.max(end);
        ordinal >= reached
    })
}

/// Whether `construct` sets its text somewhere other than along the line, so that the line holds it at one position however many characters it holds.
///
/// A tate-chu-yoko run runs across the line and a warichu's and a furiwake's sublines run beside it; a tate-chu-yoko construct in horizontal composition sets its text along the line like any other text, which is what the rest of this engine reads it as (`docs/decisions/tab-line-correspondence.md`).
pub(crate) fn stacks_text_off_the_line(construct: &Construct, writing_mode: WritingMode) -> bool {
    match construct.structure() {
        ConstructKind::TateChuYoko(_) => writing_mode == WritingMode::VerticalRl,
        ConstructKind::Warichu(_) | ConstructKind::Furiwake { .. } => true,
        ConstructKind::Ruby(_)
        | ConstructKind::Emphasis { .. }
        | ConstructKind::Jidori { .. }
        | ConstructKind::ReferenceMark { .. }
        | ConstructKind::Script { .. }
        | ConstructKind::Formula(_) => false,
    }
}

fn validate_tabs(
    text: &ShapedText,
    breaks: &[Break],
    line_tabs: &[bool],
    stops: &[TabStop],
) -> Result<(), InputError> {
    let mut available = stops.iter();
    let mut mandatory = breaks
        .iter()
        .filter(|opportunity| opportunity.is_mandatory())
        .peekable();
    for (ordinal, cluster) in text.clusters().iter().enumerate() {
        if line_tabs.get(ordinal).copied().unwrap_or(false) && available.next().is_none() {
            return Err(InputError::new(
                InputErrorCode::InsufficientTabStops,
                Some(cluster.range()),
                "each tab character needs a declared stop on its mandatory-delimited line",
            ));
        }
        if mandatory
            .next_if(|opportunity| opportunity.offset() == cluster.range().end)
            .is_some()
        {
            available = stops.iter();
        }
    }
    Ok(())
}"#;

const LANE_MODEL: &str = "def laneReach (initial : Nat) (ends : List Nat) : Nat :=
  ends.foldl max initial";

fn tab_order(en: &str, ja: &str) -> bool {
    en.contains("first tab sign to the next tab sign in the second tab position")
        && en.contains("after the end of the preceding string")
        && ja.contains("タブ処理として指定された配置位置（タブ位置）を，順番に対応させて配置する")
        && ja.contains("末尾以降にある最初のタブ位置が対応する")
}

fn no_tab_position(en: &str, ja: &str) -> bool {
    tab_order(en, ja)
        && en.contains("If there is no tab position corresponding to the target string")
        && ja.contains("タブ処理の対象となる文字列に対応するタブ位置がない場合")
}

fn tate_chu_yoko(en: &str, ja: &str) -> bool {
    en.contains(concat!(
        "first set from left to right using solid setting, ",
        "then align the whole string to the center of the vertical line"
    )) && ja.contains(
        "縦中横に配置する文字列は，横方向（左から右方向）にベタ組で配置し，その文字列全体を行の中央に配置する",
    )
}

fn warichu(en: &str, ja: &str) -> bool {
    en.contains(concat!(
        "When the inline cutting note can be set in one kihon-hanmen line, ",
        "the whole inline note text should be broken at a position where line breaking is permitted, ",
        "and where the two resulting lines are as close as possible to the same length. ",
        "The length of the second line should not be longer than the length of the first line. ",
        "Note that the same line breaking rules are used as for basic text"
    )) && ja.contains(concat!(
        "本文の1行の中に割注がすべて配置できる場合は，2行に分割可能な箇所で，",
        "かつ割注全体の文字列の半分に最も近い位置で分割する",
        "（この場合の2行に分割するルール（分割可能箇所）も本文と同じである）．",
        "ただし，割注の2行目の行長を1行目の行長より長くしない"
    ))
}

fn replacement(en: &str, ja: &str) -> bool {
    en.contains("head of an inline cutting note")
        && en.contains("Replace IDEOGRAPHIC ITERATION MARK \"々\" with the corresponding character")
        && ja.contains("行頭又は割注行頭")
        && ja.contains("元の漢字に変更")
}

/// Check the bilingual rules for tabs, declared sublines, and display formula breaks.
fn declared_breaks(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "3.6.1",
        "Jlreq.Wire.interval_counts",
        "intervalCounts",
        |en, ja| {
            en.contains(
                "the same numbers of tab positions and tab types as the number of tab signs",
            ) && ja.contains("1行中に挿入したタブ記号の数だけのタブ位置とそのタブ種を指定する．")
        },
    );
    require(
        "3.7.2",
        "Jlreq.Wire.declared_splits",
        "declaredSplits",
        |en, ja| {
            en.contains("When there are line break marks in the furiwake-gyou, the line is broken in the indicated places.")
                && ja.contains("同一の振分け行とする文字列中に改行の指定がある場合は，その指定箇所で振分け行を分割する．")
        },
    );
    require(
        "3.7.4",
        "Jlreq.Wire.display_priority",
        "displayFee",
        |en, ja| {
            en.contains(concat!(
                "In an independent formula line, when there are more than one place where the line ",
                "can be broken the first priority is before the math symbols (cl-17), ",
                "and the next is before the math operators (cl-18)."
            )) && ja.contains(concat!(
                "別行式で，2行に分割する位置をある程度任意に選択できる場合は，",
                "まず等号類（cl-17）の前で2行に分割するとよい．",
                "それができない場合は，演算記号（cl-18）の前で2行に分割するとよい．"
            ))
        },
    );
}

fn composition(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for name in [
        "Jlreq.LineComposition.exposed_sign",
        "Jlreq.LineComposition.held_sign",
    ] {
        require("3.6.3", name, "laneReach", tab_order);
    }
    require(
        "3.6.3",
        "Jlreq.LineComposition.tab_first",
        "nextTab",
        tab_order,
    );
    require(
        "3.6.3",
        "Jlreq.LineComposition.tab_exhausted",
        "nextTab",
        no_tab_position,
    );
    require(
        "3.6.3",
        "Jlreq.LineComposition.tab_restart",
        "tabRestart",
        |en, ja| {
            no_tab_position(en, ja)
                && en.contains("the string should be set from the tab position of the next line")
                && ja.contains("次行の先頭のタブ位置から順番に対応をとって配置する")
        },
    );
    for theorem in [
        "Jlreq.LineComposition.tcy_center",
        "Jlreq.LineComposition.tcy_solid",
    ] {
        require("3.2.5", theorem, "tcyEdge", tate_chu_yoko);
    }
    for theorem in [
        "Jlreq.LineComposition.warichu_member",
        "Jlreq.LineComposition.warichu_permitted",
        "Jlreq.LineComposition.warichu_prohibitions",
        "Jlreq.LineComposition.warichu_order",
        "Jlreq.LineComposition.warichu_nearest",
    ] {
        require("3.4.2", theorem, "warichuSplit", warichu);
    }
    require(
        "3.1.9",
        "Jlreq.Appendix.final_punctuation",
        "reduction",
        |en, ja| {
            en.contains(
                "closing brackets (cl-02), commas (cl-07) or full stops (cl-06) at the line end",
            ) && en.contains("the possibilities are only half em spacing or solid")
                && ja.contains("空き量を二分アキにするか又はベタ組にするかのどちらか")
        },
    );
    for theorem in [
        "Jlreq.LineComposition.iteration_head_iff",
        "Jlreq.LineComposition.iteration_keeps_source",
    ] {
        require("B.2#14", theorem, "repeatedSource", replacement);
    }
    require(
        "D.2#5",
        "Jlreq.Appendix.note_five_scope",
        "note",
        final_dot_priority,
    );
    require(
        "3.1.6",
        "Jlreq.LineComposition.sentence_wrap",
        "sentenceEnd",
        |en, ja| {
            figure_75(en, ja)
                && en.contains("dividing punctuation marks (cl-04) at the end of a sentence and add one em spacing after them")
                && en.contains("when a closing bracket (cl-02) follows right after the dividing punctuation mark, add no spacing after the dividing punctuation mark")
                && en.contains("full-width ideographic space (cl-14) for the one em spacing")
                && ja.contains("文末にくる区切り約物（cl-04）の前はベタ組とし，区切り約物（cl-04）の後ろは全角アキ")
                && ja.contains("終わり括弧類（cl-02）がくる場合は，この字間はベタ組")
                && ja.contains("全角の和字間隔（cl-14）を用いて空けている")
        },
    );
}

fn mono_ruby(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "3.3.5",
        "Jlreq.LineComposition.vertical_center",
        "monoLeading",
        |en, ja| {
            en.contains("its vertical center matches that of the base character")
                && ja.contains("親文字の天地中央とルビ文字の天地中央をそろえて配置")
        },
    );
    require(
        "3.3.5",
        "Jlreq.LineComposition.horizontal_center",
        "monoLeading",
        |en, ja| {
            en.contains("horizontal center matches")
                && en.contains("For horizontal writing mode, 'katatsuki' should not be adopted")
                && ja.contains("親文字の左右中央とルビ文字の左右中央")
                && ja.contains("横組では，肩付きの配置方法にはしない")
        },
    );
    require(
        "3.3.5",
        "Jlreq.LineComposition.vertical_shoulder",
        "monoLeading",
        |en, ja| {
            en.contains("the top of its virtual body is aligned with the top")
                && ja.contains("縦組においては親文字の上端とルビ文字の上端をそろえて")
        },
    );
}

fn line_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "3.1.10",
        "Jlreq.Appendix.prefixed_numeral",
        "tableTwo",
        |en, ja| {
            en.starts_with("If the following characters and symbols appear in sequence there will be no line break between them")
                && en.contains("Between prefixed abbreviations (cl-12)")
                && en.contains("and the following arabic or ideographic numeral")
                && ja.contains("その字間で2行に分割しない（分割禁止）")
                && ja.contains("前置省略記号（cl-12）")
                && ja.contains("後ろにくるアラビア数字・漢数字との間")
        },
    );
    require(
        "3.1.10",
        "Jlreq.Appendix.reference_mark",
        "tableTwo",
        |en, ja| {
            en.contains("Line breaks are not allowed before the reference mark or between letters of the reference mark itself")
                && ja.contains("その字間で2行に分割しない（分割禁止）")
                && ja.contains("この合印の前及び合印の文字列の字間")
        },
    );
    require(
        "3.1.7",
        "Jlreq.Appendix.prohibited_columns",
        "tableTwo",
        |en, ja| {
            en.starts_with("In principle, no line should begin with")
                && ja.contains("を行頭に配置してはならない")
                && names(en, &LINE_START)
                && names(ja, &LINE_START)
        },
    );
    require(
        "3.1.8",
        "Jlreq.Appendix.prohibited_rows",
        "tableTwo",
        |en, ja| {
            en.starts_with("No line should end with")
                && ja.contains("を行末に配置してはならない")
                && names(en, &LINE_END)
                && names(ja, &LINE_END)
        },
    );
    require(
        "3.1.6",
        "Jlreq.LineComposition.figure_75",
        "sentenceEnd",
        figure_75,
    );
    require(
        "3.1.9",
        "Jlreq.LineComposition.final_dot_pairs",
        "finalDot",
        |en, ja| {
            en.contains("the only possibilities are quarter em spacing or solid setting")
                && ja.contains("中点類（cl-05）の前及び後ろを一緒にベタ組")
        },
    );
    require(
        "D.2#5",
        "Jlreq.LineComposition.final_dot_priority",
        "finalDot",
        final_dot_priority,
    );
}

const GRID_CALCULATIONS: [(&str, &str); 20] = [
    ("Vertical writing mode with one column", "縦組の1段の場合"),
    (
        "Width of kihon-hanmen = character size × number of lines per page + line gap × (number of lines per page − 1)",
        "左右サイズ＝使用する文字サイズ×1ページの行数＋行間×（1ページの行数－1）",
    ),
    (
        "298 point = 9 point × 18 lines + 8 point × (18 lines − 1)",
        "298ポイント＝9ポイント×18行＋8ポイント×（18行－1）",
    ),
    (
        "Height of kihon-hanmen = character size × number of characters per line",
        "天地サイズ＝使用する文字サイズ×1行の行長",
    ),
    (
        "468 point = 9 point × 52 characters",
        "468ポイント＝9ポイント×52字",
    ),
    (
        "Vertical writing mode with multi columns",
        "縦組の多段の場合",
    ),
    (
        "Width of kihon-hanmen = character size × number of lines per column + line gap × (number of lines per column − 1)",
        "左右サイズ＝使用する文字サイズ×1段の行数＋行間×（1段の行数－1）",
    ),
    (
        "309 point = 9 point × 21 lines + 6 point × (21 lines − 1)",
        "309ポイント＝9ポイント×21行＋6ポイント×（21行－1）",
    ),
    (
        "Height of kihon-hanmen = character size × number of characters per line × number of columns + column gap × (number of columns − 1)",
        "天地サイズ＝使用する文字サイズ×1行の行長×段数＋段間×（段数－1）",
    ),
    (
        "468 point = 9 point × 25 characters × 2 columns + 18 point × (2 columns − 1)",
        "468ポイント＝9ポイント×25字×2段＋18ポイント×（2段－1）",
    ),
    ("Horizontal writing mode with one column", "横組の1段の場合"),
    (
        "Width of kihon-hanmen = character size × number of characters per line",
        "左右サイズ＝使用する文字サイズ×1行の行長",
    ),
    (
        "315 point = 9 point × 35 characters",
        "315ポイント＝9ポイント×35字",
    ),
    (
        "Height of kihon-hanmen = character size × number of lines per page + line gap × (number of lines per page − 1)",
        "天地サイズ＝使用する文字サイズ×1ページの行数＋行間×（1ページの行数－1）",
    ),
    (
        "468 point = 9 point × 28 lines + 8 point × (28 lines − 1)",
        "468ポイント＝9ポイント×28行＋8ポイント×（28行－1）",
    ),
    (
        "Horizontal writing mode with multi columns",
        "横組の多段の場合",
    ),
    (
        "Width of kihon-hanmen = character size × number of characters per line × number of columns + column gap × (number of columns − 1)",
        "左右サイズ＝使用する文字サイズ×1行の行長×段数＋段間×（段数－1）",
    ),
    (
        "320 point = 8 point × 19 characters × 2 columns + 16 point × (2 columns − 1)",
        "320ポイント＝8ポイント×19字×2段＋16ポイント×（2段－1）",
    ),
    (
        "Height of kihon-hanmen = character size × number of lines per column + line gap × (number of lines per column − 1)",
        "天地サイズ＝使用する文字サイズ×1段の行数＋行間×（1段の行数－1）",
    ),
    (
        "476 point = 8 point × 40 lines + 4 point × (40 lines − 1)",
        "476ポイント＝8ポイント×40行＋4ポイント×（40行－1）",
    ),
];

/// Require both derivations in their published order so equal dimensions in different examples stay distinct.
fn ordered_passages(mut en: &str, mut ja: &str, passages: &[(&str, &str)]) -> bool {
    for &(english, japanese) in passages {
        let Some((_, next_en)) = en.split_once(english) else {
            return false;
        };
        let Some((_, next_ja)) = ja.split_once(japanese) else {
            return false;
        };
        en = next_en;
        ja = next_ja;
    }
    true
}

const GRID_PROGRESSION: [(&str, &str); 4] = [
    (
        "Characters are arranged from top to bottom, lines are arranged from right to left.",
        "文字は上から下に，行は右から左に配置する．",
    ),
    (
        "Columns are arranged from top to bottom. A book starts with the left (recto) side and progresses from right to left (see Figure 21).",
        "段は上から下に，ページは表面から開始，右から左に配置する（左方向から右方向に本は開いていく，Figure 21）．",
    ),
    (
        "Characters are arranged from left to right, and lines are arranged from top to bottom.",
        "文字は左から右に，行は上から下に配置する．",
    ),
    (
        "Columns are arranged from left to right. A book starts with the right (recto) side and progresses from left to right (see Figure 23).",
        "段は左から右に，ページは表面から開始，左から右に配置する（右方向から左方向に本は開いていく，Figure 23）．",
    ),
];

fn cut_in_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for (name, model) in [
        ("Jlreq.PageGrid.cut_partition", "cutRows"),
        ("Jlreq.PageGrid.cut_fit", "cutSlots"),
        ("Jlreq.PageGrid.cut_clearance", "cutMeasure"),
    ] {
        require("4.1.10", name, model, |en, ja| {
            en.contains("up to six characters should be one line")
                && en.contains("up to twenty characters should be two lines")
                && ja.contains("21字以上は3行")
                && ja.contains("6字までは1行")
                && en.contains("a fourth of an em of the heading character size")
                && en.contains("a half em of the base character size")
                && ja.contains("基本版面の文字サイズの整数倍とする")
                && ja.contains("全角以上，2倍未満とする")
                && en.contains("in the center of a two line space")
                && ja.contains("3行取りの中央に配置し")
                && en.contains("One cut-in heading is not set across two pages or two columns.")
                && ja.contains("2つの段にまたがって配置してはならない")
                && en.contains("only two lines of kihon-hanmen are left for the heading")
                && ja.contains("2行分の領域で配置する方法もある")
        });
    }
}

fn span_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for name in [
        "Jlreq.PageGrid.spanning_column",
        "Jlreq.PageGrid.spanning_override",
    ] {
        require("4.1.11", name, "spanColumn", |en, ja| {
            en.contains("the heading is set from the previous column")
                && en.contains("appears before the block direction center")
                && en.contains("If the heading block appears after the block direction center")
                && en.contains("the heading block is set from previous columns")
                && ja.contains("先頭の段を開始する段とする")
                && ja.contains("例えば1/2未満の位置")
                && ja.contains("すぐ上の段とする")
                && ja.contains("版面の領域をはみ出した場合は，上の段にする")
        });
    }
}

fn folding_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for (name, model) in [
        ("Jlreq.PageGrid.fold_address", "foldLine"),
        ("Jlreq.PageGrid.fold_domain", "foldLine"),
        ("Jlreq.PageGrid.heading_foot", "headingFoot"),
        ("Jlreq.PageGrid.future_start", "futureStart"),
        ("Jlreq.PageGrid.retained_columns", "keepColumn"),
        ("Jlreq.PageGrid.reserved_row", "reservedRow"),
        ("Jlreq.PageGrid.column_run", "columnRun"),
        ("Jlreq.PageGrid.first_opening", "firstOpening"),
        ("Jlreq.PageGrid.heading_limit", "headingLimit"),
        ("Jlreq.PageGrid.heading_column", "headingColumn"),
        ("Jlreq.PageGrid.picture_floor", "pictureFloor"),
    ] {
        require("4.1.11", name, model, |en, ja| {
            en.contains("main text lines are turned back before the heading block")
                && en.contains("the last column has less lines")
                && en.contains("Spanning block headings are not set at the bottom of columns")
                && en.contains("Full spanning block headings are moved to the top of the next page")
                && ja.contains("その前で折り返すようにする")
                && ja.contains("最も後ろになる段を空ける")
                && ja.contains("段の末尾に配置してはならない")
                && ja.contains("開始する段を1段下にする")
        });
    }
}

fn heading_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    folding_rules(&mut require);
    span_rules(&mut require);
    cut_in_rules(&mut require);
    for (name, model) in [
        ("Jlreq.PageGrid.first_unused_page", "alignPage"),
        ("Jlreq.PageGrid.first_permitted_side", "pageStart"),
        ("Jlreq.PageGrid.retry_page", "retryPage"),
    ] {
        require("4.1.4", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "Always begin with odd pages, i.e. new recto.",
                        "必ず奇数ページから開始する．改丁という．",
                    ),
                    (
                        "Always begin with new pages, regardless of even pages or odd pages",
                        "偶数ページか奇数ページかに関わらず，新しいページから開始する",
                    ),
                    (
                        "Always begin with even pages.",
                        "必ず偶数ページから開始する．",
                    ),
                    (
                        "In multicolumn format, begin with a new column.",
                        "段組の場合，新しい段から開始する．改段という．",
                    ),
                    ("Following previous text", "前の文章に続ける"),
                ],
            )
        });
    }
    for name in [
        "Jlreq.PageGrid.centered_heading",
        "Jlreq.PageGrid.heading_cell",
        "Jlreq.PageGrid.heading_oversize",
        "Jlreq.PageGrid.heading_prefix",
        "Jlreq.PageGrid.heading_charge",
    ] {
        require("4.1.6", name, "headingLeading", |en, ja| {
            en.contains("(line width in the block direction) × (line number) + (line gap) * (line number − 1)")
                && en.contains("Set the heading text at the center of the space")
                && ja.contains("行の幅×行数＋行間×（行数－1）")
                && ja.contains("複数行の領域の中央に配置する")
        });
    }
    for name in ["Jlreq.PageGrid.run_in_foot", "Jlreq.PageGrid.run_in_limit"] {
        require("4.1.9", name, "runInLine", |en, ja| {
            en.contains("is usually one em spacing of the base character size")
                && en.contains("may be set at the last line of the page")
                && ja.contains("基本版面の文字サイズの全角アキとする")
                && ja.contains("ページ末及び段組において段末に配置してよい")
        });
    }
    for name in [
        "Jlreq.PageGrid.heading_boundary",
        "Jlreq.PageGrid.heading_figures",
    ] {
        require("4.1.7", name, "headingFits", |en, ja| {
            en.contains("no space for following main text")
                && en.contains("In the case of vertical writing style on an even page, the heading block is set at the bottom of the page.")
                && en.contains("like for the odd page case")
                && ja.contains("縦組の奇数ページ，横組の奇数ページ及び横組の偶数ページ")
                && ja.contains("縦組の偶数ページの場合は，ページ末に見出しを配置する")
                && ja.contains("ただし，奇数ページと同様に，次ページに配置する方法もある")
                && ja.contains("次の段の先頭に配置する")
        });
    }
}

fn dividable_table_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for (name, model) in [
        ("Jlreq.PageGrid.table_omission", "tableHeader"),
        ("Jlreq.PageGrid.table_spreads", "tableHeader"),
        ("Jlreq.PageGrid.data_prefix", "dataPrefix"),
        ("Jlreq.PageGrid.table_group", "tableCount"),
        ("Jlreq.PageGrid.table_progress", "afterTable"),
        ("Jlreq.PageGrid.table_continuation", "afterTable"),
        ("Jlreq.PageGrid.table_clearance", "bodyLimit"),
    ] {
        require("4.4.6", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "position with specified line direction gap",
                        "少なくとも指定された空き量を確保して開始する",
                    ),
                    (
                        "The inline length of the table shall not hang out",
                        "表の基本版面の字詰め方向の幅は，基本版面における行長を超えないようにする",
                    ),
                    ("and between lines of the table", "表の行の境界で分割する"),
                    (
                        "Captions and header line shall not be divided",
                        "キャプション及びヘッダー行は，次の箇所で分割してはならない",
                    ),
                    (
                        "Between header with two lines",
                        "複数行となったキャプションの行間",
                    ),
                    (
                        "Between caption and header column",
                        "キャプションとヘッダー行との間",
                    ),
                    (
                        "Between header column and the first column of the content",
                        "ヘッダー行とそれにつづくヘッダーでない行との間",
                    ),
                    (
                        "The same header column shall also be set",
                        "先頭ページに掲げたものと同じ内容で掲げる",
                    ),
                    (
                        "if the following page is odd, there is usually no header column",
                        "次のページが奇数ページの場合は，ヘッダー行を掲げない",
                    ),
                    (
                        "the top KEISEN of the divided position shall be invisible",
                        "先頭側の分割位置の罫線は不可視",
                    ),
                    (
                        "both top and bottom KEISENs are visible",
                        "両方を可視とする方法もある",
                    ),
                ],
            )
        });
    }
}

fn illustration_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for (name, model) in [
        ("Jlreq.PageGrid.unique_release", "releases"),
        ("Jlreq.PageGrid.block_release", "atReference"),
    ] {
        require("4.3.2", name, model, |en, ja| {
            en.contains("are as close as possible to each other")
                && ja.contains("同一ページのできるだけ近い位置が望ましい")
        });
    }
    require(
        "4.3.3",
        "Jlreq.PageGrid.exclusive_edges",
        "overlapsBand",
        |en, ja| {
            en.contains("If base text is placed around illustrations")
                && ja.contains("図版を配置した周囲に本文のテキストを配置する場合")
        },
    );
    for name in [
        "Jlreq.PageGrid.wrap_clearance",
        "Jlreq.PageGrid.nine_cell_strip",
    ] {
        require("4.3.3", name, "wrapMeasure", |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "an integral multiple of the character size in use",
                        "使用する文字サイズの整数倍",
                    ),
                    ("1/4 of the line length", "行長の1/4"),
                    ("less than 9 characters", "9字以下"),
                ],
            )
        });
    }
    for (name, model) in [
        ("Jlreq.PageGrid.illustration_ratio", "keepsIllustration"),
        ("Jlreq.PageGrid.illustration_boundary", "keepsIllustration"),
        ("Jlreq.PageGrid.weighted_products", "weightedProduct"),
        ("Jlreq.PageGrid.covers_exactly", "coveringLines"),
        ("Jlreq.PageGrid.displaced_reference", "coveringLines"),
        ("Jlreq.PageGrid.first_movable", "movableOrigin"),
        ("Jlreq.PageGrid.fixed_band", "movableOrigin"),
        ("Jlreq.PageGrid.picture_clearance", "pictureRoom"),
        ("Jlreq.PageGrid.picture_registration", "pictureStream"),
        ("Jlreq.PageGrid.picture_count", "pictureStream"),
        ("Jlreq.PageGrid.shifted_suffix", "displacedSlot"),
        ("Jlreq.PageGrid.shifted_reference", "shiftedSlot"),
    ] {
        require("4.3.5", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "the illustration is placed directly after the line in which the anchor",
                        "リンクの指定が出現した行の直後に図版を配置する",
                    ),
                    (
                        "the relation between a and b is a ≧ 2b",
                        "aとbとの関係がa ≧ 2bの場合",
                    ),
                    (
                        "including the line with the anchor",
                        "リンクの指定がある行を含め図版の領域と重なる行は次のページに移動する",
                    ),
                    (
                        "the free area is filled with main text taken from the following page",
                        "図版を次のページに移動し，その空いた領域には，次のページから本文のテキストをもってくる",
                    ),
                    ("these proportions can be modified", "この比率は変更できる"),
                ],
            )
        });
    }
}

fn endnote_spacing(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "4.2.4",
        "Jlreq.PageGrid.endnote_reservation",
        "endnoteSlack",
        |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "minimum size of line gaps between the endnote and the base text",
                        "後注とその前後に配置する本文との最小の行間",
                    ),
                    (
                        "increase of the line gap after the endnote",
                        "後注の後ろを増やして処理する",
                    ),
                    ("line gap before the endnote is increased", "後注の前にとる"),
                ],
            )
        },
    );
    require(
        "4.5.3",
        "Jlreq.PageGrid.endnote_edges",
        "endnoteSlack",
        |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "the adjustment is done between the endnote and the main text just after the endnote",
                        "後注とその後ろにくる本文の間",
                    ),
                    (
                        "when endnotes are only set at the very end of the hanmen or the column",
                        "版面又は段の末尾にだけ後注を配置する場合",
                    ),
                    (
                        "the adjustment is done between the endnote and the main text before the endnote",
                        "後注とその前にくる本文の間",
                    ),
                ],
            )
        },
    );
}

fn endnote_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    endnote_spacing(&mut require);
    for (name, model) in [
        ("Jlreq.PageGrid.endnote_cells", "endnoteFirst"),
        ("Jlreq.PageGrid.endnote_indent", "endnoteLine"),
        ("Jlreq.PageGrid.endnote_room", "endnoteLine"),
    ] {
        require("4.2.4", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "indent length should be around two characters sizes",
                        "字下げは，基本版面の文字サイズの2倍くらい",
                    ),
                    (
                        "integer-based number of times the endnote character size",
                        "後注の行長は，後注の文字サイズの整数倍",
                    ),
                    (
                        "bottom edge of the kihon-hanmen or column area",
                        "版面又は段の領域の下端（縦組）又は右端（横組）",
                    ),
                    (
                        "16 point = 387 point − 7 point × 53 characters",
                        "16ポイント＝387ポイント－7ポイント×53字",
                    ),
                    (
                        "23 point = 387 point − 7 point × 52 characters",
                        "23ポイント＝387ポイント－7ポイント×52字",
                    ),
                    (
                        "one or two full-width character sizes longer than the first line",
                        "1行目より，後注の文字サイズの2倍又は全角",
                    ),
                ],
            )
        });
    }
}

fn section_sidenote_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for (name, model) in [
        ("Jlreq.PageGrid.sidenote_overflow", "sideOverflow"),
        ("Jlreq.PageGrid.sidenote_surplus", "sideSpace"),
    ] {
        require("4.2.6", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "the last page of the section following the base text",
                        "奇数ページ・偶数ページに関わらず，その部分の最終ページ",
                    ),
                    (
                        "the top of the next page or the top of the first column",
                        "はみ出しは，次ページの先頭段から配置し",
                    ),
                    (
                        "the remaining space is usually inserted after the sidenote",
                        "傍注の後ろにとる方法が多い",
                    ),
                ],
            )
        });
    }
}

fn parallel_area_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for (name, model) in [
        ("Jlreq.PageGrid.parallel_measure", "parallelMeasure"),
        ("Jlreq.PageGrid.parallel_characters", "parallelCharacters"),
        ("Jlreq.PageGrid.parallel_mode", "parallelMode"),
        ("Jlreq.PageGrid.parallel_replay", "savedParallelArea"),
        ("Jlreq.PageGrid.parallel_gap", "parallelGap"),
        ("Jlreq.PageGrid.parallel_spacing", "parallelSpacing"),
        ("Jlreq.PageGrid.parallel_default", "parallelReservation"),
        ("Jlreq.PageGrid.parallel_clearance", "parallelReservation"),
    ] {
        require("4.2.7", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    ("one or two levels smaller", "1段階又は2段階小さくする"),
                    (
                        "an integer based multiple of the character size of notes",
                        "注の文字サイズの整数倍にする",
                    ),
                    ("basically a half em", "文字サイズの二分が基準である"),
                    ("one third em", "文字サイズの三分くらい"),
                    (
                        "around double the em character size of the main text",
                        "基本版面の本文部分の文字サイズの2倍くらい",
                    ),
                    (
                        "the line gap within the parallel-note itself",
                        "指定がないときは並列注の行間の大きさ",
                    ),
                ],
            )
        });
    }
}

fn parallel_position_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for (name, model) in [
        ("Jlreq.PageGrid.parallel_frame", "parallelFrame"),
        ("Jlreq.PageGrid.parallel_before", "parallelBefore"),
        ("Jlreq.PageGrid.parallel_bands", "parallelBands"),
        ("Jlreq.PageGrid.parallel_edge", "parallelEdge"),
        ("Jlreq.PageGrid.parallel_outside", "parallelEdge"),
        ("Jlreq.PageGrid.parallel_alignment", "parallelEdge"),
    ] {
        require("4.2.7", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "the same as the size of the main text",
                        "本文部分の行送り方向のサイズとそろえる",
                    ),
                    ("the right edge of the target word", "該当項目の文字の右端"),
                    ("the right edge of the parallel-note", "並列注全体の最右端"),
                    ("the upper edge of the target word", "該当項目の文字の上端"),
                    ("the upper edge of the parallel-note", "並列注全体の最上端"),
                ],
            )
        });
    }
}

fn parallel_note_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    parallel_area_rules(&mut require);
    parallel_position_rules(&mut require);
    for (name, model) in [
        ("Jlreq.PageGrid.parallel_choice", "parallelChoice"),
        ("Jlreq.PageGrid.parallel_leaves", "parallelLeaves"),
        ("Jlreq.PageGrid.parallel_limit_reached", "parallelLeaves"),
        ("Jlreq.PageGrid.parallel_cut", "parallelCut"),
        ("Jlreq.PageGrid.parallel_leaf_target", "parallelLeafTarget"),
        ("Jlreq.PageGrid.parallel_suffix", "parallelRequired"),
        ("Jlreq.PageGrid.parallel_spread", "parallelSplit"),
    ] {
        require("4.2.7", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "not within the page but within the spread",
                        "見開きを単位とした調整の処理を行う方法もある",
                    ),
                    (
                        "the bottom of parallel-note area",
                        "並列注の領域の末尾から配置していく",
                    ),
                    (
                        "the top of the next page or next spread",
                        "次のページ又は見開きの先頭に配置する",
                    ),
                ],
            )
        });
    }
    for (name, model) in [
        ("Jlreq.PageGrid.parallel_bounds", "parallelLookup"),
        ("Jlreq.PageGrid.parallel_reference", "parallelLookup"),
        ("Jlreq.PageGrid.parallel_entries", "parallelRows"),
        ("Jlreq.PageGrid.parallel_room", "parallelRoom"),
        ("Jlreq.PageGrid.parallel_prefix", "parallelCount"),
        ("Jlreq.PageGrid.parallel_carry", "parallelCount"),
        ("Jlreq.PageGrid.parallel_target", "parallelTarget"),
        ("Jlreq.PageGrid.parallel_nearest", "parallelStart"),
        ("Jlreq.PageGrid.parallel_passes", "parallelShifts"),
        ("Jlreq.PageGrid.parallel_packed", "parallelShifts"),
    ] {
        require("4.2.7", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    ("the right edge of the target word", "該当項目の文字の右端"),
                    ("the upper edge of the target word", "該当項目の文字の上端"),
                    (
                        "the line gap within the parallel-note itself",
                        "指定がないときは並列注の行間の大きさ",
                    ),
                    (
                        "the instructed line gap or corresponding position",
                        "本文の該当箇所又は直前の並列注",
                    ),
                    (
                        "the bottom of parallel-note area",
                        "並列注の領域の末尾から配置していく",
                    ),
                    (
                        "the top of the parallel-note area with appropriate line gap",
                        "先頭から出現順に，各並列注の間に所定の空き量",
                    ),
                    (
                        "the top of the next page or next spread",
                        "次のページ又は見開きの先頭に配置する",
                    ),
                    (
                        "the instructed line gap is inserted between",
                        "その配置した並列注の後ろに所定の空き量",
                    ),
                ],
            )
        });
    }
}

fn sidenote_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    section_sidenote_rules(&mut require);
    require(
        "4.2.6",
        "Jlreq.PageGrid.sidenote_column",
        "sideColumn",
        |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "the left side of the odd page of the spread",
                        "見開き内に付いている合印に対応する注を，奇数ページの左端",
                    ),
                    (
                        "sidenotes are aligned to the left side of the lowest column",
                        "多段組では最下段の左端にそろえて配置する",
                    ),
                ],
            )
        },
    );
    for name in [
        "Jlreq.PageGrid.sidenote_order",
        "Jlreq.PageGrid.sidenote_progress",
        "Jlreq.PageGrid.sidenote_table",
    ] {
        require("4.2.6", name, "sideBand", |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "the overflowed part may be inserted before the sidenotes",
                        "入りきらない傍注部分を，直後の見開き",
                    ),
                    (
                        "the next reference mark in an odd page",
                        "次の見開きの合印に対応する傍注の前に挿入する",
                    ),
                ],
            )
        });
    }
    require(
        "4.2.6",
        "Jlreq.PageGrid.sidenote_rule",
        "sideEdge",
        |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "A thin line is inserted",
                        "傍注とその前に配置する本文との間を区切るための罫線",
                    ),
                    (
                        "The left side of the last line of the sidenotes is aligned to the left edge",
                        "傍注の左端は，版面又は段の領域の最左端",
                    ),
                ],
            )
        },
    );
}

fn footnote_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for (name, model) in [
        ("Jlreq.PageGrid.carry_first", "notePrefix"),
        ("Jlreq.PageGrid.carried_run", "carriedNote"),
        ("Jlreq.PageGrid.carried_clearance", "carriedNote"),
        ("Jlreq.PageGrid.maximal_note_prefix", "notePrefix"),
        ("Jlreq.PageGrid.reserved_note_prefix", "reserveNotes"),
        ("Jlreq.PageGrid.picture_note_prefix", "reserveNotes"),
    ] {
        require("4.2.5", name, model, |en, ja| {
            en.contains("the overflowed part of the footnotes is inserted before the footnotes of the next page or next column")
                && ja.contains("入りきらない脚注部分を次ページ又は次の段に，そのページ又は段に入る脚注の前に挿入する")
                && en.contains("The bottom line of footnotes is aligned to the edge")
                && ja.contains("脚注の下端は，版面又は段の領域の最下端にそろえる")
        });
    }
    for (name, model) in [
        ("Jlreq.PageGrid.note_remainder", "noteRoom"),
        ("Jlreq.PageGrid.reserved_note_prefix", "reserveNotes"),
        ("Jlreq.PageGrid.picture_note_prefix", "reserveNotes"),
        ("Jlreq.PageGrid.note_clearance", "admitNote"),
        ("Jlreq.PageGrid.carried_clearance", "carriedNote"),
    ] {
        require("4.2.5", name, model, |en, ja| {
            en.contains("a half em of a footnote character size")
                && ja.contains("脚注の文字サイズの二分くらい")
                && en.contains("The line gap between the line and the footnote is slightly wider")
                && ja.contains("区切るための罫線と脚注との行間は，脚注の行間よりやや広く")
        });
    }
    for name in [
        "Jlreq.PageGrid.whole_footnote_cells",
        "Jlreq.PageGrid.no_footnote_cell",
    ] {
        require("4.2.5", name, "noteMeasure", |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "line length of footnotes should be multiples of the character size",
                        "脚注の行長は，脚注の文字サイズの整数倍",
                    ),
                    (
                        "the insertion of left side spacing",
                        "行長との差は，左端にとり",
                    ),
                    (
                        "306 point = 7 point × 43 characters + 5 point",
                        "306ポイント＝7ポイント×43字＋5ポイント",
                    ),
                    (
                        "315 point = 7 point × 45 characters",
                        "315ポイント＝7ポイント×45字",
                    ),
                ],
            )
        });
    }
}

fn line_spacing(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "4.5.1",
        "Jlreq.PageGrid.single_cell",
        "coveringLines",
        |en, ja| {
            en.contains("When setting lines in pages or columns")
                && ja.contains("各ページや段に行を配置していく場合")
        },
    );
    require(
        "4.5.2",
        "Jlreq.PageGrid.measured_clearance",
        "coveringLines",
        |en, ja| {
            en.contains("line gap specified for the paragraphs")
                && ja.contains("段落で指定されている行間を確保")
        },
    );
}

fn label_visibility(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for (name, model) in [
        ("Jlreq.PageGrid.omitted_number", "labelExceptions"),
        ("Jlreq.PageGrid.selected_leaf", "selectedLeaves"),
        ("Jlreq.PageGrid.label_sides", "leafCopy"),
        ("Jlreq.PageGrid.blank_leaves", "bookLabels"),
        ("Jlreq.PageGrid.unnumbered_heads", "bookLabels"),
        ("Jlreq.PageGrid.label_direction", "labelFrame"),
        ("Jlreq.PageGrid.number_adjacent", "numberAdjacent"),
        ("Jlreq.PageGrid.number_corner", "numberAdjacent"),
        ("Jlreq.PageGrid.number_overlap", "numberOverlap"),
        ("Jlreq.PageGrid.number_outside", "numberOverlap"),
    ] {
        require("2.6.3", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "Place running heads on both even pages and odd pages",
                        "柱を偶数ページ及び奇数ページの両方に配置する方式",
                    ),
                    (
                        "Place running heads only on odd pages",
                        "柱を奇数ページのみに配置する方式",
                    ),
                    (
                        "on the even pages, and a lower-level title",
                        "偶数ページに章などのアウトラインレベルの高い見出し",
                    ),
                    (
                        "it is more common to set running heads and page numbers horizontally",
                        "縦組の書籍における柱・ノンブルの組方向は，横組とする場合が多い",
                    ),
                    (
                        "Pages on which running heads should be hidden",
                        "柱を表示しないページ",
                    ),
                    ("Blank pages.", "白ページ"),
                    (
                        "Pages on which running heads may be hidden",
                        "柱を表示しなくてもよいページ",
                    ),
                    (
                        "Pages on which page numbers should be hidden",
                        "ノンブルを表示しないページ",
                    ),
                    (
                        "a table is positioned adjacent to the page number",
                        "ノンブルの配置領域が，図版などと重なったページ",
                    ),
                    ("Blank pages.", "白ページ"),
                    (
                        "move the page numbers to the center of the margin at the foot of the page",
                        "ノンブルを地の中央に移動して表示する方法",
                    ),
                    (
                        "page numbers continue throughout the whole book",
                        "1冊の本を通して数字を連続させる方法",
                    ),
                ],
            )
        });
    }
}

fn label_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    label_visibility(&mut require);
    for (name, model) in [
        ("Jlreq.PageGrid.paired_labels", "pairInset"),
        ("Jlreq.PageGrid.fore_labels", "foreEdge"),
    ] {
        require("2.6.1", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "double or one and a half times the character size",
                        "文字サイズの2倍アキ又は1.5倍アキ",
                    ),
                    (
                        "page number should be set on the left side",
                        "左ページではノンブルを左側に",
                    ),
                    (
                        "page number should be set on the right side",
                        "右ページではノンブルを右側に",
                    ),
                    ("same as that of the line gap", "基本版面の行間とする"),
                    (
                        "approximately four kihon-hanmen characters",
                        "天から基本版面の文字サイズで4倍くらい",
                    ),
                    (
                        "approximately five kihon-hanmen characters",
                        "地から基本版面の文字サイズで5倍くらい",
                    ),
                ],
            )
        });
    }
    for (name, model) in [
        ("Jlreq.PageGrid.label_gap", "marginGap"),
        ("Jlreq.PageGrid.label_default", "marginGap"),
        ("Jlreq.PageGrid.outer_label", "marginOrigin"),
    ] {
        require("2.6.1", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "positions of running heads and page numbers should be specified relative to the kihon-hanmen",
                        "基本版面との相対的な位置関係で設定する",
                    ),
                    (
                        "9 points above the kihon-hanmen",
                        "基本版面との上下方向の空き量は9ポイント",
                    ),
                    (
                        "9 points from the left edge",
                        "基本版面との左右方向の空き量",
                    ),
                    (
                        "one em space as established for the kihon-hanmen",
                        "基本版面の文字サイズの全角アキとする",
                    ),
                    (
                        "take more vertical space than the character size",
                        "文字サイズよりやや大きくする",
                    ),
                    (
                        "one em space to the right",
                        "左端の延長線から基本版面の文字サイズの全角アキだけ右に寄せた位置",
                    ),
                    (
                        "or one full-width space to left of the right edge",
                        "右端の延長線から基本版面の文字サイズの全角アキだけ左に寄せた位置",
                    ),
                ],
            )
        });
    }
}

fn protruding_scripts(en: &str, ja: &str) -> bool {
    ordered_passages(
        en,
        ja,
        &[
            (
                "objects might jut into the interlinear space",
                "文字の大きさなどにより行間にはみ出して配置する場合がある",
            ),
            ("Ornament characters", "添え字"),
            (
                "the very top line of the hanmen or column area, the part of the object that juts out is set outside of the hanmen or column area",
                "はみ出した部分を先頭行に接する版面又は段の領域の外側に配置する",
            ),
            ("ornamented characters", "添え字"),
            (
                "the very end line of the hanmen or column area, the part of the objects that juts out is set outside of the hanmen or column area",
                "はみ出した部分を末尾行に接する版面又は段の領域の外側に配置する",
            ),
            ("ornamented characters", "添え字"),
        ],
    )
}

fn interlinear_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    require(
        "4.2.3",
        "Jlreq.PageGrid.mark_advance",
        "bandDepth",
        |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "Reference marks do not affect the default line gap",
                        "場合でも，その行間は変更しない",
                    ),
                    (
                        "attached to the word set in the first line of the page or column",
                        "版面又は段の先頭の行に合印中の文字",
                    ),
                    (
                        "set touching the outside of the hanmen or column area",
                        "版面の外側に接して配置する",
                    ),
                ],
            )
        },
    );
    for (name, model) in [
        ("Jlreq.PageGrid.script_advance", "bandDepth"),
        ("Jlreq.PageGrid.script_edge", "markedSlot"),
    ] {
        require("4.5.1", name, model, protruding_scripts);
    }
    for (name, model) in [
        ("Jlreq.PageGrid.retained_bands", "bandDepth"),
        ("Jlreq.PageGrid.interlinear_cells", "markedSlot"),
        ("Jlreq.PageGrid.interlinear_edge", "markedSlot"),
    ] {
        require("4.5.1", name, model, |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "The following objects should be set in the interlinear space",
                        "次のような例では，行間に配置する",
                    ),
                    ("Ruby", "ルビ"),
                    ("Emphasis dots", "圏点"),
                    ("Interlinear reference marks", "行間に配置する合印"),
                    (
                        "these objects are set out of the hanmen or the column area",
                        "先頭行に接する版面又は段の領域の外側に配置する",
                    ),
                    (
                        "ruby, emphasis dots and sidelines at the right side",
                        "親文字の右側に付けるルビ，圏点及び傍線",
                    ),
                    (
                        "ruby and emphasis dots above the character",
                        "親文字の上側に付けるルビ及び圏点",
                    ),
                    (
                        "reference marks between lines",
                        "縦組及び横組みにおける行間に配置する合印",
                    ),
                ],
            )
        });
    }
}

fn reference_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for name in ["Jlreq.PageGrid.mark_end", "Jlreq.PageGrid.mark_head"] {
        require("4.2.3", name, "markOrigin", |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "the bottom edges of the character frames of the target word",
                        "該当項目の最下端とをそろえる",
                    ),
                    (
                        "and the target word are aligned",
                        "該当項目の最右端とをそろえる",
                    ),
                    ("are aligned at the top of the line", "先頭を行頭にそろえる"),
                    (
                        "may jut out of the bottom of the target word",
                        "最下端又は最右端よりはみ出してもよい",
                    ),
                ],
            )
        });
    }
}

fn page_rules(mut require: impl FnMut(&str, &str, &str, Premise)) {
    for name in [
        "Jlreq.PageGrid.closing_capacity",
        "Jlreq.PageGrid.closing_address",
        "Jlreq.PageGrid.closing_prefix",
        "Jlreq.PageGrid.closing_grid",
    ] {
        require("4.1.5", name, "closingHeight", |en, ja| {
            ordered_passages(
                en,
                ja,
                &[
                    (
                        "the last pages are treated as the same",
                        "最終ページも同じ扱いとなる",
                    ),
                    (
                        "the remaining space of preceding columns is left as-is",
                        "改段の場合，その指定直前",
                    ),
                    (
                        "There is no need to align line numbers",
                        "各段に配置する行数はそろえないでよい",
                    ),
                    (
                        "the last column may have a smaller number of lines",
                        "最も右にくる段末を空ける",
                    ),
                ],
            )
        });
    }
    require(
        "2.6.2",
        "Jlreq.PageGrid.paired_sides",
        "spreadSide",
        |en, ja| {
            en.contains("even page and the left-hand page is always an odd page")
                && en.contains("even page and the right-hand page is always an odd page")
                && ja.contains("右ページは偶数ページ，左ページは奇数ページ")
                && ja.contains("左ページは偶数ページ，右ページは奇数ページ")
        },
    );
    require(
        "2.3.2",
        "Jlreq.PageGrid.column_partition",
        "columnAddress",
        |en, ja| ordered_passages(en, ja, &GRID_PROGRESSION),
    );
    for name in [
        "Jlreq.PageGrid.reading_edge",
        "Jlreq.PageGrid.relative_cells",
    ] {
        require("2.3.2", name, "onPage", |en, ja| {
            ordered_passages(en, ja, &GRID_PROGRESSION)
        });
    }
    for name in ["Jlreq.PageGrid.leading_cell", "Jlreq.PageGrid.outside_grid"] {
        require("2.3.2", name, "lineOrigin", |en, ja| {
            ordered_passages(en, ja, &GRID_PROGRESSION)
        });
    }
    for (name, model) in [
        ("Jlreq.PageGrid.examples", "dimensions"),
        ("Jlreq.PageGrid.interior_gaps", "span"),
        ("Jlreq.PageGrid.native_products", "span"),
        ("Jlreq.PageGrid.checked_span", "checkedSpan"),
        ("Jlreq.PageGrid.axis_exchange", "dimensions"),
    ] {
        require("2.4.2", name, model, |en, ja| {
            ordered_passages(en, ja, &GRID_CALCULATIONS)
        });
    }
}

fn pair_links(entries: &[Entry], violations: &mut Vec<String>) {
    for (name, model) in [
        ("pair_membership", "pairedKeys"),
        ("literal_nul", "pairedKeys"),
        ("occurrence_padding", "occurrenceKey"),
        ("occurrence_missing", "occurrenceKey"),
    ] {
        let theorem = format!("Jlreq.Appendix.{name}");
        if !links(entries, &theorem, "A.27", model) {
            violations.push(format!("{CATALOGUE} must connect {theorem} to A.27"));
        }
    }
}

fn project_decisions(entries: &[Entry], violations: &mut Vec<String>) {
    for (theorem, address, model) in [
        ("Jlreq.Wire.tab_supply", TAB_POLICY, "tabSupply"),
        ("Jlreq.Wire.display_fee", LINE_COST, "displayFee"),
        ("Jlreq.Appendix.least_units", RESOLUTION, "layoutUnits"),
    ] {
        if !links(entries, theorem, address, model) {
            violations.push(format!("{CATALOGUE} must connect {theorem} to {address}"));
        }
    }
}

fn compare(prose: &Prose, entries: &[Entry]) -> Vec<String> {
    let mut violations = Vec::new();
    if !prose.get("3.2.4").is_some_and(|[en, ja]| {
        en.contains("full-width and fixed-space Western characters and European numerals are treated as members of the ideographic characters (cl-19) class")
            && ja.contains("全角のモノスペースのアラビア数字の文字クラスは，漢字等（cl-19）として扱う")
    }) {
        violations.push("§3.2.4 no longer assigns full-width numerals to cl-19".to_owned());
    }
    if !prose.get("3.2.6").is_some_and(|[en, ja]| {
        en.contains("proportional Western characters and European numerals are treated as members of the Western characters (cl-27) class")
            && en.contains("half- and fixed-width European numerals, when mixed with Japanese text, are treated as members of the grouped numerals (cl-24) class")
            && ja.contains("プロポーショナルな欧字・アラビア数字の文字クラスは，欧文用文字（cl-27）として扱う")
            && ja.contains("半角のアラビア数字がある．このアラビア数字の文字クラスは，この文書では連数字中の文字（cl-24）として扱う")
    }) {
        violations.push("§3.2.6 no longer distinguishes cl-27 from cl-24 numerals".to_owned());
    }
    pair_links(entries, &mut violations);
    project_decisions(entries, &mut violations);
    let pair = "前に配置する連数字中の文字（cl-24）と後ろに配置する欧文用文字（cl-27）との字間で";
    if !prose.get("C.2#10").is_some_and(|[en, ja]| {
        en.contains("allow a line to break between preceding grouped numerals (cl-24) and trailing Western characters (cl-27), and the other is not to")
            && ja.starts_with(pair)
            && ja.ends_with("は，分割可とする方法と，分割不可とする方法とがある．")
    }) {
        violations.push("§C.2#10 no longer offers both break choices at cl-24 × cl-27".to_owned());
    }
    if !prose.get("E.2#9").is_some_and(|[en, ja]| {
        en.contains("alternative way to give a third order opportunity for inter-character spacing expansion")
            && en.contains("maximum of a quarter em space, with respect to the corresponding character size")
            && en.contains("between a preceding grouped numeral (cl-24) and a trailing Western character (cl-27)")
            && ja.starts_with(pair)
            && ja.ends_with("優先順位が第3段階の最大で四分アキまで文字サイズ比で均等に空ける処理は可とする方法もある．")
    }) {
        violations.push("§E.2#9 no longer offers optional third stage expansion up to a quarter em at cl-24 × cl-27".to_owned());
    }
    let mut require = |address: &str, theorem: &str, model: &str, holds: Premise| {
        if !prose.get(address).is_some_and(|[en, ja]| holds(en, ja)) {
            violations.push(format!(
                "§{address} no longer states the premises of {theorem} in both languages"
            ));
        }
        if !links(entries, theorem, address, model) {
            violations.push(format!("{CATALOGUE} must connect {theorem} and {model} to §{address} and its Rust implementation"));
        }
    };
    for theorem in [
        "Jlreq.Appendix.long_occurrence",
        "Jlreq.Appendix.nul_fallback",
    ] {
        require("3.9.2", theorem, "resolveOccurrence", |en, ja| {
            en.contains("JIS X 4051 states that it is implementation-defined how to handle characters that are not explicitly mentioned")
                && ja.contains("それぞれの文字クラスに追加するか否かは，処理系定義とする")
        });
    }
    label_rules(&mut require);
    interlinear_rules(&mut require);
    reference_rules(&mut require);
    page_rules(&mut require);
    line_spacing(&mut require);
    illustration_rules(&mut require);
    dividable_table_rules(&mut require);
    endnote_rules(&mut require);
    sidenote_rules(&mut require);
    parallel_note_rules(&mut require);
    footnote_rules(&mut require);
    heading_rules(&mut require);
    line_rules(&mut require);
    mono_ruby(&mut require);
    composition(&mut require);
    declared_breaks(&mut require);
    table_edges(&mut require);
    dot_notes(&mut require);
    head_and_space_notes(&mut require);
    grouped_sign(&mut require);
    expansion_classes(&mut require);
    expansion_notes(&mut require);
    individual_breaks(&mut require);
    break_classes(&mut require);
    kinsoku(&mut require);
    appendix(require);
    violations
}

#[cfg(test)]
mod tests {
    use super::{CATALOGUE, catalogue, compare};

    #[test]
    fn the_rounding_convention_is_the_project_decision() {
        let text = include_str!("../../../docs/adr/0007-two-scalars-and-the-fixed-point-unit.md");
        assert!(super::independent_ceilings(text));
        assert!(!super::independent_ceilings(&text.replace('⌈', "⌊")));
        assert!(!super::independent_ceilings(
            &text.replace("independently", "in aggregate")
        ));
    }

    #[test]
    fn two_scalar_rows_require_both_tone_bar_descriptions_and_order() {
        let html = include_str!("../../../spec/snapshot/index.html");
        let decision =
            include_str!("../../../docs/adr/0007-two-scalars-and-the-fixed-point-unit.md");
        let (_, entries) = published();
        for fragment in [
            "<td>02E5</td>",
            "<td>&lt;02E5, 02E9&gt;</td>",
            "MODIFIER LETTER EXTRA-HIGH TONE BAR, MODIFIER LETTER EXTRA-LOW TONE BAR",
            "声調記号超高",
            "声調記号下降調",
        ] {
            assert!(html.contains(fragment));
            let altered = html.replace(fragment, "absent");
            let tabs = include_str!("../../../docs/decisions/tab-line-correspondence.md");
            let cost = include_str!("../../../docs/decisions/line-break-cost.md");
            let policies = super::Policies {
                units: decision,
                tabs,
                cost,
            };
            let findings = super::check_sources(&altered, policies, &entries);
            assert!(
                findings.iter().any(|line| line.contains("A.27")),
                "accepted {fragment}"
            );
        }
    }

    const REWRITES: &[(&str, usize, &str, &str)] = &[
        (
            "3.7.4",
            0,
            "the first priority is before the math symbols (cl-17)",
            "the first priority is after the math symbols (cl-17)",
        ),
        (
            "3.7.4",
            0,
            "and the next is before the math operators (cl-18)",
            "and the next is after the math operators (cl-18)",
        ),
        (
            "3.7.4",
            1,
            "まず等号類（cl-17）の前で2行に分割するとよい",
            "まず等号類（cl-17）の後ろで2行に分割するとよい",
        ),
        (
            "3.7.4",
            1,
            "演算記号（cl-18）の前で2行に分割するとよい",
            "演算記号（cl-18）の後ろで2行に分割するとよい",
        ),
        (
            "3.6.1",
            0,
            "the same numbers of tab positions and tab types as the number of tab signs",
            "any number of tab positions and tab types",
        ),
        (
            "3.6.1",
            1,
            "1行中に挿入したタブ記号の数だけのタブ位置とそのタブ種を指定する．",
            "1行中に挿入したタブ記号の数にかかわらずタブ位置とタブ種を指定する．",
        ),
        (
            "3.7.2",
            0,
            "When there are line break marks in the furiwake-gyou, the line is broken in the indicated places.",
            "When there are line break marks in the furiwake-gyou, the line breaks at any position.",
        ),
        (
            "3.7.2",
            1,
            "同一の振分け行とする文字列中に改行の指定がある場合は，その指定箇所で振分け行を分割する．",
            "同一の振分け行とする文字列中に改行の指定がある場合は，指定箇所以外で振分け行を分割する．",
        ),
        (
            "4.2.7",
            0,
            "the same as the size of the main text",
            "independent of the size of the main text",
        ),
        (
            "4.2.7",
            1,
            "本文部分の行送り方向のサイズとそろえる",
            "並列注の行数で決める",
        ),
        (
            "4.2.7",
            0,
            "the right edge of the target word",
            "the left edge of the target word",
        ),
        ("4.2.7", 1, "並列注全体の最上端", "並列注全体の最下端"),
        ("4.2.7", 0, "one or two levels smaller", "the same size"),
        (
            "4.2.7",
            1,
            "注の文字サイズの整数倍にする",
            "本文の文字サイズの整数倍にする",
        ),
        ("4.2.7", 0, "basically a half em", "basically a full em"),
        (
            "4.2.7",
            1,
            "基本版面の本文部分の文字サイズの2倍くらい",
            "注の文字サイズの2倍くらい",
        ),
        (
            "4.2.7",
            0,
            "not within the page but within the spread",
            "only within the page",
        ),
        (
            "4.2.7",
            1,
            "見開きを単位とした調整の処理を行う方法もある",
            "ページの末尾にそろえる",
        ),
        (
            "4.2.7",
            0,
            "the upper edge of the target word",
            "the lower edge of the target word",
        ),
        ("4.2.7", 1, "該当項目の文字の右端", "該当項目の文字の左端"),
        (
            "4.2.7",
            0,
            "the line gap within the parallel-note itself",
            "the line gap within the main text",
        ),
        (
            "4.2.7",
            1,
            "指定がないときは並列注の行間の大きさ",
            "指定がないときは本文の行間の大きさ",
        ),
        (
            "4.2.7",
            0,
            "the bottom of parallel-note area",
            "the middle of the page",
        ),
        (
            "4.2.7",
            1,
            "並列注の領域の末尾から配置していく",
            "並列注の領域の先頭から配置していく",
        ),
        (
            "4.2.7",
            0,
            "the instructed line gap is inserted between",
            "no gap is inserted between",
        ),
        (
            "4.2.7",
            1,
            "その配置した並列注の後ろに所定の空き量",
            "その配置した並列注の後ろに本文の空き量",
        ),
        (
            "4.2.6",
            0,
            "the last page of the section",
            "the first page of the section",
        ),
        (
            "4.2.6",
            0,
            "the top of the next page",
            "the foot of the next page",
        ),
        ("4.2.6", 0, "after the sidenote", "before the sidenote"),
        (
            "4.2.6",
            1,
            "奇数ページ・偶数ページに関わらず",
            "奇数ページに限り",
        ),
        ("4.2.6", 1, "次ページの先頭段から", "次ページの最下段から"),
        ("4.2.6", 1, "傍注の後ろにとる", "傍注の前にとる"),
        (
            "4.2.6",
            0,
            "the overflowed part may be inserted before",
            "the overflowed part must follow",
        ),
        (
            "4.2.6",
            1,
            "次の見開きの合印に対応する傍注の前に挿入する",
            "次の見開きの合印に対応する傍注の後ろに挿入する",
        ),
        (
            "4.2.6",
            0,
            "A thin line is inserted",
            "A thick line is inserted",
        ),
        (
            "4.2.6",
            1,
            "版面又は段の領域の最左端",
            "版面又は段の領域の最右端",
        ),
        (
            "4.2.6",
            0,
            "the left side of the odd page of the spread",
            "the right side of the even page of the spread",
        ),
        ("4.2.6", 1, "奇数ページの左端", "偶数ページの右端"),
        (
            "4.2.6",
            0,
            "the left side of the lowest column",
            "the left side of the highest column",
        ),
        (
            "4.2.6",
            1,
            "多段組では最下段の左端",
            "多段組では最上段の左端",
        ),
        (
            "4.5.3",
            0,
            "the adjustment is done between the endnote and the main text just after the endnote",
            "the leading gap",
        ),
        ("4.5.3", 1, "後注とその前にくる本文の間", "本文に重ねる"),
        (
            "4.2.4",
            0,
            "minimum size of line gaps between the endnote and the base text",
            "the leading gap",
        ),
        ("4.2.4", 1, "後注の前にとる", "本文に重ねる"),
        (
            "4.2.4",
            0,
            "integer-based number of times the endnote character size",
            "fractions of a cell",
        ),
        (
            "4.2.4",
            1,
            "16ポイント＝387ポイント－7ポイント×53字",
            "18ポイント＝387ポイント－7ポイント×53字",
        ),
        (
            "4.2.4",
            0,
            "one or two full-width character sizes longer than the first line",
            "three cells longer",
        ),
        (
            "4.2.4",
            1,
            "1行目より，後注の文字サイズの2倍又は全角",
            "3倍とする",
        ),
        ("4.5.1", 0, "Ornament characters", "Brackets"),
        ("4.5.1", 1, "添え字", "括弧"),
        (
            "4.5.1",
            0,
            "the very top line of the hanmen or column area",
            "an interior line",
        ),
        (
            "4.5.1",
            1,
            "はみ出した部分を先頭行に接する版面又は段の領域の外側に配置する",
            "はみ出した部分を内側に配置する",
        ),
        (
            "4.5.1",
            0,
            "the very end line of the hanmen or column area",
            "a middle line",
        ),
        (
            "4.5.1",
            1,
            "はみ出した部分を末尾行に接する版面又は段の領域の外側に配置する",
            "はみ出した部分を内側に配置する",
        ),
        ("4.5.1", 0, "ornamented characters", "numeric characters"),
        (
            "4.5.1",
            0,
            "The following objects should be set in the interlinear space",
            "These objects fill the column",
        ),
        (
            "4.5.1",
            1,
            "次のような例では，行間に配置する",
            "行中に配置する",
        ),
        (
            "4.5.1",
            0,
            "these objects are set out of the hanmen or the column area",
            "these objects are set in the column area",
        ),
        (
            "4.5.1",
            1,
            "先頭行に接する版面又は段の領域の外側に配置する",
            "版面の内側に配置する",
        ),
        (
            "4.2.3",
            0,
            "Reference marks do not affect the default line gap",
            "Reference marks change the default line gap",
        ),
        (
            "4.2.3",
            1,
            "場合でも，その行間は変更しない",
            "場合には，行間を変更する",
        ),
        (
            "4.2.3",
            0,
            "set touching the outside of the hanmen or column area",
            "set inside the column",
        ),
        (
            "4.2.3",
            1,
            "版面の外側に接して配置する",
            "版面の内側に配置する",
        ),
        (
            "4.2.3",
            0,
            "and the target word are aligned",
            "and the target word remain centered",
        ),
        ("4.2.3", 1, "先頭を行頭にそろえる", "先頭を行末にそろえる"),
        (
            "4.2.3",
            0,
            "are aligned at the top of the line",
            "are centered on the target word",
        ),
        (
            "4.2.3",
            1,
            "該当項目の最下端とをそろえる",
            "該当項目の最上端とをそろえる",
        ),
        (
            "2.6.3",
            0,
            "Pages on which running heads may be hidden",
            "Pages on which running heads must be shown",
        ),
        (
            "2.6.3",
            1,
            "柱を表示しなくてもよいページ",
            "柱を必ず表示するページ",
        ),
        (
            "2.6.3",
            0,
            "move the page numbers to the center of the margin at the foot of the page",
            "move the page numbers to the top of the page",
        ),
        (
            "2.6.3",
            1,
            "ノンブルを地の中央に移動して表示する方法",
            "ノンブルを天の中央に移動して表示する方法",
        ),
        (
            "2.6.3",
            0,
            "a table is positioned adjacent to the page number",
            "a table is positioned away from the page number",
        ),
        (
            "2.6.3",
            1,
            "ノンブルの配置領域が，図版などと重なったページ",
            "ノンブルの配置領域が，図版などと離れたページ",
        ),
        (
            "4.1.11",
            0,
            "main text lines are turned back before the heading block",
            "main text lines continue behind the heading block",
        ),
        (
            "4.1.11",
            0,
            "the last column has less lines",
            "the first column has less lines",
        ),
        (
            "4.1.11",
            0,
            "Spanning block headings are not set at the bottom of columns",
            "Spanning block headings end at the bottom of columns",
        ),
        (
            "4.1.11",
            0,
            "Full spanning block headings are moved to the top of the next page",
            "Full spanning block headings are kept at the column foot",
        ),
        ("4.1.11", 1, "その前で折り返すようにする", "次の段まで進む"),
        (
            "4.1.11",
            1,
            "最も後ろになる段を空ける",
            "最も前になる段を空ける",
        ),
        (
            "4.1.11",
            1,
            "段の末尾に配置してはならない",
            "段の末尾にも配置できる",
        ),
        (
            "4.1.11",
            1,
            "開始する段を1段下にする",
            "開始する段を1段上にする",
        ),
        (
            "4.1.11",
            0,
            "the heading is set from the previous column",
            "the heading is set from the last column",
        ),
        (
            "4.1.11",
            0,
            "appears before the block direction center",
            "appears beyond the block direction center",
        ),
        (
            "4.1.11",
            0,
            "If the heading block appears after the block direction center",
            "If the heading block appears before the central line",
        ),
        (
            "4.1.11",
            0,
            "the heading block is set from previous columns",
            "the heading block exceeds the grid",
        ),
        (
            "4.1.11",
            1,
            "先頭の段を開始する段とする",
            "末尾の段を開始する段とする",
        ),
        ("4.1.11", 1, "例えば1/2未満の位置", "例えば1/2以下の位置"),
        ("4.1.11", 1, "すぐ上の段とする", "すぐ下の段とする"),
        (
            "4.1.11",
            1,
            "版面の領域をはみ出した場合は，上の段にする",
            "版面の領域をはみ出した場合は，下の段にする",
        ),
        (
            "4.1.10",
            0,
            "only two lines of kihon-hanmen are left for the heading",
            "three lines remain",
        ),
        (
            "4.1.10",
            1,
            "2行分の領域で配置する方法もある",
            "1行で配置する",
        ),
        (
            "4.1.10",
            0,
            "up to six characters should be one line",
            "up to seven characters should be one line",
        ),
        (
            "4.1.10",
            0,
            "up to twenty characters should be two lines",
            "up to twenty-one characters should be two lines",
        ),
        ("4.1.10", 1, "21字以上は3行", "22字以上は3行"),
        ("4.1.10", 1, "6字までは1行", "7字までは1行"),
        (
            "4.1.10",
            0,
            "a fourth of an em of the heading character size",
            "a third of an em",
        ),
        (
            "4.1.10",
            0,
            "a half em of the base character size",
            "one quarter of an em",
        ),
        (
            "4.1.10",
            1,
            "基本版面の文字サイズの整数倍とする",
            "整数倍でなくてよい",
        ),
        (
            "4.1.10",
            1,
            "全角以上，2倍未満とする",
            "全角以上，3倍未満とする",
        ),
        (
            "4.1.10",
            0,
            "in the center of a two line space",
            "at the top of one line",
        ),
        ("4.1.10", 1, "3行取りの中央に配置し", "2行取りの上に配置し"),
        (
            "4.1.10",
            0,
            "One cut-in heading is not set across two pages or two columns.",
            "A heading may cross pages.",
        ),
        (
            "4.1.10",
            1,
            "2つの段にまたがって配置してはならない",
            "2つの段にまたがって配置してよい",
        ),
        (
            "4.1.9",
            0,
            "is usually one em spacing of the base character size",
            "is usually half an em",
        ),
        (
            "4.1.9",
            0,
            "may be set at the last line of the page",
            "never fits at the last line",
        ),
        (
            "4.1.9",
            1,
            "基本版面の文字サイズの全角アキとする",
            "基本版面の文字サイズの半角アキとする",
        ),
        (
            "4.1.9",
            1,
            "ページ末及び段組において段末に配置してよい",
            "段末には配置できない",
        ),
        (
            "2.6.3",
            0,
            "it is more common to set running heads and page numbers horizontally",
            "it is more common to set running heads and page numbers vertically",
        ),
        (
            "2.6.3",
            1,
            "縦組の書籍における柱・ノンブルの組方向は，横組とする場合が多い",
            "縦組の書籍における柱・ノンブルの組方向は，縦組とする場合が多い",
        ),
        (
            "2.6.3",
            0,
            "Place running heads on both even pages and odd pages",
            "Place running heads on even pages",
        ),
        (
            "2.6.3",
            1,
            "柱を偶数ページ及び奇数ページの両方に配置する方式",
            "柱を偶数ページに配置する方式",
        ),
        (
            "2.6.3",
            0,
            "Place running heads only on odd pages",
            "Place running heads only on even pages",
        ),
        (
            "2.6.3",
            1,
            "柱を奇数ページのみに配置する方式",
            "柱を偶数ページのみに配置する方式",
        ),
        (
            "2.6.3",
            0,
            "Pages on which running heads should be hidden",
            "Pages on which running heads should be printed",
        ),
        (
            "2.6.3",
            1,
            "ノンブルを表示しないページ",
            "ノンブルを表示するページ",
        ),
        (
            "2.6.3",
            0,
            "page numbers continue throughout the whole book",
            "page numbers skip blank leaves",
        ),
        (
            "2.6.3",
            1,
            "1冊の本を通して数字を連続させる方法",
            "1冊の本の中で数字を繰り返す方法",
        ),
        (
            "2.6.1",
            0,
            "double or one and a half times",
            "one and a quarter times",
        ),
        (
            "2.6.1",
            1,
            "文字サイズの2倍アキ又は1.5倍アキ",
            "文字サイズの3倍アキ",
        ),
        (
            "2.6.1",
            0,
            "page number should be set on the left side",
            "page number should be set on the right side",
        ),
        (
            "2.6.1",
            1,
            "右ページではノンブルを右側に",
            "右ページではノンブルを左側に",
        ),
        (
            "2.6.1",
            0,
            "same as that of the line gap",
            "half of the line gap",
        ),
        (
            "2.6.1",
            1,
            "基本版面の行間とする",
            "基本版面の文字サイズとする",
        ),
        (
            "2.6.1",
            0,
            "approximately four kihon-hanmen characters",
            "approximately five kihon-hanmen characters",
        ),
        (
            "2.6.1",
            1,
            "地から基本版面の文字サイズで5倍くらい",
            "地から基本版面の文字サイズで4倍くらい",
        ),
        (
            "2.6.1",
            0,
            "9 points above the kihon-hanmen",
            "8 points above the kihon-hanmen",
        ),
        (
            "2.6.1",
            1,
            "基本版面との上下方向の空き量は9ポイント",
            "基本版面との上下方向の空き量は8ポイント",
        ),
        (
            "2.6.1",
            0,
            "one em space as established",
            "two em space as established",
        ),
        (
            "2.6.1",
            1,
            "基本版面の文字サイズの全角アキとする",
            "基本版面の文字サイズの二分アキとする",
        ),
        (
            "2.6.1",
            0,
            "take more vertical space",
            "take less vertical space",
        ),
        (
            "2.6.1",
            1,
            "文字サイズよりやや大きくする",
            "文字サイズよりやや小さくする",
        ),
        (
            "2.6.1",
            0,
            "one full-width space to left of the right edge",
            "one full-width space to right of the right edge",
        ),
        (
            "2.6.1",
            1,
            "全角アキだけ左に寄せた位置",
            "全角アキだけ右に寄せた位置",
        ),
        (
            "4.5.2",
            0,
            "line gap specified for the paragraphs",
            "arbitrary spacing",
        ),
        (
            "4.5.2",
            1,
            "段落で指定されている行間を確保",
            "図版の幅を確保",
        ),
        (
            "4.5.1",
            0,
            "When setting lines in pages or columns",
            "When measuring decorations",
        ),
        (
            "4.5.1",
            1,
            "各ページや段に行を配置していく場合",
            "図表の場合",
        ),
        (
            "3.9.2",
            0,
            "implementation-defined how to handle characters that are not explicitly mentioned",
            "specified how to handle characters that are not explicitly mentioned",
        ),
        (
            "3.9.2",
            1,
            "それぞれの文字クラスに追加するか否かは，処理系定義とする",
            "それぞれの文字クラスに追加しない",
        ),
        (
            "4.3.3",
            0,
            "If base text is placed around illustrations",
            "If captions are omitted",
        ),
        (
            "4.3.3",
            1,
            "図版を配置した周囲に本文のテキストを配置する場合",
            "図版の説明文がない場合",
        ),
        (
            "4.3.2",
            0,
            "are as close as possible to each other",
            "may be separated",
        ),
        (
            "4.3.2",
            1,
            "同一ページのできるだけ近い位置が望ましい",
            "別のページでもよい",
        ),
        (
            "4.3.3",
            0,
            "an integral multiple of the character size in use",
            "any multiple of the character size in use",
        ),
        (
            "4.3.3",
            1,
            "使用する文字サイズの整数倍",
            "使用する文字サイズの半分",
        ),
        (
            "4.3.3",
            0,
            "1/4 of the line length",
            "1/3 of the line length",
        ),
        ("4.3.3", 1, "行長の1/4", "行長の1/3"),
        (
            "4.3.3",
            0,
            "less than 9 characters",
            "less than 8 characters",
        ),
        ("4.3.3", 1, "9字以下", "8字以下"),
        (
            "4.4.6",
            0,
            "if the following page is odd",
            "if the following page is even",
        ),
        (
            "4.4.6",
            1,
            "次のページが奇数ページの場合は",
            "次のページが偶数ページの場合は",
        ),
        (
            "4.4.6",
            0,
            "Between header column and the first column of the content",
            "Between any rows",
        ),
        (
            "4.4.6",
            1,
            "複数行となったキャプションの行間",
            "複数行となったデータの行間",
        ),
        (
            "4.4.6",
            0,
            "the top KEISEN of the divided position shall be invisible",
            "the top KEISEN of the divided position shall be visible",
        ),
        (
            "4.4.6",
            1,
            "両方を可視とする方法もある",
            "両方を可視とする方法はない",
        ),
        (
            "4.3.5",
            0,
            "the relation between a and b is a ≧ 2b",
            "the relation between a and b is a > 2b",
        ),
        (
            "4.3.5",
            1,
            "aとbとの関係がa ≧ 2bの場合",
            "aとbとの関係がa > 2bの場合",
        ),
        (
            "4.3.5",
            0,
            "including the line with the anchor",
            "excluding the line with the anchor",
        ),
        (
            "4.3.5",
            1,
            "リンクの指定がある行を含め図版の領域と重なる行は次のページに移動する",
            "リンクの指定がある行を除き図版の領域と重なる行は次のページに移動する",
        ),
        (
            "4.3.5",
            0,
            "the free area is filled with main text taken from the following page",
            "the free area remains empty",
        ),
        (
            "4.3.5",
            0,
            "these proportions can be modified",
            "these proportions are fixed",
        ),
        ("4.3.5", 1, "この比率は変更できる", "この比率は変更できない"),
        (
            "4.2.5",
            0,
            "the overflowed part of the footnotes is inserted before the footnotes",
            "the overflowed part of the footnotes is inserted after the footnotes",
        ),
        (
            "4.2.5",
            1,
            "そのページ又は段に入る脚注の前に挿入する",
            "そのページ又は段に入る脚注の後に挿入する",
        ),
        (
            "4.2.5",
            0,
            "a half em of a footnote character size",
            "a full em of a footnote character size",
        ),
        (
            "4.2.5",
            1,
            "脚注の文字サイズの二分くらい",
            "脚注の文字サイズの全角くらい",
        ),
        (
            "4.2.5",
            0,
            "The bottom line of footnotes is aligned to the edge",
            "The bottom line of footnotes is aligned to the middle",
        ),
        (
            "4.2.5",
            0,
            "the insertion of left side spacing",
            "the insertion of right side spacing",
        ),
        (
            "4.2.5",
            1,
            "行長との差は，左端にとり",
            "行長との差は，右端にとり",
        ),
        (
            "4.2.5",
            0,
            "306 point = 7 point × 43 characters + 5 point",
            "306 point = 7 point × 43 characters + 6 point",
        ),
        (
            "4.2.5",
            1,
            "315ポイント＝7ポイント×45字",
            "315ポイント＝7ポイント×44字",
        ),
        (
            "4.1.5",
            0,
            "the last pages are treated as the same",
            "the last pages are excluded",
        ),
        (
            "4.1.5",
            1,
            "改段の場合，その指定直前",
            "縦組の場合，その指定直前",
        ),
        (
            "4.1.5",
            0,
            "There is no need to align line numbers",
            "Always align line numbers",
        ),
        (
            "4.1.5",
            0,
            "the last column may have a smaller number of lines",
            "the first column may have a smaller number of lines",
        ),
        (
            "4.1.5",
            1,
            "最も右にくる段末を空ける",
            "最も左にくる段末を空ける",
        ),
        (
            "4.1.4",
            0,
            "Always begin with odd pages",
            "May begin with odd pages",
        ),
        (
            "4.1.4",
            1,
            "必ず奇数ページから開始する",
            "必ず偶数ページから開始する",
        ),
        (
            "4.1.4",
            0,
            "Always begin with new pages",
            "Never begin with new pages",
        ),
        (
            "4.1.4",
            0,
            "Always begin with even pages",
            "Never begin with even pages",
        ),
        ("4.1.4", 1, "新しい段から開始する", "新しい段から開始しない"),
        ("4.1.4", 1, "前の文章に続ける", "前の文章に続けない"),
        (
            "4.1.6",
            0,
            "(line gap) * (line number − 1)",
            "(line gap) * (line number)",
        ),
        (
            "4.1.6",
            1,
            "複数行の領域の中央に配置する",
            "複数行の領域の上に配置する",
        ),
        (
            "4.1.7",
            0,
            "the heading block is set at the bottom of the page.",
            "the heading block is set at the top of the next page.",
        ),
        (
            "4.1.7",
            1,
            "縦組の偶数ページの場合は，ページ末に見出しを配置する",
            "縦組の奇数ページの場合は，ページ末に見出しを配置する",
        ),
        (
            "4.1.7",
            1,
            "ただし，奇数ページと同様に，次ページに配置する方法もある",
            "ただし，次ページに配置してはならない",
        ),
        (
            "2.6.2",
            0,
            "the left-hand page is always an odd page",
            "the left-hand page is always an even page",
        ),
        (
            "2.6.2",
            1,
            "左ページは偶数ページ，右ページは奇数ページ",
            "左ページは奇数ページ，右ページは偶数ページ",
        ),
        (
            "2.3.2",
            0,
            "lines are arranged from right to left.",
            "lines are arranged from left to right.",
        ),
        (
            "2.3.2",
            1,
            "段は上から下に，ページは",
            "段は下から上に，ページは",
        ),
        (
            "2.3.2",
            0,
            "Columns are arranged from left to right.",
            "Columns are arranged from top to bottom.",
        ),
        (
            "2.3.2",
            1,
            "行は上から下に配置する．",
            "行は下から上に配置する．",
        ),
        (
            "3.6.3",
            0,
            "from the tab position of the next line",
            "from the tab position of the current line",
        ),
        (
            "3.6.3",
            1,
            "次行の先頭のタブ位置から順番に対応",
            "次行の末尾のタブ位置から順番に対応",
        ),
        (
            "3.6.3",
            0,
            "no tab position corresponding to the target string",
            "one tab position corresponding to the target string",
        ),
        (
            "3.6.3",
            1,
            "対応するタブ位置がない場合",
            "対応するタブ位置がある場合",
        ),
        (
            "3.6.3",
            0,
            "after the end of the preceding string",
            "at the end of the preceding string",
        ),
        (
            "3.6.3",
            1,
            "末尾以降にある最初のタブ位置",
            "末尾以降にある最後のタブ位置",
        ),
        (
            "3.6.3",
            0,
            "in the second tab position",
            "in the first tab position",
        ),
        (
            "3.6.3",
            1,
            "順番に対応させて配置する",
            "逆順に対応させて配置する",
        ),
        (
            "3.2.5",
            0,
            "first set from left to right using solid setting",
            "first set from right to left using solid setting",
        ),
        (
            "3.2.5",
            0,
            "using solid setting, then align the whole string",
            "using spaced setting, then align each character",
        ),
        (
            "3.2.5",
            0,
            "to the center of the vertical line",
            "to the start of the vertical line",
        ),
        (
            "3.2.5",
            1,
            "横方向（左から右方向）にベタ組で配置",
            "横方向（右から左方向）にベタ組で配置",
        ),
        (
            "3.2.5",
            1,
            "その文字列全体を行の中央に配置する",
            "各文字を行の右端に配置する",
        ),
        (
            "3.2.6",
            0,
            "members of the Western characters (cl-27) class",
            "members of the grouped numerals (cl-24) class",
        ),
        (
            "3.2.6",
            0,
            "members of the grouped numerals (cl-24) class",
            "members of the Western characters (cl-27) class",
        ),
        (
            "3.2.6",
            1,
            "欧文用文字（cl-27）として扱う",
            "連数字中の文字（cl-24）として扱う",
        ),
        (
            "3.2.6",
            1,
            "連数字中の文字（cl-24）として扱う",
            "欧文用文字（cl-27）として扱う",
        ),
        (
            "3.2.4",
            0,
            "ideographic characters (cl-19) class",
            "grouped numerals (cl-24) class",
        ),
        (
            "3.2.4",
            1,
            "漢字等（cl-19）として扱う",
            "連数字中の文字（cl-24）として扱う",
        ),
        (
            "3.1.10",
            0,
            "there will be no line break between them",
            "there may be a line break between them",
        ),
        (
            "3.1.10",
            0,
            "Between prefixed abbreviations (cl-12)",
            "Between postfixed abbreviations (cl-13)",
        ),
        (
            "3.1.10",
            0,
            "and the following arabic or ideographic numeral",
            "and the preceding arabic or ideographic numeral",
        ),
        (
            "3.1.10",
            1,
            "前置省略記号（cl-12）",
            "後置省略記号（cl-13）",
        ),
        (
            "3.1.10",
            1,
            "後ろにくるアラビア数字・漢数字との間",
            "前にくるアラビア数字との間",
        ),
        (
            "3.1.10",
            0,
            "Line breaks are not allowed before the reference mark",
            "Line breaks are allowed before the reference mark",
        ),
        (
            "3.1.10",
            0,
            "or between letters of the reference mark itself",
            "except between letters of the reference mark itself",
        ),
        (
            "3.1.10",
            1,
            "この合印の前及び合印の文字列の字間",
            "合印の文字列の字間",
        ),
        (
            "3.1.10",
            1,
            "その字間で2行に分割しない（分割禁止）",
            "その字間で2行に分割できる（分割可）",
        ),
        (
            "3.4.2",
            0,
            "When the inline cutting note can be set in one kihon-hanmen line",
            "When the inline cutting note spans two kihon-hanmen lines",
        ),
        (
            "3.4.2",
            1,
            "本文の1行の中に割注がすべて配置できる場合は",
            "本文の2行に割注が分かれる場合は",
        ),
        (
            "3.4.2",
            0,
            "should be broken at a position where line breaking is permitted",
            "should be broken at a position where line breaking is forbidden",
        ),
        ("3.4.2", 1, "2行に分割可能な箇所で", "任意の箇所で"),
        (
            "3.4.2",
            0,
            "the same line breaking rules are used as for basic text",
            "different line breaking rules are used from basic text",
        ),
        (
            "3.4.2",
            1,
            "分割するルール（分割可能箇所）も本文と同じである",
            "分割するルール（分割可能箇所）は本文と異なる",
        ),
        (
            "3.4.2",
            0,
            "the two resulting lines are as close as possible to the same length",
            "the two resulting lines differ in length",
        ),
        (
            "3.4.2",
            1,
            "割注全体の文字列の半分に最も近い位置で分割する",
            "割注全体の文字列の半分から最も遠い位置で分割する",
        ),
        (
            "3.4.2",
            0,
            "The length of the second line should not be longer than the length of the first line",
            "The length of the second line should be longer than the length of the first line",
        ),
        (
            "3.4.2",
            1,
            "割注の2行目の行長を1行目の行長より長くしない",
            "割注の2行目の行長を1行目の行長より長くする",
        ),
        ("3.1.7", 0_usize, "cl-29", "cl-20"),
        ("3.1.8", 1, "cl-28", "cl-12"),
        (
            "C.2#1",
            0,
            "ideographic character (cl-19)",
            "ideographic character (cl-09)",
        ),
        ("C.2#2", 1, "片仮名（cl-16）", "平仮名（cl-15）"),
        (
            "C.2#3",
            1,
            "小書きの平仮名は平仮名",
            "小書きの平仮名は片仮名",
        ),
        ("C.3", 0, "no alternate rule", "an alternate rule"),
        ("C.3", 0, "cl-08", "cl-27"),
        ("C.3", 1, "同一の種類の分離禁止文字", "同一の種類の文字"),
        ("C.3", 0, "at all levels", "at two levels"),
        (
            "C.2#12",
            0,
            "no line break opportunity",
            "a line break opportunity",
        ),
        ("C.2#12", 1, "分割不可", "分割可能"),
        (
            "3.1.6",
            0,
            "at the end of a sentence and add one em",
            "at the end of a sentence and add a half em",
        ),
        (
            "3.1.6",
            1,
            "がくる場合は，この字間はベタ組",
            "がくる場合は，全角アキ",
        ),
        (
            "3.1.6",
            0,
            "full-width ideographic space (cl-14)",
            "Western word space (cl-26)",
        ),
        ("3.1.6", 1, "12倍の位置", "13倍の位置"),
        (
            "3.1.6",
            0,
            "12th character position",
            "13th character position",
        ),
        ("3.3.5", 0, "should not be adopted", "should be adopted"),
        (
            "3.3.5",
            0,
            "vertical center matches",
            "vertical top matches",
        ),
        ("3.1.9", 1, "一緒にベタ組", "個別にベタ組"),
        (
            "3.1.9",
            0,
            "only half em spacing or solid",
            "only quarter em spacing or solid",
        ),
        ("D.2#5", 1, "第3段階", "第4段階"),
        ("D.2#4", 0, "no opportunity", "an opportunity"),
        ("B.2#13", 1, "割注行末", "割注行中"),
        ("D.1", 0, "Table 4 prohibits", "Table 4 permits"),
        ("D.1", 1, "行末については，表4", "行末については，表5"),
        ("D.1", 1, "表3及び表5では，行末", "表3及び表4では，行末"),
        (
            "D.1",
            0,
            "all prohibit spacing reduction",
            "all permit spacing reduction",
        ),
        (
            "D.1",
            1,
            "前に配置する文字クラス",
            "後ろに配置する文字クラス",
        ),
        (
            "E.1",
            0,
            "spacing expansion is not allowed",
            "spacing expansion is allowed",
        ),
        ("C.2#10", 1, "分割可とする方法と，分割不可", "分割不可"),
        ("C.2#10", 0, "trailing Western", "preceding Western"),
        ("C.2#10", 1, "前に配置する連数字", "後ろに配置する連数字"),
        ("E.2#9", 0, "alternative way", "requirement"),
        ("E.2#9", 1, "第3段階", "第2段階"),
        ("E.2#9", 0, "a quarter em", "a half em"),
        ("E.2#9", 1, "（cl-27）", "（cl-25）"),
        ("D.2#1", 0, "two instances", "one instance"),
        (
            "D.2#2",
            1,
            "表4の優先順位は第2段階",
            "表4の優先順位は第3段階",
        ),
        ("D.2#3", 1, "二分アキを四分アキまで", "二分アキをベタ組まで"),
        ("D.2#3", 0, "fifth in Table 3", "fourth in Table 3"),
        ("D.2#3", 1, "（表4では後ろ", "（表5では後ろ"),
        ("B.2#3", 0, "of the preceding", "of the trailing"),
        ("B.2#4", 0, "quarter em", "half em"),
        ("B.2#5", 1, "二分アキ＋", "四分アキ＋"),
        ("B.2#5", 0, "just the quarter em", "also a quarter em"),
        ("B.2#6", 0, "is solid", "is a half em"),
        ("B.2#14", 1, "元の漢字に変更", "元の漢字を維持"),
        ("D.1", 0, "supposed to have no spacing", "spaced"),
        (
            "2.4.2",
            0,
            "320 point = 8 point × 19 characters",
            "319 point = 8 point × 19 characters",
        ),
        ("2.4.2", 1, "4ポイント×（40行－1）", "4ポイント×40行"),
        (
            "2.4.2",
            0,
            "line gap × (number of lines per page − 1)",
            "line gap × number of lines per page",
        ),
        ("2.4.2", 1, "行間×（1段の行数－1）", "行間×1段の行数"),
        ("2.4.2", 1, "縦組の多段の場合", "横組の多段の場合"),
        (
            "2.4.2",
            0,
            "column gap × (number of columns − 1)",
            "column gap × number of columns",
        ),
    ];

    fn published() -> (super::Prose, Vec<super::Entry>) {
        let html = include_str!("../../../spec/snapshot/index.html");
        let original = crate::inventory::prose(html).expect("bilingual sections");
        let mut errors = Vec::new();
        let root = crate::shared::workspace_root().expect("workspace");
        let text = std::fs::read_to_string(root.join(CATALOGUE)).expect("theorem catalogue");
        let entries = catalogue::entries(&text, &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
        let published = compare(&original, &entries);
        assert!(published.is_empty(), "{published:?}");
        (original, entries)
    }

    #[test]
    fn all_page_subsections_have_bilingual_premises() {
        let (prose, _) = published();
        for (chapter, counts) in [(2, &[3, 5, 2, 2, 3, 3][..]), (4, &[11, 7, 5, 6, 3][..])] {
            for (index, count) in counts.iter().enumerate() {
                let section = index.checked_add(1).expect("section");
                for number in 1..=*count {
                    let address = format!("{chapter}.{section}.{number}");
                    assert!(
                        prose
                            .get(&address)
                            .is_some_and(|pair| pair.iter().all(|s| !s.is_empty())),
                        "{address}"
                    );
                }
            }
        }
    }

    #[test]
    fn tab_counts_require_the_bilingual_rule_and_the_project_decision() {
        let (original, entries) = published();
        for (name, field) in [
            ("Jlreq.Wire.interval_counts", "spec"),
            ("Jlreq.Wire.interval_counts", "module"),
            ("Jlreq.Wire.interval_counts", "model"),
            ("Jlreq.Wire.tab_supply", "spec"),
            ("Jlreq.Wire.tab_supply", "rust"),
        ] {
            let mut changed = entries.clone();
            let rule = changed
                .iter_mut()
                .find(|entry| entry.name == name)
                .expect("tab counts");
            match field {
                "spec" => rule.spec = "3.6.2".to_owned(),
                "module" => rule.module = "Jlreq.Wire".to_owned(),
                "model" => rule.model = "Jlreq.Wire.stopsLeft".to_owned(),
                _ => rule.rust = "validate_tab_stops".to_owned(),
            }
            assert!(
                compare(&original, &changed)
                    .iter()
                    .any(|line| line.contains(name)),
                "accepted a different {field} for {name}"
            );
        }
    }

    #[test]
    fn formula_priority_requires_both_languages_and_the_actual_penalty() {
        let (original, entries) = published();
        let name = "Jlreq.Wire.display_priority";
        for field in ["spec", "module", "model", "rust"] {
            let mut changed = entries.clone();
            let rule = changed
                .iter_mut()
                .find(|entry| entry.name == name)
                .expect("formula priority");
            match field {
                "spec" => rule.spec = "3.7.2".to_owned(),
                "module" => rule.module = "Jlreq.Wire.MathTokens".to_owned(),
                "model" => rule.model = "Jlreq.Wire.mathToken".to_owned(),
                _ => rule.rust = "line_badness".to_owned(),
            }
            assert!(
                compare(&original, &changed)
                    .iter()
                    .any(|line| line.contains(name)),
                "accepted a different {field}"
            );
        }
    }

    #[test]
    fn declared_splits_require_the_furiwake_rule_and_the_break_validator() {
        let (original, entries) = published();
        let name = "Jlreq.Wire.declared_splits";
        for field in ["spec", "module", "model", "rust"] {
            let mut changed = entries.clone();
            let rule = changed
                .iter_mut()
                .find(|entry| entry.name == name)
                .expect("declared splits");
            match field {
                "spec" => rule.spec = "3.4.2".to_owned(),
                "module" => rule.module = "Jlreq.Wire".to_owned(),
                "model" => rule.model = "Jlreq.Wire.splitMatches".to_owned(),
                _ => rule.rust = "validate_breaks".to_owned(),
            }
            assert!(
                compare(&original, &changed)
                    .iter()
                    .any(|line| line.contains(name)),
                "accepted a different {field}"
            );
        }
    }

    #[test]
    fn column_runs_use_the_distance_to_the_first_later_edge() {
        let (original, mut entries) = published();
        let name = "Jlreq.PageGrid.column_run";
        let rule = entries
            .iter_mut()
            .find(|entry| entry.name == name)
            .expect("column run");
        assert_eq!(rule.rust, "edge_distance");
        rule.rust = "next_fit".to_owned();
        let findings = compare(&original, &entries);
        assert!(
            findings.iter().any(|line| line.contains(name)),
            "{findings:?}"
        );
    }

    #[test]
    fn page_grid_examples_require_their_source_and_implementation() {
        let (original, mut entries) = published();
        let name = "Jlreq.PageGrid.examples";
        let rule = entries
            .iter_mut()
            .find(|entry| entry.name == name)
            .expect("page dimensions");
        rule.rust = "grid_span".to_owned();
        let findings = compare(&original, &entries);
        assert!(
            findings.iter().any(|line| line.contains(name)),
            "{findings:?}"
        );
    }

    #[test]
    fn line_break_occurrences_must_keep_each_bilingual_note() {
        let (original, entries) = published();
        for (address, en, ja) in [
            (
                "B.2#15",
                "If it were allowed, the character shall be treated as part of the katakana (cl-16) class",
                "長音記号（cl-10）は，片仮名（cl-16）に含ませる",
            ),
            (
                "B.2#16",
                "HIRAGANA LETTER SMALL * shall be treated as part of the hiragana (cl-15) class",
                "片仮名の“小書きの仮名”は片仮名（cl-16）に含ませる",
            ),
            (
                "C.2#4",
                "full-width ideographic space (cl-14) can be used",
                "和字間隔（cl-14）を配置して処理する方法がある",
            ),
            (
                "C.2#5",
                "VERTICAL KANA REPEAT WITH VOICED SOUND MARK UPPER HALF",
                "後ろにくの字点下[〵]",
            ),
            (
                "C.2#9",
                "no line break opportunity between preceding grouped numerals (cl-24) and trailing postfixed abbreviations (cl-13)",
                "パーセント記号[％] (PERCENT SIGN)は，漢字等（cl-19）の文字クラスに含める",
            ),
            (
                "C.2#10",
                "and the other is not to",
                "分割不可とする方法とがある",
            ),
            (
                "C.2#11",
                "a symbol of a quantity or a European numeral",
                "量を示す記号（量記号）又はアラビア数字",
            ),
        ] {
            for (language, phrase) in [en, ja].into_iter().enumerate() {
                let mut changed = original.clone();
                let wording = changed
                    .get_mut(address)
                    .and_then(|pair| pair.get_mut(language))
                    .expect("published note");
                assert!(wording.contains(phrase), "{address} lacks {phrase}");
                *wording = wording.replace(phrase, "deleted");
                assert!(
                    compare(&changed, &entries)
                        .iter()
                        .any(|line| line.contains(address)),
                    "accepted {address} without {phrase}"
                );
            }
        }
    }

    #[test]
    fn grouped_signs_require_the_same_exception_in_both_languages() {
        let (original, entries) = published();
        for (address, en, ja) in [(
            "E.2#8",
            "in front of which inter-character spacing is expandable",
            "空ける調整が可能な箇所になる",
        )] {
            for (language, phrase) in [en, ja].into_iter().enumerate() {
                let mut changed = original.clone();
                let wording = changed
                    .get_mut(address)
                    .and_then(|pair| pair.get_mut(language))
                    .expect("published note");
                assert!(wording.contains(phrase), "{address} lacks {phrase}");
                *wording = wording.replace(phrase, "deleted");
                assert!(
                    compare(&changed, &entries)
                        .iter()
                        .any(|line| line.contains(address)),
                    "accepted {address} without {phrase}"
                );
            }
        }
    }

    #[test]
    fn expansion_notes_require_the_exceptions_in_both_languages() {
        let (original, entries) = published();
        for (address, en, ja) in [
            (
                "E.2#1",
                "IDEOGRAPHIC ITERATION MARK \"々\" is allowed to appear at the head of a line or that of inline cutting note",
                "行頭又は割注行頭に配置することを許容する場合",
            ),
            (
                "E.2#2",
                "prolonged sound mark (cl-10) is allowed to appear at the line head or that of inline cutting note",
                "片仮名（cl-16）の文字クラスに含める",
            ),
            (
                "E.2#3",
                "depending on the script type of the character",
                "小書きの平仮名は平仮名（cl-15）の文字クラスに含め",
            ),
            (
                "E.2#4",
                "inseparable characters (cl-08) which are of different kinds",
                "別の種類の文字の場合",
            ),
            (
                "E.2#10",
                "symbol of a quantity or a European numeral",
                "量を示す記号（量記号）又はアラビア数字の場合",
            ),
            (
                "E.2#11",
                "alternative way to give a fourth order opportunity",
                "優先順位が第4段階の文字サイズ比で均等に空ける処理は可とする方法もある",
            ),
        ] {
            for (language, phrase) in [en, ja].into_iter().enumerate() {
                let mut changed = original.clone();
                let wording = changed
                    .get_mut(address)
                    .and_then(|pair| pair.get_mut(language))
                    .expect("published note");
                assert!(wording.contains(phrase), "{address} lacks {phrase}");
                *wording = wording.replace(phrase, "deleted");
                assert!(
                    compare(&changed, &entries)
                        .iter()
                        .any(|line| line.contains(address)),
                    "accepted {address} without {phrase}"
                );
            }
        }
    }

    #[test]
    fn changing_the_premises_invalidates_the_corresponding_rule() {
        let (original, entries) = published();
        for &(section, locale, from, to) in REWRITES {
            let mut altered = original.clone();
            let passage = altered
                .get_mut(section)
                .and_then(|pair| pair.get_mut(locale))
                .expect("passage");
            assert!(passage.contains(from), "{section}: {from}");
            *passage = passage.replace(from, to);
            let findings = compare(&altered, &entries);
            assert!(
                findings.iter().any(|line| line.contains(section)),
                "accepted {section}: {to}"
            );
        }
    }

    #[test]
    fn warichu_prohibitions_require_the_class_pairs_at_each_division() {
        let (original, mut entries) = published();
        let name = "Jlreq.LineComposition.warichu_prohibitions";
        let rule = entries
            .iter_mut()
            .find(|entry| entry.name == name)
            .expect("warichu prohibitions");
        rule.vectors = "warichu_split.tsv".to_owned();
        assert!(
            compare(&original, &entries)
                .iter()
                .any(|line| line.contains(name)),
            "accepted kana widths without the protected class pairs"
        );
    }

    #[test]
    fn each_rule_requires_its_own_theorem_model_and_implementation() {
        let (original, entries) = published();
        for entry in entries.iter().filter(|entry| {
            matches!(
                entry.module.as_str(),
                "Jlreq.LineComposition" | "Jlreq.Appendix" | "Jlreq.Occurrence"
            )
        }) {
            let mut incomplete = entries.clone();
            incomplete.retain(|other| other.name != entry.name);
            assert!(
                compare(&original, &incomplete)
                    .iter()
                    .any(|line| line.contains(&entry.name)),
                "lost the source link for {}",
                entry.name
            );
        }
        let mut redirected = entries.clone();
        let comma = redirected
            .iter_mut()
            .find(|entry| entry.name == "Jlreq.Appendix.comma_dot_steps")
            .expect("paired reduction");
        comma.vectors = "line_end.tsv".to_owned();
        comma.rust = "line_end_space_after".to_owned();
        assert!(
            compare(&original, &redirected)
                .iter()
                .any(|line| line.contains("comma_dot_steps"))
        );
        let mut moved = entries.clone();
        let final_dot = moved
            .iter_mut()
            .find(|entry| entry.name == "Jlreq.LineComposition.final_dot_pairs")
            .expect("final dot");
        final_dot.module = "Jlreq.Appendix".to_owned();
        final_dot.model = "Jlreq.Appendix.finalDot".to_owned();
        assert!(
            compare(&original, &moved)
                .iter()
                .any(|line| line.contains("final_dot_pairs")),
            "accepted a model in a different module"
        );
        let mut wrong = entries;
        let name = "Jlreq.LineComposition.final_dot_priority";
        let priority = wrong
            .iter_mut()
            .find(|entry| entry.name == name)
            .expect("priority");
        priority.spec = "D.2#4".to_owned();
        assert!(
            compare(&original, &wrong)
                .iter()
                .any(|line| line.contains(name))
        );
    }
}
