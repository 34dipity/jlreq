// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Specification facts used by composition.

use crate::arith::{
    Em720, clamped_metric_sum, clamped_wide_sum, div_trunc, rem_trunc, wide_product,
};
use crate::axis::narrow;
use crate::generated::appendix_a::{LISTINGS, Listing, MAX_KEY_LEN, REMARKS, Remark};
use crate::generated::folding::FOLDS;
use crate::generated::ideograph::RANGES as IDEOGRAPH_RANGES;
use crate::generated::script::{HIRAGANA, KATAKANA, RANGES as SCRIPT_RANGES};
use crate::generated::{RawBreakCell, RawRangedCell, UNITS_PER_EM};
use crate::model::{ClusterRole, Frame, Size, WritingMode};
use crate::style::{
    AmbiguousContext, GroupedNumeralQualification, ReductionTable, UnlistedCodePoint,
};

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
#[cfg(jlreq_lean_vectors)]
mod lean_vectors;

pub(crate) const OPENING_BRACKET: u8 = 1;
pub(crate) const CLOSING_BRACKET: u8 = 2;
pub(crate) const HYPHEN: u8 = 3;
pub(crate) const DIVIDING_PUNCTUATION: u8 = 4;
pub(crate) const MIDDLE_DOT: u8 = 5;
pub(crate) const FULL_STOP: u8 = 6;
pub(crate) const COMMA: u8 = 7;
pub(crate) const INSEPARABLE: u8 = 8;
pub(crate) const ITERATION_MARK: u8 = 9;
pub(crate) const PROLONGED_SOUND_MARK: u8 = 10;
pub(crate) const SMALL_KANA: u8 = 11;
pub(crate) const PREFIXED_ABBREVIATION: u8 = 12;
pub(crate) const POSTFIXED_ABBREVIATION: u8 = 13;
pub(crate) const IDEOGRAPHIC_SPACE: u8 = 14;
pub(crate) const MATH_SYMBOL: u8 = 17;
pub(crate) const MATH_OPERATOR: u8 = 18;
pub(crate) const IDEOGRAPH: u8 = 19;
pub(crate) const ORNAMENTED_COMPLEX: u8 = 21;
pub(crate) const GROUPED_NUMERAL: u8 = 24;
pub(crate) const WESTERN_CHARACTER: u8 = 27;
pub(crate) const WARICHU_OPENING_BRACKET: u8 = 28;
pub(crate) const WARICHU_CLOSING_BRACKET: u8 = 29;
pub(crate) const CLASS_COUNT: u8 = crate::generated::VALIDATED_CLASS_COUNT;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ClassSet(u32);

impl ClassSet {
    const EMPTY: Self = Self(0);

    const fn only(class: u8) -> Self {
        Self(class_bit(class))
    }

    #[cfg(kani)]
    const fn from_bits(bits: u32) -> Self {
        Self(bits & (u32::MAX >> 2))
    }

    #[cfg(test)]
    const fn bits(self) -> u32 {
        self.0
    }

    const fn insert(self, class: u8) -> Self {
        self.union(Self::only(class))
    }

    const fn contains(self, class: u8) -> bool {
        self.0 & class_bit(class) != 0
    }

    const fn intersect(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    const fn is_empty(self) -> bool {
        self.0 == 0
    }

    fn first(self) -> Option<u8> {
        if self.is_empty() {
            return None;
        }
        class_from_ordinal(self.0.trailing_zeros().checked_add(1))
    }

    fn last(self) -> Option<u8> {
        if self.is_empty() {
            return None;
        }
        class_from_ordinal(u32::BITS.checked_sub(self.0.leading_zeros()))
    }
}

fn class_from_ordinal(ordinal: Option<u32>) -> Option<u8> {
    let ordinal = ordinal?;
    match u8::try_from(ordinal) {
        Ok(class) => Some(class),
        Err(_) => None,
    }
}

const CONSTRUCT_CLASSES: ClassSet = ClassSet::EMPTY
    .insert(20)
    .insert(21)
    .insert(22)
    .insert(23)
    .insert(24)
    .insert(25)
    .insert(28)
    .insert(29)
    .insert(30);

const FULL_EM_TRIM_CLASSES: ClassSet = ClassSet::EMPTY
    .insert(OPENING_BRACKET)
    .insert(CLOSING_BRACKET)
    .insert(MIDDLE_DOT)
    .insert(FULL_STOP)
    .insert(COMMA);

#[derive(Clone, Copy)]
pub(crate) struct Classification {
    pub(crate) frame: Frame,
    pub(crate) role: Option<ClusterRole>,
    pub(crate) writing_mode: WritingMode,
    pub(crate) unlisted: UnlistedCodePoint,
    pub(crate) ambiguous: AmbiguousContext,
    pub(crate) grouped: GroupedNumeralQualification,
}

fn occurrence_key(first: char, second: Option<char>) -> Option<[u32; MAX_KEY_LEN]> {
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
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SolidSides {
    pub(crate) before: bool,
    pub(crate) after: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct ClassPair {
    pub(crate) before: u8,
    pub(crate) after: u8,
}

impl ClassPair {
    pub(crate) const fn new(before: u8, after: u8) -> Self {
        Self { before, after }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TableOneBoundary {
    pub(crate) order: ReductionTable,
    pub(crate) classes: ClassPair,
    pub(crate) before_size: Size,
    pub(crate) after_size: Size,
    pub(crate) solid: SolidSides,
}

pub(crate) fn table_one_space(boundary: TableOneBoundary) -> i32 {
    table_one_space_components(boundary)
        .into_iter()
        .fold(0_i32, clamped_metric_sum)
}

/// Under Table 4 only the middle dot contributes space after a comma, as B.2 note 5 specifies.
pub(crate) fn table_one_space_components(boundary: TableOneBoundary) -> [i32; 2] {
    let TableOneBoundary {
        order,
        classes: ClassPair { before, after },
        before_size,
        after_size,
        solid,
    } = boundary;
    let Some(cell) = crate::generated::table1::cell(before, after) else {
        return [0, 0];
    };
    let omit_before = solid.before
        || matches!(
            (order, before, after),
            (ReductionTable::Table4, COMMA, MIDDLE_DOT)
        );
    let mut leading = 0_i32;
    let mut trailing = 0_i32;
    for term in cell.terms {
        if (term.trailing && solid.after) || (!term.trailing && omit_before) {
            continue;
        }
        let (size, slot) = if term.trailing {
            (
                crate::axis::segment_units(after_size.inline()),
                &mut trailing,
            )
        } else {
            (
                crate::axis::segment_units(before_size.inline()),
                &mut leading,
            )
        };
        *slot = clamped_metric_sum(*slot, scale_spec_units(size, term.amount));
    }
    [leading, trailing]
}

pub(crate) fn table_two_cell(before: u8, after: u8) -> Option<RawBreakCell> {
    crate::generated::table2::cell(before, after).copied()
}

pub(crate) fn reduction_cell(
    order: ReductionTable,
    before: u8,
    after: u8,
) -> Option<&'static RawRangedCell> {
    match order {
        ReductionTable::Table3 => crate::generated::table3::cell(before, after),
        ReductionTable::Table4 => crate::generated::table4::cell(before, after),
        ReductionTable::Table5 => crate::generated::table5::cell(before, after),
    }
}

pub(crate) fn expansion_cell(before: u8, after: u8) -> Option<&'static RawRangedCell> {
    crate::generated::table6::cell(before, after)
}

const fn class_bit(class: u8) -> u32 {
    match class {
        1..=CLASS_COUNT => (1_u32 << class) >> 1,
        _ => 0,
    }
}

fn candidates(key: [u32; MAX_KEY_LEN], selected: &[Listing]) -> ClassSet {
    let mut classes = selected
        .iter()
        .fold(ClassSet::EMPTY, |set, listing| set.insert(listing.class));
    if key[1] == 0
        && char::from_u32(key[0]).is_some_and(is_ideograph)
        && !classes.contains(IDEOGRAPH)
    {
        classes = classes.insert(IDEOGRAPH);
    }
    classes
}

/// Each generated listing has one remark index, checked when the module is compiled.
fn entries_with_remarks(
    rows: &'static [Listing],
) -> impl Iterator<Item = (&'static Listing, &'static Remark)> {
    rows.iter()
        .filter_map(|listing| Some((listing, REMARKS.get(listing.remark)?)))
}

fn narrow_by_usage(classes: ClassSet, rows: &'static [Listing], mode: WritingMode) -> ClassSet {
    let narrowed = entries_with_remarks(rows).fold(ClassSet::EMPTY, |set, (listing, remark)| {
        let usage = remark.usage;
        let permitted = usage == crate::generated::appendix_a::USAGE_UNQUALIFIED
            || (usage == crate::generated::appendix_a::USAGE_HORIZONTAL_ONLY
                && mode == WritingMode::HorizontalTb)
            || (usage == crate::generated::appendix_a::USAGE_VERTICAL_ONLY
                && mode == WritingMode::VerticalRl);
        if permitted {
            set.insert(listing.class)
        } else {
            set
        }
    });
    keep(classes, classes.intersect(narrowed))
}

fn narrow_by_frame(classes: ClassSet, rows: &'static [Listing], frame: Frame) -> ClassSet {
    let frame_bit = match frame {
        Frame::FullEm => crate::generated::appendix_a::FRAME_FULL_EM,
        Frame::HalfEm => crate::generated::appendix_a::FRAME_HALF_EM,
        Frame::Proportional => crate::generated::appendix_a::FRAME_PROPORTIONAL,
    };
    let permitted = entries_with_remarks(rows).fold(ClassSet::EMPTY, |set, (listing, remark)| {
        let frames = remark.frames;
        if frames == crate::generated::appendix_a::FRAMES_UNSTATED || frames & frame_bit != 0 {
            set.insert(listing.class)
        } else {
            set
        }
    });
    let mut narrowed = keep(classes, classes.intersect(permitted));
    let explicitly_stated =
        entries_with_remarks(rows).fold(ClassSet::EMPTY, |set, (listing, remark)| {
            let frames = remark.frames;
            let stated_by_advance = matches!(listing.class, 1 | 2 | 5 | 6 | 7)
                && matches!(frame, Frame::FullEm | Frame::HalfEm);
            if (1..20).contains(&listing.class) && (frames & frame_bit != 0 || stated_by_advance) {
                set.insert(listing.class)
            } else {
                set
            }
        });
    if !explicitly_stated.is_empty() {
        narrowed = keep(
            narrowed,
            narrowed.intersect(explicitly_stated.union(CONSTRUCT_CLASSES)),
        );
    }
    if frame == Frame::Proportional {
        let without_half_advance = narrowed.without(FULL_EM_TRIM_CLASSES);
        narrowed = keep(narrowed, without_half_advance);
    }
    match frame {
        Frame::HalfEm if narrowed.contains(GROUPED_NUMERAL) => {
            narrowed.without(ClassSet::only(IDEOGRAPH))
        },
        Frame::Proportional if narrowed.contains(WESTERN_CHARACTER) => {
            narrowed.without(ClassSet::only(IDEOGRAPH))
        },
        Frame::FullEm if narrowed.contains(IDEOGRAPH) => {
            narrowed.without(ClassSet::only(WESTERN_CHARACTER))
        },
        Frame::FullEm | Frame::HalfEm | Frame::Proportional => narrowed,
    }
}

fn narrow_by_role(
    classes: ClassSet,
    role: Option<ClusterRole>,
    character: char,
    grouped_numeral_requires_role: bool,
) -> ClassSet {
    let selected = match role {
        Some(
            ClusterRole::DecimalPoint
            | ClusterRole::DigitGroupSeparator
            | ClusterRole::GroupedNumeral,
        ) => ClassSet::only(24),
        Some(ClusterRole::SentenceMedial | ClusterRole::SentenceTerminator) => ClassSet::only(4),
        Some(ClusterRole::UnitSymbol) => ClassSet::only(25),
        Some(ClusterRole::WarichuBracket) if single_has_class(character, OPENING_BRACKET) => {
            ClassSet::only(WARICHU_OPENING_BRACKET)
        },
        Some(ClusterRole::WarichuBracket) if single_has_class(character, CLOSING_BRACKET) => {
            ClassSet::only(WARICHU_CLOSING_BRACKET)
        },
        _ if grouped_numeral_requires_role && classes.contains(24) => {
            return ClassSet::only(WESTERN_CHARACTER);
        },
        _ => return classes,
    };
    keep(classes, classes.intersect(selected))
}

fn listings_for_candidate(key: [u32; MAX_KEY_LEN]) -> &'static [Listing] {
    let literal = listings(key);
    if !literal.is_empty() || key[1] != 0 {
        return literal;
    }
    char::from_u32(key[0])
        .and_then(fold)
        .map_or(literal, |folded| listings([u32::from(folded), 0]))
}

const fn keep(original: ClassSet, narrowed: ClassSet) -> ClassSet {
    if narrowed.is_empty() {
        original
    } else {
        narrowed
    }
}

pub(crate) fn scale_spec_units(size: i32, units: i32) -> i32 {
    if let Some(amount) = Em720::from_i32(units) {
        return amount.resolve_units(size);
    }
    let product = wide_product(size, units);
    let Some(denominator) = core::num::NonZeroI64::new(i64::from(UNITS_PER_EM)) else {
        return narrow(product);
    };
    let whole = match div_trunc(product, denominator) {
        Some(value) => value,
        None => product,
    };
    let has_remainder = rem_trunc(product, denominator).is_some_and(|remainder| remainder != 0);
    let rounded = clamped_wide_sum(whole, i64::from(has_remainder));
    narrow(rounded)
}

pub(crate) fn single_has_class(character: char, class: u8) -> bool {
    if class == IDEOGRAPH && is_ideograph(character) {
        return true;
    }
    let literal = [u32::from(character), 0];
    let literal_listings = listings(literal);
    if !literal_listings.is_empty() {
        return literal_listings
            .iter()
            .any(|listing| listing.class == class);
    }
    let Some(folded) = fold(character) else {
        return false;
    };
    listings([u32::from(folded), 0])
        .iter()
        .any(|listing| listing.class == class)
}

/// Keep the two-scalar keys in the order of the validated Appendix A table.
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
}

pub(crate) fn is_hiragana(character: char) -> bool {
    script(character) == Some(HIRAGANA)
}

pub(crate) fn is_katakana(character: char) -> bool {
    script(character) == Some(KATAKANA)
}

/// Return whether `character` has the Unicode `Unified_Ideograph` property.
///
/// The lookup uses the Unicode version in [`crate::SPECIFICATION`].
/// It tests one scalar value without compatibility folding.
///
/// ```
/// use jlreq_core::is_unified_ideograph;
///
/// assert!(is_unified_ideograph('漢'));
/// assert!(!is_unified_ideograph('々'));
/// ```
#[must_use]
pub fn is_ideograph(character: char) -> bool {
    let code_point = u32::from(character);
    IDEOGRAPH_RANGES
        .binary_search_by(|range| {
            if code_point < range.first {
                core::cmp::Ordering::Greater
            } else if code_point > range.last {
                core::cmp::Ordering::Less
            } else {
                core::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

fn listings(key: [u32; MAX_KEY_LEN]) -> &'static [Listing] {
    let [first, second] = key;
    let start = LISTINGS.partition_point(|listing| {
        let [major, minor] = listing.key;
        major < first || (major == first && minor < second)
    });
    let rest = LISTINGS.get(start..).unwrap_or_default();
    let count = rest.partition_point(|listing| {
        let [major, minor] = listing.key;
        major == first && minor == second
    });
    rest.get(..count).unwrap_or_default()
}

fn fold(character: char) -> Option<char> {
    let found = match FOLDS.binary_search_by_key(&u32::from(character), |fold| fold.source) {
        Ok(found) => found,
        Err(_) => return None,
    };
    let fold = FOLDS.get(found)?;
    char::from_u32(fold.target)
}

fn script(character: char) -> Option<u8> {
    let code_point = u32::from(character);
    let found = match SCRIPT_RANGES.binary_search_by(|range| {
        if code_point < range.first {
            core::cmp::Ordering::Greater
        } else if code_point > range.last {
            core::cmp::Ordering::Less
        } else {
            core::cmp::Ordering::Equal
        }
    }) {
        Ok(found) => found,
        Err(_) => return None,
    };
    SCRIPT_RANGES.get(found).map(|range| range.script)
}

pub(crate) const fn full_em_trim_weights(class: u8, frame: Frame) -> Option<(i32, i32)> {
    if !matches!(frame, Frame::FullEm) {
        return None;
    }
    match class {
        1 => Some((1, 0)),
        2 | 6 | 7 => Some((0, 1)),
        5 => Some((1, 1)),
        _ => None,
    }
}

pub(crate) const fn half_inline_size(size: Size) -> i32 {
    crate::axis::segment_units(size.half_rounded_up().inline())
}

#[cfg(test)]
mod tests {
    mod tables;

    use super::{
        AmbiguousContext, CLOSING_BRACKET, CONSTRUCT_CLASSES, ClassSet, ClusterRole, FOLDS, Frame,
        GroupedNumeralQualification, IDEOGRAPH, IDEOGRAPH_RANGES, LISTINGS, MAX_KEY_LEN,
        OPENING_BRACKET, SCRIPT_RANGES, UnlistedCodePoint, WritingMode, candidates, class_of,
        is_hiragana, is_ideograph, is_katakana, is_pair, listings_for_candidate, narrow_by_frame,
        narrow_by_role, narrow_by_usage, script, single_has_class,
    };
    use alloc::{string::String, vec::Vec};

    const ALL_CLASSES: u32 = (1_u32 << 30) - 1;
    const ALL_CLASS_SET: ClassSet = ClassSet(ALL_CLASSES);
    const REFERENCE_CONSTRUCT_CLASSES: u32 = ref_bit(20)
        | ref_bit(21)
        | ref_bit(22)
        | ref_bit(23)
        | ref_bit(24)
        | ref_bit(25)
        | ref_bit(28)
        | ref_bit(29)
        | ref_bit(30);

    const fn ref_bit(class: u8) -> u32 {
        match class.checked_sub(1) {
            Some(bit) => 1_u32 << bit,
            None => 0,
        }
    }

    fn ref_literal(key: [u32; MAX_KEY_LEN]) -> Vec<&'static crate::generated::appendix_a::Listing> {
        LISTINGS
            .iter()
            .filter(|listing| listing.key == key)
            .collect()
    }

    fn ref_fold(character: char) -> Option<char> {
        FOLDS
            .iter()
            .find(|fold| fold.source == u32::from(character))
            .and_then(|fold| char::from_u32(fold.target))
    }

    fn ref_candidate_listings(
        key: [u32; MAX_KEY_LEN],
    ) -> Vec<&'static crate::generated::appendix_a::Listing> {
        let literal = ref_literal(key);
        if !literal.is_empty() || key[1] != 0 {
            return literal;
        }
        char::from_u32(key[0])
            .and_then(ref_fold)
            .map_or(literal, |folded| ref_literal([u32::from(folded), 0]))
    }

    fn ref_is_ideograph(character: char) -> bool {
        let code_point = u32::from(character);
        IDEOGRAPH_RANGES
            .iter()
            .any(|range| range.first <= code_point && code_point <= range.last)
    }

    fn ref_candidates(key: [u32; MAX_KEY_LEN]) -> u32 {
        let mut classes = ref_candidate_listings(key)
            .iter()
            .fold(0, |set, listing| set | ref_bit(listing.class));
        if key[1] == 0
            && char::from_u32(key[0]).is_some_and(ref_is_ideograph)
            && classes & ref_bit(IDEOGRAPH) == 0
        {
            classes |= ref_bit(IDEOGRAPH);
        }
        classes
    }

    const fn ref_keep(original: u32, narrowed: u32) -> u32 {
        if narrowed == 0 { original } else { narrowed }
    }

    fn ref_narrow_by_usage(classes: u32, key: [u32; MAX_KEY_LEN], mode: WritingMode) -> u32 {
        let narrowed = ref_candidate_listings(key).iter().fold(0, |set, listing| {
            let usage = crate::generated::appendix_a::REMARKS[listing.remark].usage;
            let permitted = usage == crate::generated::appendix_a::USAGE_UNQUALIFIED
                || (usage == crate::generated::appendix_a::USAGE_HORIZONTAL_ONLY
                    && mode == WritingMode::HorizontalTb)
                || (usage == crate::generated::appendix_a::USAGE_VERTICAL_ONLY
                    && mode == WritingMode::VerticalRl);
            if permitted {
                set | ref_bit(listing.class)
            } else {
                set
            }
        });
        ref_keep(classes, classes & narrowed)
    }

    fn ref_narrow_by_frame(classes: u32, key: [u32; MAX_KEY_LEN], frame: Frame) -> u32 {
        let frame_bit = match frame {
            Frame::FullEm => crate::generated::appendix_a::FRAME_FULL_EM,
            Frame::HalfEm => crate::generated::appendix_a::FRAME_HALF_EM,
            Frame::Proportional => crate::generated::appendix_a::FRAME_PROPORTIONAL,
        };
        let listings = ref_candidate_listings(key);
        let permitted = listings.iter().fold(0, |set, listing| {
            let frames = crate::generated::appendix_a::REMARKS[listing.remark].frames;
            if frames == crate::generated::appendix_a::FRAMES_UNSTATED || frames & frame_bit != 0 {
                set | ref_bit(listing.class)
            } else {
                set
            }
        });
        let mut narrowed = ref_keep(classes, classes & permitted);
        let explicitly_stated = listings.iter().fold(0, |set, listing| {
            let frames = crate::generated::appendix_a::REMARKS[listing.remark].frames;
            let stated_by_advance = matches!(listing.class, 1 | 2 | 5 | 6 | 7)
                && matches!(frame, Frame::FullEm | Frame::HalfEm);
            if listing.class < 20 && (frames & frame_bit != 0 || stated_by_advance) {
                set | ref_bit(listing.class)
            } else {
                set
            }
        });
        if explicitly_stated != 0 {
            narrowed = ref_keep(
                narrowed,
                narrowed & (explicitly_stated | REFERENCE_CONSTRUCT_CLASSES),
            );
        }
        if frame == Frame::Proportional {
            let without_half_advance =
                narrowed & !(ref_bit(1) | ref_bit(2) | ref_bit(5) | ref_bit(6) | ref_bit(7));
            narrowed = ref_keep(narrowed, without_half_advance);
        }
        if frame == Frame::HalfEm && narrowed & ref_bit(24) != 0 {
            narrowed &= !ref_bit(IDEOGRAPH);
        }
        if narrowed & ref_bit(IDEOGRAPH) != 0 && narrowed & ref_bit(27) != 0 {
            narrowed = match frame {
                Frame::Proportional => narrowed & !ref_bit(IDEOGRAPH),
                Frame::FullEm => narrowed & !ref_bit(27),
                Frame::HalfEm => narrowed,
            };
        }
        narrowed
    }

    fn ref_narrow_by_role(
        classes: u32,
        role: Option<ClusterRole>,
        character: char,
        grouped_numeral_requires_role: bool,
    ) -> u32 {
        let selected = match role {
            Some(
                ClusterRole::DecimalPoint
                | ClusterRole::DigitGroupSeparator
                | ClusterRole::GroupedNumeral,
            ) => ref_bit(24),
            Some(ClusterRole::SentenceMedial | ClusterRole::SentenceTerminator) => ref_bit(4),
            Some(ClusterRole::UnitSymbol) => ref_bit(25),
            Some(ClusterRole::WarichuBracket) if single_has_class(character, OPENING_BRACKET) => {
                ref_bit(28)
            },
            Some(ClusterRole::WarichuBracket) if single_has_class(character, CLOSING_BRACKET) => {
                ref_bit(29)
            },
            _ if grouped_numeral_requires_role && classes & ref_bit(24) != 0 => {
                return ref_bit(27);
            },
            _ => return classes,
        };
        ref_keep(classes, classes & selected)
    }

    fn ref_first(classes: u32) -> Option<u8> {
        (1..=30).find(|class| classes & ref_bit(*class) != 0)
    }

    fn ref_last(classes: u32) -> Option<u8> {
        (1..=30).rev().find(|class| classes & ref_bit(*class) != 0)
    }

    fn ref_class_of(piece: &str, context: super::Classification) -> u8 {
        let super::Classification {
            frame,
            role,
            writing_mode: mode,
            unlisted,
            ambiguous,
            grouped,
        } = context;
        let mut characters = piece.chars();
        let Some(first) = characters.next() else {
            return IDEOGRAPH;
        };
        let second = characters.next();
        let longer = characters.next().is_some();
        let key = [u32::from(first), second.map_or(0, u32::from)];
        let mut classes = if longer || second == Some('\0') {
            0
        } else {
            ref_candidates(key)
        };
        if classes == 0 {
            return if unlisted == UnlistedCodePoint::Ideographic || frame != Frame::Proportional {
                19
            } else {
                27
            };
        }
        classes = ref_narrow_by_usage(classes, key, mode);
        classes = ref_narrow_by_frame(classes, key, frame);
        classes = ref_narrow_by_role(
            classes,
            role,
            first,
            grouped == GroupedNumeralQualification::ByRole,
        );
        let select = |set| {
            if ambiguous == AmbiguousContext::HighestClass {
                ref_last(set)
            } else {
                ref_first(set)
            }
        };
        select(classes & !REFERENCE_CONSTRUCT_CLASSES)
            .or_else(|| select(classes))
            .unwrap_or(IDEOGRAPH)
    }

    #[test]
    fn literal_membership_precedes_wide_folding() {
        assert!(!single_has_class('\u{3000}', 26));
        assert!(single_has_class('\u{ff08}', OPENING_BRACKET));
    }

    #[test]
    fn one_scalar_keys_do_not_absorb_a_following_nul() {
        for listing in LISTINGS {
            let [first, second] = listing.key;
            let first = char::from_u32(first).expect("Appendix A scalar");
            let second = char::from_u32(second).expect("Appendix A scalar or padding");
            assert_eq!(is_pair(first, second), listing.key_len == 2);
        }
    }

    #[test]
    fn generated_pair_and_unicode_ranges_are_queryable() {
        assert!(is_pair('\u{02e5}', '\u{02e9}'));
        assert!(is_hiragana('あ'));
        assert!(is_katakana('ア'));
        assert!(is_ideograph('𠀀'));
    }

    #[test]
    fn nul_suffix_does_not_inherit_a_single_key_listing() {
        for listing in LISTINGS.iter().filter(|entry| entry.key_len == 1) {
            let [code, _] = listing.key;
            let first = char::from_u32(code).expect("listed scalar");
            let piece = alloc::format!("{first}\0");
            for (unlisted, expected) in [
                (UnlistedCodePoint::ByFrame, 27_u8),
                (UnlistedCodePoint::Ideographic, 19_u8),
            ] {
                for writing_mode in WritingMode::ALL {
                    let context = super::Classification {
                        frame: Frame::Proportional,
                        role: None,
                        writing_mode,
                        unlisted,
                        ambiguous: AmbiguousContext::LowestClass,
                        grouped: GroupedNumeralQualification::ByRole,
                    };
                    assert_eq!(class_of(&piece, context), expected, "{piece:?}");
                }
            }
        }
    }

    #[test]
    fn longer_clusters_follow_the_unlisted_policy_in_both_directions() {
        for piece in ["abc", "日\0\0", "a\u{301}\u{302}"] {
            for writing_mode in WritingMode::ALL {
                for (unlisted, expected) in [
                    (UnlistedCodePoint::ByFrame, 27_u8),
                    (UnlistedCodePoint::Ideographic, 19_u8),
                ] {
                    let context = super::Classification {
                        frame: Frame::Proportional,
                        role: None,
                        writing_mode,
                        unlisted,
                        ambiguous: AmbiguousContext::LowestClass,
                        grouped: GroupedNumeralQualification::ByRole,
                    };
                    assert_eq!(class_of(piece, context), expected, "{piece:?}");
                }
            }
        }
    }

    #[test]
    fn classification_policy_switches_are_applied_after_generated_membership() {
        assert_eq!(
            class_of(
                "1",
                super::Classification {
                    frame: Frame::HalfEm,
                    role: None,
                    writing_mode: WritingMode::HorizontalTb,
                    unlisted: UnlistedCodePoint::ByFrame,
                    ambiguous: AmbiguousContext::LowestClass,
                    grouped: GroupedNumeralQualification::ByRole,
                },
            ),
            27
        );
        assert_eq!(
            class_of(
                "↔",
                super::Classification {
                    frame: Frame::FullEm,
                    role: None,
                    writing_mode: WritingMode::HorizontalTb,
                    unlisted: UnlistedCodePoint::ByFrame,
                    ambiguous: AmbiguousContext::HighestClass,
                    grouped: GroupedNumeralQualification::ByWidth,
                },
            ),
            19
        );
        assert_eq!(
            class_of(
                "🦀",
                super::Classification {
                    frame: Frame::Proportional,
                    role: None,
                    writing_mode: WritingMode::HorizontalTb,
                    unlisted: UnlistedCodePoint::Ideographic,
                    ambiguous: AmbiguousContext::LowestClass,
                    grouped: GroupedNumeralQualification::ByWidth,
                },
            ),
            19
        );
    }

    #[test]
    fn handwritten_candidate_narrowing_matches_an_independent_table_oracle() {
        let frames = Frame::ALL;
        let modes = WritingMode::ALL;
        let mut previous = None;
        for listing in LISTINGS {
            let key = listing.key;
            if previous == Some(key) {
                continue;
            }
            previous = Some(key);
            assert_eq!(
                candidates(key, listings_for_candidate(key)).bits(),
                ref_candidates(key),
                "candidates for {key:?}"
            );
            let actual = listings_for_candidate(key)
                .iter()
                .map(|entry| (entry.key, entry.class, entry.remark))
                .collect::<Vec<_>>();
            let expected = ref_candidate_listings(key)
                .iter()
                .map(|entry| (entry.key, entry.class, entry.remark))
                .collect::<Vec<_>>();
            assert_eq!(actual, expected, "listings for {key:?}");
            for mode in modes {
                assert_eq!(
                    narrow_by_usage(ALL_CLASS_SET, listings_for_candidate(key), mode).bits(),
                    ref_narrow_by_usage(ALL_CLASSES, key, mode),
                    "usage for {key:?} {mode:?}"
                );
            }
            for frame in frames {
                assert_eq!(
                    narrow_by_frame(ALL_CLASS_SET, listings_for_candidate(key), frame).bits(),
                    ref_narrow_by_frame(ALL_CLASSES, key, frame),
                    "frame for {key:?} {frame:?}"
                );
            }

            let mut piece = String::new();
            piece.push(char::from_u32(key[0]).expect("generated scalar"));
            if let Some(second) = char::from_u32(key[1]).filter(|_| key[1] != 0) {
                piece.push(second);
            }
            for frame in frames {
                for mode in modes {
                    for ambiguous in AmbiguousContext::ALL {
                        for grouped in GroupedNumeralQualification::ALL {
                            let context = super::Classification {
                                frame,
                                role: None,
                                writing_mode: mode,
                                unlisted: UnlistedCodePoint::ByFrame,
                                ambiguous,
                                grouped,
                            };
                            assert_eq!(
                                class_of(&piece, context),
                                ref_class_of(&piece, context),
                                "class for {key:?} {frame:?} {mode:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn role_narrowing_and_unlisted_shapes_match_the_oracle() {
        assert_eq!(CONSTRUCT_CLASSES.bits(), REFERENCE_CONSTRUCT_CLASSES);
        let ideograph_key = [u32::from('𠀀'), 0];
        assert_eq!(
            candidates(ideograph_key, listings_for_candidate(ideograph_key)).bits(),
            ref_bit(IDEOGRAPH)
        );

        let synthetic = [u32::from('🦀'), 0];
        let ideograph_or_western = ref_bit(IDEOGRAPH) | ref_bit(27);
        assert_eq!(
            narrow_by_frame(
                ClassSet(ideograph_or_western),
                listings_for_candidate(synthetic),
                Frame::HalfEm
            )
            .bits(),
            ideograph_or_western,
            "half-em without a cl-24 candidate keeps an otherwise ambiguous mask"
        );

        let unknown_pair = [u32::from('（'), u32::from('x')];
        assert!(listings_for_candidate(unknown_pair).is_empty());

        let roles = [
            None,
            Some(ClusterRole::DecimalPoint),
            Some(ClusterRole::DigitGroupSeparator),
            Some(ClusterRole::SentenceMedial),
            Some(ClusterRole::SentenceTerminator),
            Some(ClusterRole::GroupedNumeral),
            Some(ClusterRole::UnitSymbol),
            Some(ClusterRole::QuantitySymbol),
            Some(ClusterRole::Formula),
            Some(ClusterRole::WarichuBracket),
        ];
        for character in ['（', '）', '.', '!', '1', 'A'] {
            for role in roles {
                for grouped in [false, true] {
                    assert_eq!(
                        narrow_by_role(ALL_CLASS_SET, role, character, grouped).bits(),
                        ref_narrow_by_role(ALL_CLASSES, role, character, grouped),
                        "role {role:?} for {character:?}"
                    );
                }
            }
        }
        for (piece, frame) in [
            ("", Frame::FullEm),
            ("🦀", Frame::FullEm),
            ("🦀", Frame::Proportional),
            ("abc", Frame::FullEm),
            ("abc", Frame::Proportional),
        ] {
            for unlisted in UnlistedCodePoint::ALL {
                let context = super::Classification {
                    frame,
                    role: None,
                    writing_mode: WritingMode::HorizontalTb,
                    unlisted,
                    ambiguous: AmbiguousContext::LowestClass,
                    grouped: GroupedNumeralQualification::ByWidth,
                };
                assert_eq!(class_of(piece, context), ref_class_of(piece, context));
            }
        }
    }

    #[test]
    fn unicode_range_searches_include_both_endpoints_only() {
        for range in IDEOGRAPH_RANGES {
            for code_point in [range.first, range.last] {
                let character = char::from_u32(code_point).expect("ideograph scalar");
                assert!(is_ideograph(character));
            }
            if let Some(character) = range
                .first
                .checked_sub(1)
                .and_then(char::from_u32)
                .filter(|character| !ref_is_ideograph(*character))
            {
                assert!(!is_ideograph(character));
            }
            if let Some(character) = range
                .last
                .checked_add(1)
                .and_then(char::from_u32)
                .filter(|character| !ref_is_ideograph(*character))
            {
                assert!(!is_ideograph(character));
            }
        }
        for range in SCRIPT_RANGES {
            for code_point in [range.first, range.last] {
                let character = char::from_u32(code_point).expect("script scalar");
                assert_eq!(script(character), Some(range.script));
            }
            if let Some(character) = range.first.checked_sub(1).and_then(char::from_u32) {
                let expected = SCRIPT_RANGES
                    .iter()
                    .find(|candidate| {
                        candidate.first <= u32::from(character)
                            && u32::from(character) <= candidate.last
                    })
                    .map(|candidate| candidate.script);
                assert_eq!(script(character), expected);
            }
            if let Some(character) = range.last.checked_add(1).and_then(char::from_u32) {
                let expected = SCRIPT_RANGES
                    .iter()
                    .find(|candidate| {
                        candidate.first <= u32::from(character)
                            && u32::from(character) <= candidate.last
                    })
                    .map(|candidate| candidate.script);
                assert_eq!(script(character), expected);
            }
        }
    }
}
