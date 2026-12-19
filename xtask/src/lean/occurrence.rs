// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the production branches for individual characters and the tables they consult.

use super::Tree;
use super::center::{Error, definitions, required};
use crate::syntax;

const PLACEMENT: &str = "crates/jlreq-core/src/pipeline/placement.rs";
const RUBY: &str = "crates/jlreq-core/src/pipeline/ruby.rs";
const MODEL: &str = "proofs/lean/Jlreq/LineComposition.lean";
const ADJUSTMENT: &str = "crates/jlreq-core/src/pipeline/adjustment.rs";
const OCCURRENCE: &str = "proofs/lean/Jlreq/Occurrence.lean";
const APPENDIX: &str = "proofs/lean/Jlreq/Appendix.lean";

pub(super) fn check(tree: &Tree) -> Result<(), Error> {
    if [PLACEMENT, MODEL, OCCURRENCE, ADJUSTMENT]
        .iter()
        .all(|path| !tree.paths.contains(*path))
    {
        return Ok(());
    }
    functions(required(tree, PLACEMENT)?, BREAKS)?;
    functions(required(tree, RUBY)?, SENTENCE)?;
    functions(required(tree, RUBY)?, RUBY_SLOTS)?;
    definitions(tree, APPENDIX, "Appendix", TABLE)?;
    definitions(tree, MODEL, "LineComposition", OCCURRENCES)?;
    functions(required(tree, ADJUSTMENT)?, EXPANSION)?;
    definitions(tree, OCCURRENCE, "Occurrence", EXPANSION_MODEL)
}

/// Match each complete function by name and syntax, including the order of its guards.
fn functions(source: &str, expected: &str) -> Result<(), Error> {
    let parse =
        |input: &str| syntax::parse_file(input).map_err(|error| Error::Syntax(error.to_string()));
    let mut actual = parse(source)?;
    if actual.attrs.iter().any(|attr| !attr.path().is_ident("doc")) {
        return Err(Error::Unsupported("line module attributes"));
    }
    for item in parse(expected)?.items {
        let syn::Item::Fn(reference) = item else {
            return Err(Error::Unsupported("line function"));
        };
        let mut matching = actual.items.iter_mut().filter_map(|candidate| {
            let syn::Item::Fn(function) = candidate else {
                return None;
            };
            (function.sig.ident == reference.sig.ident).then_some(function)
        });
        let (Some(function), None) = (matching.next(), matching.next()) else {
            return Err(Error::Missing(reference.sig.ident.to_string()));
        };
        function.attrs.retain(|attr| !attr.path().is_ident("doc"));
        if *function != reference {
            return Err(Error::Mismatch(reference.sig.ident.to_string()));
        }
    }
    Ok(())
}

const BREAKS: &str = r"pub(super) fn break_is_legal(paragraph: &Paragraph, style: &Style, offset: usize) -> bool {
    if offset == paragraph.text.source().len() {
        return true;
    }
    let after_ordinal = cluster_index_at_or_after(paragraph, offset);
    let Some(before_ordinal) = after_ordinal.checked_sub(1) else {
        return true;
    };
    let Some([before_cluster, after_cluster, ..]) = paragraph.text.clusters().get(before_ordinal..)
    else {
        return true;
    };

    if is_line_tab_sign(paragraph, after_ordinal) {
        return true;
    }

    let raw_before = class_of_cluster_with_style(paragraph, style, before_ordinal);
    let raw_after = class_of_cluster_with_style(paragraph, style, after_ordinal);
    let before_character = single_cluster_character(paragraph, before_cluster);
    let after_character = single_cluster_character(paragraph, after_cluster);

    class_pair_allows_break(
        style,
        crate::spec::ClassPair::new(raw_before, raw_after),
        (before_character, after_character),
        before_cluster.role(),
    )
}

fn class_pair_allows_break(
    style: &Style,
    pair: crate::spec::ClassPair,
    characters: (Option<char>, Option<char>),
    before_role: Option<ClusterRole>,
) -> bool {
    let crate::spec::ClassPair {
        before: raw_before,
        after: raw_after,
    } = pair;
    let (before_character, after_character) = characters;
    if common_prohibition(raw_before, raw_after) {
        return false;
    }

    if c_3_relaxes_boundary(style, pair, characters) {
        return true;
    }

    let before = reclassified_break_class(style, raw_before, before_character);
    let after = reclassified_break_class(style, raw_after, after_character);
    let Some(cell) = crate::spec::table_two_cell(before, after) else {
        return true;
    };
    if cell.prohibited {
        return false;
    }

    match (before, after) {
        (8, 8) => !inseparable_member_pair(before_character, after_character),
        (24, 27) => {
            style.grouped_numeral_before_western() == GroupedNumeralBeforeWestern::Breakable
        },
        (27, 13) => {
            before_role != Some(ClusterRole::QuantitySymbol)
                && !before_character.is_some_and(|character| character.is_ascii_digit())
        },
        _ => cell.levels & kinsoku_level_bit(style.kinsoku_level()) == 0,
    }
}

pub(super) const fn common_prohibition(before: u8, after: u8) -> bool {
    matches!(
        before,
        crate::spec::OPENING_BRACKET | crate::spec::WARICHU_OPENING_BRACKET
    ) || matches!(
        after,
        crate::spec::CLOSING_BRACKET
            | crate::spec::FULL_STOP
            | crate::spec::COMMA
            | crate::spec::WARICHU_CLOSING_BRACKET
    )
}

pub(super) const fn kinsoku_level_bit(level: KinsokuLevel) -> u8 {
    match level {
        KinsokuLevel::VeryLoose => 0b0001,
        KinsokuLevel::Loose => 0b0010,
        KinsokuLevel::Strict => 0b0100,
        KinsokuLevel::VeryStrict => 0b1000,
    }
}

pub(super) fn reclassified_break_class(style: &Style, class: u8, character: Option<char>) -> u8 {
    if class == 9
        && character == Some('々')
        && style.iteration_mark_at_line_head() != IterationMarkAtLineHead::Prohibited
        && style.kinsoku_level() != KinsokuLevel::VeryStrict
    {
        return 19;
    }
    if style.relaxation_mechanism() == RelaxationMechanism::Reclassify
        && style.kinsoku_level() != KinsokuLevel::VeryStrict
    {
        if class == 10 {
            return 16;
        }
        if class == 11 {
            return if character.is_some_and(crate::spec::is_hiragana) {
                15
            } else {
                16
            };
        }
    }
    class
}

pub(super) fn c_3_relaxes_boundary(
    style: &Style,
    pair: crate::spec::ClassPair,
    characters: (Option<char>, Option<char>),
) -> bool {
    let crate::spec::ClassPair { before, after } = pair;

    let (before_character, after_character) = characters;
    let either_class = |classes: &[u8]| classes.contains(&before) || classes.contains(&after);
    let named = |own: u8, character: Option<char>, class: u8, members: &[char]| {
        own == class && character.is_some_and(|character| members.contains(&character))
    };
    let either_member = |class: u8, members: &[char]| {
        named(before, before_character, class, members)
            || named(after, after_character, class, members)
    };
    let both_members = |class: u8, member: char| {
        named(before, before_character, class, &[member])
            && named(after, after_character, class, &[member])
    };
    let matrix = style.relaxation_mechanism() == RelaxationMechanism::Matrix;
    let iteration_relaxed = matrix
        && style.iteration_mark_at_line_head() != IterationMarkAtLineHead::Prohibited
        && either_member(crate::spec::ITERATION_MARK, &['々']);
    let matrix_kana =
        matrix && either_class(&[crate::spec::PROLONGED_SOUND_MARK, crate::spec::SMALL_KANA]);

    match style.kinsoku_level() {
        KinsokuLevel::VeryLoose => {
            either_class(&[
                crate::spec::HYPHEN,
                crate::spec::DIVIDING_PUNCTUATION,
                crate::spec::MIDDLE_DOT,
                crate::spec::ITERATION_MARK,
                crate::spec::PREFIXED_ABBREVIATION,
                crate::spec::POSTFIXED_ABBREVIATION,
            ]) || matrix_kana
                || (before == crate::spec::INSEPARABLE
                    && after == crate::spec::INSEPARABLE
                    && cl_08_same_kind(style, before_character, after_character))
        },
        KinsokuLevel::Loose => {
            either_class(&[crate::spec::HYPHEN])
                || either_member(crate::spec::MIDDLE_DOT, &['・', '･'])
                || both_members(crate::spec::INSEPARABLE, '…')
                || both_members(crate::spec::INSEPARABLE, '‥')
                || iteration_relaxed
                || matrix_kana
                || either_member(crate::spec::POSTFIXED_ABBREVIATION, &['%', '％'])
        },
        KinsokuLevel::Strict => iteration_relaxed || matrix_kana,
        KinsokuLevel::VeryStrict => false,
    }
}

const fn inseparable_member_pair(before: Option<char>, after: Option<char>) -> bool {
    matches!(
        (before, after),
        (Some('—'), Some('—'))
            | (Some('…'), Some('…'))
            | (Some('‥'), Some('‥'))
            | (Some('〳' | '〴'), Some('〵'))
    )
}

pub(super) fn cl_08_same_kind(style: &Style, before: Option<char>, after: Option<char>) -> bool {
    match (before, after) {
        (Some(before), Some(after)) if before == after => true,
        (Some(before), Some(after)) => {
            style.inseparable_kind() == InseparableKind::MarkFamily
                && matches!(before, '〳' | '〴' | '〵')
                && matches!(after, '〳' | '〴' | '〵')
        },
        _ => false,
    }
}";

const RUBY_SLOTS: &str = r"pub(super) fn ruby_spacing_slots(
    text: &crate::ShapedText,
    range: &Range<usize>,
    context: RubySpacingContext<'_>,
) -> Result<RubySpacingSlots, crate::ComposeError> {
    ruby_spacing_slots_by(text, range, context, crate::spec::class_of)
}";

const SENTENCE: &str = r"pub(super) const fn percent_class(
    style: &Style,
    before: u8,
    after: u8,
    character: Option<char>,
) -> u8 {
    use crate::style::KinsokuLevel;

    if before == 24
        && after == 13
        && matches!(character, Some('%' | '％'))
        && matches!(
            style.kinsoku_level(),
            KinsokuLevel::Loose | KinsokuLevel::VeryLoose
        )
    {
        19
    } else {
        after
    }
}

pub(super) fn ordinary_boundary_space_after_with_style(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
) -> i32 {
    let clusters = paragraph.text.clusters();
    let Some(following_ordinal) = ordinal.checked_add(1) else {
        return 0;
    };
    let Some(current) = clusters.get(ordinal) else {
        return 0;
    };
    let Some(following) = clusters.get(following_ordinal) else {
        return 0;
    };
    let current_character = single_cluster_character(paragraph, current);
    let following_character = single_cluster_character(paragraph, following);
    let current_solid = current_character
        .is_some_and(|character| contextual_punctuation_is_solid(paragraph, current, character));
    let following_solid = following_character
        .is_some_and(|character| contextual_punctuation_is_solid(paragraph, following, character));
    let current_size = current
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let following_size = following
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let before = class_of_cluster_with_style(paragraph, style, ordinal);
    let after = class_of_cluster_with_style(paragraph, style, following_ordinal);
    let after = percent_class(style, before, after, following_character);
    if before == 4
        && current.role() == Some(ClusterRole::SentenceTerminator)
        && shares_inline_layout_context(paragraph, ordinal, following_ordinal)
    {
        return if after == crate::spec::CLOSING_BRACKET || after == crate::spec::IDEOGRAPHIC_SPACE {
            0
        } else {
            crate::axis::segment_units(current_size.inline())
        };
    }
    let table = crate::spec::table_one_space(crate::spec::TableOneBoundary {
        order: style.reduction_table(),
        classes: crate::spec::ClassPair { before, after },
        before_size: current_size,
        after_size: following_size,
        solid: crate::spec::SolidSides {
            before: current_solid,
            after: following_solid,
        },
    });
    let table_is_blank = table_one_cell_is_blank(before, after);
    if !table_is_blank
        || style.sentence_medial_dividing_mark() != SentenceMedialDividingMark::QuarterEm
    {
        return table;
    }
    let before_quarter = if before == 4 && current.role() == Some(ClusterRole::SentenceMedial) {
        quarter_inline_size(paragraph, current)
    } else {
        0_i32
    };
    let after_quarter = if after == 4 && following.role() == Some(ClusterRole::SentenceMedial) {
        quarter_inline_size(paragraph, following)
    } else {
        0_i32
    };
    clamped_metric_sum(clamped_metric_sum(table, before_quarter), after_quarter)
}

pub(super) fn is_sentence_final_one_em(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
) -> bool {
    let Some(mark) = ordinal.checked_sub(1) else {
        return false;
    };
    if class_of_cluster_with_style(paragraph, style, ordinal) != crate::spec::IDEOGRAPHIC_SPACE {
        return false;
    }
    paragraph
        .text
        .clusters()
        .get(mark)
        .is_some_and(|cluster| cluster.role() == Some(ClusterRole::SentenceTerminator))
        && class_of_cluster_with_style(paragraph, style, mark) == crate::spec::DIVIDING_PUNCTUATION
        && shares_inline_layout_context(paragraph, mark, ordinal)
}

pub(super) fn width_with_sentence_space(
    input: LineInput<'_>,
    occupied: i64,
) -> (i64, InlineExtent) {
    let LineInput {
        paragraph,
        style,
        context,
    } = input;
    let clusters = paragraph.text.clusters();
    let Some(last) = context
        .end
        .checked_sub(1)
        .filter(|&last| context.start <= last && context.end < clusters.len())
    else {
        return (occupied, InlineExtent::zero());
    };
    let Some(mark) = clusters.get(last) else {
        return (occupied, InlineExtent::zero());
    };
    if mark.role() != Some(ClusterRole::SentenceTerminator)
        || class_of_cluster_with_style(paragraph, style, last) != crate::spec::DIVIDING_PUNCTUATION
        || class_of_cluster_with_style(paragraph, style, context.end)
            == crate::spec::CLOSING_BRACKET
        || !shares_inline_layout_context(paragraph, last, context.end)
    {
        return (occupied, InlineExtent::zero());
    }
    let size = mark
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    fit_sentence_space(occupied, paragraph.line_extent(), size)
}

fn fit_sentence_space(
    occupied: i64,
    measure: InlineExtent,
    size: crate::model::Size,
) -> (i64, InlineExtent) {
    match WideExtent::<Inline>::from_wide(occupied)
        .checked_add(WideExtent::from_extent(size.inline()))
    {
        Some(total) if total <= WideExtent::from_extent(measure) => (total.units(), size.inline()),
        _ => (occupied, InlineExtent::zero()),
    }
}

pub(super) fn sets_nothing_at_a_line_head(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
) -> bool {
    is_western_word_space(paragraph, ordinal) || is_sentence_final_one_em(paragraph, style, ordinal)
}";

const TABLE: &str = r"def cannotStart (c : Nat) : Bool :=
  [2, 3, 4, 5, 6, 7, 9, 10, 11, 29].contains c

def cannotEnd (c : Nat) : Bool :=
  c == 1 || c == 28

def impossible (a b : Nat) : Bool :=
  ((a == 0 || a == 28) && (cannotStart b || b == 20 || b == 0)) ||
  ((b == 0 || b == 29) && (cannotEnd a || a == 12)) ||
  (a == 28 && (ruby b || b == 28)) || (b == 29 && (ruby a || a == 29))

def tableTwo (a b : Nat) : Break :=
  if impossible a b || (a == 28 && b == 26) then .impossible
  else if cannotEnd a || cannotStart b || a == 12 || b == 20 ||
      (a == 24 && (b == 13 || b == 24)) ||
      (a == 25 && (b == 25 || b == 27)) ||
      (a == 27 && (b == 24 || b == 25 || b == 27)) then .joined
  else .opportunity

def expansion (a b : Nat) : Adjustment :=
  let second := Adjustment.move 2 4 2 false
  let third := Adjustment.move 0 2 3 false
  if tableTwo a b == .impossible then .impossible
  else if cannotEnd a || b == 2 || b == 29 then .blank
  else if a == 26 || b == 26 then .residual
  else if [3, 4, 5, 6, 7, 20].contains b then .blank
  else if [2, 3, 4, 5, 6, 7, 14].contains a then
    if [9, 10, 11].contains b then .blank
    else if a == 4 && western b then second else .residual
  else if a == 12 then
    if [1, 14, 24].contains b then .blank else third
  else if b == 1 || b == 14 then .residual
  else if (a == 24 && [13, 24, 27].contains b) ||
      ((a == 25 || a == 27) && (b == 25 || b == 27)) ||
      (a == 27 && b == 24) then .blank
  else if (a == 8 && (b == 24 || b == 25)) || ([9, 10, 11].contains a && b == 8) ||
      (a == 24 && b == 25) || (a == 25 && b == 24) then .residual
  else if ((japanese a || a == 29) && western b) ||
      (western a && (japanese b || (b == 28 && a != 21))) then second
  else third";

const OCCURRENCES: &str = r"def protectedPair (a b : Nat) : Bool :=
  Jlreq.Appendix.cannotEnd a || [2, 6, 7, 29].contains b

def listed (level : Level) (matrix permit : Bool) (c key : Nat) : Bool :=
  let kana := c == 10 || c == 11
  let strict := matrix && (kana || (permit && c == 9 && key == 0x3005))
  match level with
  | .veryStrict => false
  | .strict => strict
  | .loose => strict || c == 3 || (c == 5 && [0x30FB, 0xFF65].contains key) ||
      (c == 13 && [0x25, 0xFF05].contains key)
  | .veryLoose => [3, 4, 5, 9, 12, 13].contains c || (matrix && kana)

def exception (level : Level) (matrix permit sameKind : Bool) (a b x y : Nat) : Bool :=
  let pair := match level with
    | .veryLoose => sameKind
    | .loose => x == y && [0x2025, 0x2026].contains x
    | _ => false
  !protectedPair a b &&
    (listed level matrix permit a x || listed level matrix permit b y ||
     (decide (a = 8 ∧ b = 8) && pair))

def breakClass (level : Level) (matrix : Bool) (policy : Iteration) (c key : Nat)
    (hiragana : Bool) : Nat :=
  if level = .veryStrict then c
  else if c = 9 ∧ key = 0x3005 ∧ policy ≠ .prohibited then 19
  else if matrix then c
  else if c = 10 then 16
  else if c = 11 then (if hiragana then 15 else 16)
  else c

def sentenceEnd (em measure occupied : Nat) : Nat × Nat :=
  (if occupied + em ≤ measure then em else 0, 0)

def joinedMarks (x y : Nat) : Bool :=
  [(0x2014, 0x2014), (0x2026, 0x2026), (0x2025, 0x2025),
   (0x3033, 0x3035), (0x3034, 0x3035)].contains (x, y)

def markKind (family : Bool) (x y : Nat) : Bool :=
  let marks := [0x3033, 0x3034, 0x3035]
  (x != 0 && x == y) || (family && marks.contains x && marks.contains y)

def occurrenceBreak (level : Level) (matrix family grouped quantity : Bool)
    (a b x y : Nat) (hiragana : Bool) : Bool :=
  if protectedPair a b then false
  else if exception level matrix false (markKind family x y) a b x y then true
  else
    let before := breakClass level matrix .prohibited a x false
    let after := breakClass level matrix .prohibited b y hiragana
    let cell := Jlreq.Appendix.tableTwo before after
    if cell = .joined then false
    else match before, after with
    | 8, 8 => !joinedMarks x y
    | 24, 27 => grouped
    | 27, 13 => !quantity && !decide (0x30 ≤ x ∧ x < 0x3A)
    | _, _ => decide (cell = .opportunity)";

const EXPANSION_MODEL: &str = r"def expansionClass (level : Level) (policy : Iteration) (c key : Nat) (hiragana : Bool) : Nat :=
  if level = .veryStrict then c
  else if c = 9 ∧ key = 0x3005 ∧ (level = .veryLoose ∨ policy ≠ .prohibited) then 19
  else if c = 10 then 16
  else if c = 11 then (if hiragana then 15 else 16)
  else c

def percentClass (level : Level) (before after key : Nat) : Nat :=
  if before = 24 ∧ after = 13 ∧ (level = .veryLoose ∨ level = .loose) ∧
      (key = 0x25 ∨ key = 0xFF05) then 19 else after

def occurrenceExpansion (level : Level) (policy : Iteration) (family quantity western : Bool)
    (before after x y : Nat) (leftHira rightHira : Bool) : Adjustment :=
  let a := expansionClass level policy before x leftHira
  let b := percentClass level a (expansionClass level policy after y rightHira) y
  if a = 8 ∧ b = 8 ∧ markKind family x y then .blank
  else if a = 27 ∧ b = 13 ∧ (quantity = true ∨ 0x30 ≤ x ∧ x < 0x3A) then .blank
  else if a = 27 ∧ b = 27 ∧ western then .residual
  else expansion a b

def groupedSpacing (level : Level) (order : Ladder) (key left right : Nat) :
    Nat × Adjustment × Adjustment :=
  let after := percentClass level 24 13 key
  let pair := components (interiorSpace order 24 after) left right
  let upper := occurrenceExpansion level .prohibited false false false 24 13 49 key false false
  (pair.1 + pair.2, reduction order 24 after, if order = .book then .blank else upper)";

const EXPANSION: &str = r"pub(super) fn append_table_reduction_sites(
    input: ParagraphInput<'_>,
    ordinal: usize,
    boundary: usize,
    sites: &mut Vec<ReductionSite>,
) {
    let ParagraphInput { paragraph, style } = input;
    let clusters = paragraph.text.clusters();
    let Some([before_cluster, after_cluster, ..]) = clusters.get(ordinal..) else {
        return;
    };
    let Some(next) = ordinal.checked_add(1) else {
        return;
    };
    let before = class_of_cluster_with_style(paragraph, style, ordinal);
    let after = class_of_cluster_with_style(paragraph, style, next);
    let before_size = before_cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let after_size = after_cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let before_character = single_cluster_character(paragraph, before_cluster);
    let after_character = single_cluster_character(paragraph, after_cluster);
    let after = percent_class(style, before, after, after_character);
    let before_solid = before_character.is_some_and(|character| {
        contextual_punctuation_is_solid(paragraph, before_cluster, character)
    });
    let after_solid = after_character.is_some_and(|character| {
        contextual_punctuation_is_solid(paragraph, after_cluster, character)
    });
    let components = crate::spec::table_one_space_components(crate::spec::TableOneBoundary {
        order: style.reduction_table(),
        classes: crate::spec::ClassPair { before, after },
        before_size,
        after_size,
        solid: crate::spec::SolidSides {
            before: before_solid,
            after: after_solid,
        },
    });
    let current = placed_boundary_space_after_with_style(paragraph, style, ordinal).max(0_i32);
    if current == 0_i32 {
        return;
    }

    let before_weight = segment_units(before_size.inline());
    let after_weight = segment_units(after_size.inline());
    if append_special_reduction_sites(
        style.reduction_table(),
        ReductionBoundary {
            classes: crate::spec::ClassPair::new(before, after),
            components,
            weights: [before_weight, after_weight],
        },
        boundary,
        sites,
    ) {
        return;
    }

    let Some(cell) = crate::spec::reduction_cell(style.reduction_table(), before, after) else {
        return;
    };
    let active = match components {
        [amount, 0_i32] if amount > 0_i32 => Some((amount, before_weight)),
        [0_i32, amount] if amount > 0_i32 => Some((amount, after_weight)),
        _ => None,
    };
    let (Some((amount, weight)), Some(limit)) = (active, cell.limit) else {
        return;
    };
    let floor = crate::spec::scale_spec_units(weight, limit);
    push_reduction_site(
        sites,
        ReductionSite {
            boundary,
            weight,
            capacity: amount
                .min(current)
                .checked_sub(floor)
                .map_or(0_i32, |capacity| capacity.max(0_i32)),
            stage: cell.stage,
            discrete: cell.two_valued,
        },
    );
}

fn expansion_class(style: &Style, class: u8, character: Option<char>) -> u8 {
    use crate::style::{IterationMarkAtLineHead, KinsokuLevel};

    match (style.kinsoku_level(), class) {
        (KinsokuLevel::VeryStrict, _) => class,
        (level, crate::spec::ITERATION_MARK)
            if character == Some('々')
                && (level == KinsokuLevel::VeryLoose
                    || style.iteration_mark_at_line_head()
                        != IterationMarkAtLineHead::Prohibited) =>
        {
            crate::spec::IDEOGRAPH
        },
        (_, crate::spec::PROLONGED_SOUND_MARK) => 16,
        (_, crate::spec::SMALL_KANA) => {
            if character.is_some_and(crate::spec::is_hiragana) {
                15
            } else {
                16
            }
        },
        _ => class,
    }
}

pub(super) fn boundary_expansion_site(
    paragraph: &Paragraph,
    style: &Style,
    before: usize,
) -> ExpansionSite {
    let Some(cluster) = paragraph.text.clusters().get(before) else {
        return ExpansionSite::None;
    };
    let Some(after) = before.checked_add(1) else {
        return ExpansionSite::None;
    };
    let Some(after_cluster) = paragraph.text.clusters().get(after) else {
        return ExpansionSite::None;
    };
    if is_western_word_space(paragraph, before) {
        return western_space_expansion_site(
            ParagraphInput { paragraph, style },
            before,
            after,
            cluster,
        );
    }
    if expansion_inside_complex(paragraph, before, after, cluster.range().end) {
        return ExpansionSite::None;
    }

    let before_character = single_cluster_character(paragraph, cluster);
    let after_character = single_cluster_character(paragraph, after_cluster);
    let before_class = expansion_class(
        style,
        class_of_cluster_with_style(paragraph, style, before),
        before_character,
    );
    let after_class = expansion_class(
        style,
        class_of_cluster_with_style(paragraph, style, after),
        after_character,
    );
    let after_class = percent_class(style, before_class, after_class, after_character);
    if before_class == 8
        && after_class == 8
        && cl_08_same_kind(style, before_character, after_character)
    {
        return ExpansionSite::None;
    }
    if before_class == 27 && after_class == 13 {
        let role = cluster.role();
        if role == Some(ClusterRole::QuantitySymbol)
            || before_character.is_some_and(|character| character.is_ascii_digit())
        {
            return ExpansionSite::None;
        }
    }
    let Some(cell) = crate::spec::expansion_cell(before_class, after_class) else {
        return ExpansionSite::None;
    };
    let before_size = cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let after_size = after_cluster
        .size_override()
        .unwrap_or_else(|| paragraph.text.size());
    let before_solid = before_character
        .is_some_and(|character| contextual_punctuation_is_solid(paragraph, cluster, character));
    let after_solid = after_character.is_some_and(|character| {
        contextual_punctuation_is_solid(paragraph, after_cluster, character)
    });
    let boundary = crate::spec::TableOneBoundary {
        order: style.reduction_table(),
        classes: crate::spec::ClassPair {
            before: before_class,
            after: after_class,
        },
        before_size,
        after_size,
        solid: crate::spec::SolidSides {
            before: before_solid,
            after: after_solid,
        },
    };
    table_expansion_site(ParagraphInput { paragraph, style }, before, boundary, cell)
}

fn table_expansion_site(
    input: ParagraphInput<'_>,
    before: usize,
    boundary: crate::spec::TableOneBoundary,
    cell: &crate::generated::RawRangedCell,
) -> ExpansionSite {
    let ParagraphInput { paragraph, style } = input;
    let crate::spec::TableOneBoundary {
        classes:
            crate::spec::ClassPair {
                before: before_class,
                after: after_class,
            },
        before_size,
        after_size,
        ..
    } = boundary;
    let components = crate::spec::table_one_space_components(boundary);
    let weight = match components {
        [0_i32, amount] if amount > 0_i32 => segment_units(after_size.inline()),
        _ => segment_units(before_size.inline()),
    };
    if before_class == crate::spec::WESTERN_CHARACTER
        && after_class == crate::spec::WESTERN_CHARACTER
        && style.expansion_order() == ExpansionOrder::Implementation
    {
        return ExpansionSite::Site {
            weight,
            bounded: None,
            residual: true,
        };
    }
    if cell.residual {
        return ExpansionSite::Site {
            weight,
            bounded: None,
            residual: true,
        };
    }
    let Some(limit) = cell.limit else {
        return ExpansionSite::None;
    };
    let current = placed_boundary_space_after_with_style(paragraph, style, before);
    let ceiling = table_five_withholds_expansion(
        style,
        weight,
        expansion_ceiling(
            style,
            crate::spec::ClassPair::new(before_class, after_class),
            weight,
            crate::spec::scale_spec_units(weight, limit),
        ),
    );
    let cap = clamped_metric_difference(ceiling, current).max(0_i32);
    if cap == 0 {
        ExpansionSite::None
    } else {
        ExpansionSite::Site {
            weight,
            bounded: Some((cap, cell.stage)),
            residual: false,
        }
    }
}

fn table_five_withholds_expansion(style: &Style, weight: i32, ceiling: i32) -> i32 {
    const QUARTERS_PER_WHOLE: i32 = 4;
    if style.reduction_table() == ReductionTable::Table5 {
        return ceiling.min(crate::spec::scale_spec_units(
            weight,
            crate::generated::UNITS_PER_EM
                .checked_div(QUARTERS_PER_WHOLE)
                .unwrap_or_default(),
        ));
    }
    ceiling
}

pub(super) fn expansion_ceiling(
    style: &Style,
    classes: crate::spec::ClassPair,
    weight: i32,
    table: i32,
) -> i32 {
    let crate::spec::ClassPair { before, after } = classes;
    if !matches!((before, after), (19, 27) | (27, 19)) {
        return table;
    }
    match style.japanese_latin_expansion_ceiling() {
        JapaneseLatinExpansionCeiling::HalfEm => half_rounded_up(weight),
        JapaneseLatinExpansionCeiling::ThirdEm => {
            crate::arith::Em720::new(240).resolve_units(weight)
        },
        JapaneseLatinExpansionCeiling::Rigid => quarter_rounded_up(weight),
    }
}";
