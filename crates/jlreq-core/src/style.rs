// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Fully typed choices at every place where JLReq 2020 permits alternatives.

/// The four convention levels in JLReq Appendix C.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum KinsokuLevel {
    /// Newspaper practice.
    VeryLoose,
    /// Magazine practice.
    Loose,
    /// General-publication default.
    Strict,
    /// The strictest general-publication practice.
    VeryStrict,
}

/// Which of Tables 3, 4, and 5 supplies reduction amounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ReductionTable {
    /// JLReq's adopted method.
    Table3,
    /// The alternative JLReq records from JIS X 4051.
    /// Section D.1 sets the initial space after a final middle dot to zero.
    /// Under B.2 note 5 only the dot contributes a quarter em after a comma.
    Table4,
    /// A further method seen in books.
    Table5,
}

/// Spacing from closing punctuation to the line end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LineEndPunctuation {
    /// Retain a half em.
    HalfEm,
    /// Set solid.
    Solid,
}

/// Spacing from a full stop or comma to the line end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LineEndFullStopComma {
    /// JLReq's preferred half-em reading.
    Preferred,
    /// The alternative JLReq records from JIS X 4051.
    Jis,
}

/// Paragraph-indent treatment when a line starts with an opening bracket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LineHeadOpeningBracket {
    /// One-em first-line indent and tentsuki continuation.
    Pattern1,
    /// One-and-a-half-em first line and half-em continuation.
    Pattern2,
    /// Half-em first line and tentsuki continuation.
    Pattern3,
}

/// Which neighboring Japanese characters ruby may overhang.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RubyOverhangKana {
    /// Hiragana and katakana according to JLReq's preferred reading.
    Kana,
    /// The narrower JIS reading recorded by JLReq.
    Jis,
    /// Any neighboring character, including kana and ideographs.
    Any,
    /// No kana or ideograph.
    None,
}

/// Whether ruby may overhang the paragraph indent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RubyOverhangIndent {
    /// Overhang is permitted.
    Permitted,
    /// Overhang is prohibited.
    Prohibited,
}

/// Single-base ruby alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RubyAlignment {
    /// Center the reading on the base.
    Nakatsuki,
    /// Align the reading at the top in vertical writing.
    /// Section 3.3.5 keeps the reading centered in horizontal writing.
    Katatsuki,
}

/// Distribution of a group-ruby reading no wider than its base.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GroupRubyDistribution {
    /// Use the balanced JIS distribution recorded by JLReq.
    Jis,
    /// Keep both ends flush and divide interior space.
    Flush,
}

/// Layout method for jukugo ruby.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum JukugoRubyLayout {
    /// Lay the compound out as a group when necessary.
    Group,
    /// Follow phonetic structure and Appendix F.
    Phonetic,
}

/// Treatment of an ideographic iteration mark at line head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum IterationMarkAtLineHead {
    /// Keep it away from line head through adjustment.
    Prohibited,
    /// Permit it at line head.
    Permitted,
    /// Replace it with the corresponding ideograph.
    Replaced,
}

/// Whether line-end punctuation may hang.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HangingPunctuation {
    /// Do not hang punctuation.
    None,
    /// Permit hanging punctuation.
    Hanging,
}

/// Breaking between grouped numerals and following Western text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GroupedNumeralBeforeWestern {
    /// The boundary is breakable.
    Breakable,
    /// The boundary is unbreakable.
    Unbreakable,
}

/// What "of different kinds" means among the six inseparable characters (cl-08).
///
/// §E.2 note 4 opens a third-order quarter em "between two consecutive inseparable characters (cl-08) which are of different kinds" and never defines 種類 over a set whose six members are visibly not alike: three unrelated punctuation marks, and three code points Appendix A's own Remarks column ties together as halves of one repeat mark.
///
/// The two answers differ at exactly six ordered pairs — those drawn from U+3033, U+3034 and U+3035 where the two are not the same code point.
/// The reading is published as [inseparable-character-kind](https://github.com/34dipity/jlreq/blob/main/docs/decisions/inseparable-character-kind.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InseparableKind {
    /// The vertical kana repeat marks are one kind, so no space opens between two of them.
    MarkFamily,
    /// Each code point is its own kind, so a space opens between any two that differ.
    Member,
}

/// Spacing around a sentence-medial dividing mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SentenceMedialDividingMark {
    /// Set solid.
    Solid,
    /// Add a quarter em on both sides.
    QuarterEm,
}

/// Expansion ceiling between Japanese and Latin text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum JapaneseLatinExpansionCeiling {
    /// Expand up to half an em.
    HalfEm,
    /// Expand up to one third of an em.
    ThirdEm,
    /// Do not expand this space.
    Rigid,
}

/// Ordering of expansion operations.
///
/// Observable at one coordinate, which is the one §3.8.4 step (d)'s own Note names: the space between two consecutive Western characters (cl-27).
/// Table 6 leaves that cell blank and §E.2 note 11 offers a fourth-order opportunity there instead, and the Note is what permits choosing — JIS X 4051 "depends on each layout processing system whether inter-character spacing should be added equally".
/// See `docs/decisions/western-character-fourth-order-expansion.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ExpansionOrder {
    /// Use the order JLReq records from JIS X 4051, whose Table 6 leaves the space between two Western characters closed.
    /// Every published profile answers this.
    Jis,
    /// Leave the order to the implementation, which takes §E.2 note 11's alternative: the space between two Western characters is a fourth-order expansion opportunity.
    Implementation,
}

/// Whole-paragraph objective when several layouts are legal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AdjustmentPreference {
    /// Prefer the smallest total adjustment.
    LeastAdjustment,
    /// Prefer even texture between lines.
    EvenTexture,
}

/// Where indivisible integer remainder units are assigned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Remainder {
    /// Assign from inline start.
    Leading,
    /// Assign from inline end.
    Trailing,
}

/// Classification of a code point absent from Appendix A.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum UnlistedCodePoint {
    /// Resolve from the caller's metrics frame.
    ByFrame,
    /// Treat it as an ideograph.
    Ideographic,
}

impl UnlistedCodePoint {
    test_unit_variants!(pub(crate) const ALL = [ByFrame, Ideographic]);
}

/// Resolution when context leaves more than one class possible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AmbiguousContext {
    /// Choose the lowest numbered class.
    LowestClass,
    /// Choose the highest numbered class.
    HighestClass,
}

impl AmbiguousContext {
    test_unit_variants!(pub(crate) const ALL = [LowestClass, HighestClass]);
}

/// Qualification of European numerals as grouped numerals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GroupedNumeralQualification {
    /// Resolve from shaped width.
    ByWidth,
    /// Resolve from the explicit document role.
    ByRole,
}

impl GroupedNumeralQualification {
    test_unit_variants!(pub(crate) const ALL = [ByWidth, ByRole]);
}

/// Mechanism used when relaxing the strictest kinsoku level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RelaxationMechanism {
    /// Reclassify the affected character as ideographic.
    Reclassify,
    /// Relax the prohibition matrix directly.
    Matrix,
}

impl KinsokuLevel {
    #[cfg(jlreq_lean_vectors)]
    test_unit_variants!(pub(crate) const ALL = [VeryLoose, Loose, Strict, VeryStrict]);

    const fn answer(self) -> &'static str {
        match self {
            Self::VeryLoose => "very-loose",
            Self::Loose => "loose",
            Self::Strict => "strict",
            Self::VeryStrict => "very-strict",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "very-loose" => Ok(Self::VeryLoose),
            "loose" => Ok(Self::Loose),
            "strict" => Ok(Self::Strict),
            "very-strict" => Ok(Self::VeryStrict),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl ReductionTable {
    const fn answer(self) -> &'static str {
        match self {
            Self::Table3 => "table-3",
            Self::Table4 => "table-4",
            Self::Table5 => "table-5",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "table-3" => Ok(Self::Table3),
            "table-4" => Ok(Self::Table4),
            "table-5" => Ok(Self::Table5),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl LineEndPunctuation {
    const fn answer(self) -> &'static str {
        match self {
            Self::HalfEm => "half-em",
            Self::Solid => "solid",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "half-em" => Ok(Self::HalfEm),
            "solid" => Ok(Self::Solid),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl LineEndFullStopComma {
    const fn answer(self) -> &'static str {
        match self {
            Self::Preferred => "preferred",
            Self::Jis => "jis",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "preferred" => Ok(Self::Preferred),
            "jis" => Ok(Self::Jis),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl LineHeadOpeningBracket {
    const fn answer(self) -> &'static str {
        match self {
            Self::Pattern1 => "pattern-1",
            Self::Pattern2 => "pattern-2",
            Self::Pattern3 => "pattern-3",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "pattern-1" => Ok(Self::Pattern1),
            "pattern-2" => Ok(Self::Pattern2),
            "pattern-3" => Ok(Self::Pattern3),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl RubyOverhangKana {
    const fn answer(self) -> &'static str {
        match self {
            Self::Kana => "kana",
            Self::Jis => "jis",
            Self::Any => "any",
            Self::None => "none",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "kana" => Ok(Self::Kana),
            "jis" => Ok(Self::Jis),
            "any" => Ok(Self::Any),
            "none" => Ok(Self::None),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl RubyOverhangIndent {
    const fn answer(self) -> &'static str {
        match self {
            Self::Permitted => "permitted",
            Self::Prohibited => "prohibited",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "permitted" => Ok(Self::Permitted),
            "prohibited" => Ok(Self::Prohibited),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl RubyAlignment {
    const fn answer(self) -> &'static str {
        match self {
            Self::Nakatsuki => "nakatsuki",
            Self::Katatsuki => "katatsuki",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "nakatsuki" => Ok(Self::Nakatsuki),
            "katatsuki" => Ok(Self::Katatsuki),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl GroupRubyDistribution {
    const fn answer(self) -> &'static str {
        match self {
            Self::Jis => "jis",
            Self::Flush => "flush",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "jis" => Ok(Self::Jis),
            "flush" => Ok(Self::Flush),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl JukugoRubyLayout {
    const fn answer(self) -> &'static str {
        match self {
            Self::Group => "group",
            Self::Phonetic => "phonetic",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "group" => Ok(Self::Group),
            "phonetic" => Ok(Self::Phonetic),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl IterationMarkAtLineHead {
    #[cfg(jlreq_lean_vectors)]
    test_unit_variants!(pub(crate) const ALL = [Prohibited, Permitted, Replaced]);

    const fn answer(self) -> &'static str {
        match self {
            Self::Prohibited => "prohibited",
            Self::Permitted => "permitted",
            Self::Replaced => "replaced",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "prohibited" => Ok(Self::Prohibited),
            "permitted" => Ok(Self::Permitted),
            "replaced" => Ok(Self::Replaced),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl HangingPunctuation {
    const fn answer(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Hanging => "hanging",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "none" => Ok(Self::None),
            "hanging" => Ok(Self::Hanging),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl GroupedNumeralBeforeWestern {
    const fn answer(self) -> &'static str {
        match self {
            Self::Breakable => "breakable",
            Self::Unbreakable => "unbreakable",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "breakable" => Ok(Self::Breakable),
            "unbreakable" => Ok(Self::Unbreakable),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl SentenceMedialDividingMark {
    const fn answer(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::QuarterEm => "quarter-em",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "solid" => Ok(Self::Solid),
            "quarter-em" => Ok(Self::QuarterEm),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl JapaneseLatinExpansionCeiling {
    const fn answer(self) -> &'static str {
        match self {
            Self::HalfEm => "half-em",
            Self::ThirdEm => "third-em",
            Self::Rigid => "rigid",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "half-em" => Ok(Self::HalfEm),
            "third-em" => Ok(Self::ThirdEm),
            "rigid" => Ok(Self::Rigid),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl InseparableKind {
    #[cfg(jlreq_lean_vectors)]
    test_unit_variants!(pub(crate) const ALL = [Member, MarkFamily]);

    const fn answer(self) -> &'static str {
        match self {
            Self::MarkFamily => "mark-family",
            Self::Member => "member",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "mark-family" => Ok(Self::MarkFamily),
            "member" => Ok(Self::Member),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl ExpansionOrder {
    #[cfg(jlreq_lean_vectors)]
    test_unit_variants!(pub(crate) const ALL = [Jis, Implementation]);

    const fn answer(self) -> &'static str {
        match self {
            Self::Jis => "jis",
            Self::Implementation => "implementation",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "jis" => Ok(Self::Jis),
            "implementation" => Ok(Self::Implementation),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl AdjustmentPreference {
    const fn answer(self) -> &'static str {
        match self {
            Self::LeastAdjustment => "least-adjustment",
            Self::EvenTexture => "even-texture",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "least-adjustment" => Ok(Self::LeastAdjustment),
            "even-texture" => Ok(Self::EvenTexture),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl Remainder {
    const fn answer(self) -> &'static str {
        match self {
            Self::Leading => "leading",
            Self::Trailing => "trailing",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "leading" => Ok(Self::Leading),
            "trailing" => Ok(Self::Trailing),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl UnlistedCodePoint {
    const fn answer(self) -> &'static str {
        match self {
            Self::ByFrame => "by-frame",
            Self::Ideographic => "ideographic",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "by-frame" => Ok(Self::ByFrame),
            "ideographic" => Ok(Self::Ideographic),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl AmbiguousContext {
    const fn answer(self) -> &'static str {
        match self {
            Self::LowestClass => "lowest-class",
            Self::HighestClass => "highest-class",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "lowest-class" => Ok(Self::LowestClass),
            "highest-class" => Ok(Self::HighestClass),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl GroupedNumeralQualification {
    const fn answer(self) -> &'static str {
        match self {
            Self::ByWidth => "by-width",
            Self::ByRole => "by-role",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "by-width" => Ok(Self::ByWidth),
            "by-role" => Ok(Self::ByRole),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

impl RelaxationMechanism {
    test_unit_variants!(pub(crate) const ALL = [Reclassify, Matrix]);

    const fn answer(self) -> &'static str {
        match self {
            Self::Reclassify => "reclassify",
            Self::Matrix => "matrix",
        }
    }

    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "reclassify" => Ok(Self::Reclassify),
            "matrix" => Ok(Self::Matrix),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}

/// A complete, internally consistent selection of JLReq 2020 alternatives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Style {
    pub(crate) kinsoku_level: KinsokuLevel,
    pub(crate) reduction_table: ReductionTable,
    pub(crate) line_end_punctuation: LineEndPunctuation,
    pub(crate) line_end_full_stop_comma: LineEndFullStopComma,
    pub(crate) line_head_opening_bracket: LineHeadOpeningBracket,
    pub(crate) ruby_overhang_kana: RubyOverhangKana,
    pub(crate) ruby_overhang_indent: RubyOverhangIndent,
    pub(crate) ruby_alignment: RubyAlignment,
    pub(crate) group_ruby_distribution: GroupRubyDistribution,
    pub(crate) jukugo_ruby_layout: JukugoRubyLayout,
    pub(crate) iteration_mark_at_line_head: IterationMarkAtLineHead,
    pub(crate) hanging_punctuation: HangingPunctuation,
    pub(crate) grouped_numeral_before_western: GroupedNumeralBeforeWestern,
    pub(crate) sentence_medial_dividing_mark: SentenceMedialDividingMark,
    pub(crate) inseparable_kind: InseparableKind,
    pub(crate) japanese_latin_expansion_ceiling: JapaneseLatinExpansionCeiling,
    pub(crate) expansion_order: ExpansionOrder,
    pub(crate) adjustment_preference: AdjustmentPreference,
    pub(crate) remainder: Remainder,
    pub(crate) unlisted_code_point: UnlistedCodePoint,
    pub(crate) ambiguous_context: AmbiguousContext,
    pub(crate) grouped_numeral_qualification: GroupedNumeralQualification,
    pub(crate) relaxation_mechanism: RelaxationMechanism,
}

impl Style {
    const JLREQ_2020: Self = Self {
        kinsoku_level: KinsokuLevel::Strict,
        reduction_table: ReductionTable::Table3,
        line_end_punctuation: LineEndPunctuation::HalfEm,
        line_end_full_stop_comma: LineEndFullStopComma::Preferred,
        line_head_opening_bracket: LineHeadOpeningBracket::Pattern1,
        ruby_overhang_kana: RubyOverhangKana::Kana,
        ruby_overhang_indent: RubyOverhangIndent::Permitted,
        ruby_alignment: RubyAlignment::Nakatsuki,
        group_ruby_distribution: GroupRubyDistribution::Jis,
        jukugo_ruby_layout: JukugoRubyLayout::Group,
        iteration_mark_at_line_head: IterationMarkAtLineHead::Prohibited,
        hanging_punctuation: HangingPunctuation::None,
        grouped_numeral_before_western: GroupedNumeralBeforeWestern::Breakable,
        sentence_medial_dividing_mark: SentenceMedialDividingMark::Solid,
        inseparable_kind: InseparableKind::MarkFamily,
        japanese_latin_expansion_ceiling: JapaneseLatinExpansionCeiling::HalfEm,
        expansion_order: ExpansionOrder::Jis,
        adjustment_preference: AdjustmentPreference::LeastAdjustment,
        remainder: Remainder::Leading,
        unlisted_code_point: UnlistedCodePoint::ByFrame,
        ambiguous_context: AmbiguousContext::LowestClass,
        grouped_numeral_qualification: GroupedNumeralQualification::ByWidth,
        relaxation_mechanism: RelaxationMechanism::Reclassify,
    };

    /// JLReq's preferred or first-stated 2020 readings.
    #[must_use]
    pub const fn jlreq_2020() -> Self {
        Self::JLREQ_2020
    }

    /// The dated book profile: Table 5, pattern 3, and hanging punctuation.
    #[must_use]
    pub const fn book_2020() -> Self {
        Self {
            reduction_table: ReductionTable::Table5,
            line_head_opening_bracket: LineHeadOpeningBracket::Pattern3,
            hanging_punctuation: HangingPunctuation::Hanging,
            ..Self::JLREQ_2020
        }
    }

    /// The dated magazine profile, using loose kinsoku.
    #[must_use]
    pub const fn magazine_2020() -> Self {
        Self {
            kinsoku_level: KinsokuLevel::Loose,
            ..Self::JLREQ_2020
        }
    }

    /// The dated newspaper profile, using very loose kinsoku.
    #[must_use]
    pub const fn newspaper_2020() -> Self {
        Self {
            kinsoku_level: KinsokuLevel::VeryLoose,
            ..Self::JLREQ_2020
        }
    }

    /// JLReq's record of JIS alternatives, not a claim of full JIS X 4051 conformance.
    #[must_use]
    pub const fn jis_reading_2020() -> Self {
        Self {
            reduction_table: ReductionTable::Table4,
            line_end_punctuation: LineEndPunctuation::Solid,
            line_end_full_stop_comma: LineEndFullStopComma::Jis,
            ruby_overhang_kana: RubyOverhangKana::Jis,
            ..Self::JLREQ_2020
        }
    }

    /// How many policy questions `spec/derived/questions.tsv` inventories.
    ///
    /// One per place JLReq permits more than one answer.
    /// The count is a fact of the vendored snapshot rather than of this crate, and `xtask api` holds it against the generated inventory.
    pub const QUESTIONS: usize = 23;

    /// Every policy question this style answers, with the answer it selects.
    ///
    /// The names are `spec/derived/questions.tsv`'s own — the ones the conformance protocol carries in a request's `style` object and the ones `docs/decisions/` cite — so a style can be written down, handed to another implementation and read back without a second vocabulary for the same facts.
    /// [`StyleBuilder::answer`] is the inverse, and `xtask api` holds both tables against the generated inventory in both directions.
    #[must_use]
    pub const fn answers(&self) -> [(&'static str, &'static str); Self::QUESTIONS] {
        [
            ("kinsoku.level", self.kinsoku_level.answer()),
            ("adjustment.reduction_table", self.reduction_table.answer()),
            (
                "spacing.line_end_punctuation",
                self.line_end_punctuation.answer(),
            ),
            (
                "spacing.line_end_full_stop_comma",
                self.line_end_full_stop_comma.answer(),
            ),
            (
                "spacing.line_head_opening_bracket",
                self.line_head_opening_bracket.answer(),
            ),
            ("ruby.overhang_kana", self.ruby_overhang_kana.answer()),
            ("ruby.overhang_indent", self.ruby_overhang_indent.answer()),
            ("ruby.alignment", self.ruby_alignment.answer()),
            (
                "ruby.group_distribution",
                self.group_ruby_distribution.answer(),
            ),
            ("ruby.jukugo_layout", self.jukugo_ruby_layout.answer()),
            (
                "kinsoku.iteration_mark_at_line_head",
                self.iteration_mark_at_line_head.answer(),
            ),
            (
                "adjustment.hanging_punctuation",
                self.hanging_punctuation.answer(),
            ),
            (
                "kinsoku.grouped_numeral_before_western",
                self.grouped_numeral_before_western.answer(),
            ),
            (
                "spacing.sentence_medial_dividing_mark",
                self.sentence_medial_dividing_mark.answer(),
            ),
            (
                "adjustment.japanese_latin_expansion_ceiling",
                self.japanese_latin_expansion_ceiling.answer(),
            ),
            ("spacing.inseparable_kind", self.inseparable_kind.answer()),
            ("adjustment.expansion_order", self.expansion_order.answer()),
            ("adjustment.preference", self.adjustment_preference.answer()),
            ("adjustment.remainder", self.remainder.answer()),
            (
                "classification.unlisted_code_point",
                self.unlisted_code_point.answer(),
            ),
            (
                "classification.ambiguous_context",
                self.ambiguous_context.answer(),
            ),
            (
                "classification.grouped_numeral_qualification",
                self.grouped_numeral_qualification.answer(),
            ),
            (
                "kinsoku.relaxation_mechanism",
                self.relaxation_mechanism.answer(),
            ),
        ]
    }

    /// Begin with the JLReq 2020 profile and override typed choices.
    #[must_use]
    pub const fn builder() -> StyleBuilder {
        StyleBuilder {
            style: Self::JLREQ_2020,
        }
    }

    /// Begin with this complete style and override typed choices.
    #[must_use]
    pub const fn to_builder(self) -> StyleBuilder {
        StyleBuilder { style: self }
    }

    /// The selected kinsoku level.
    #[must_use]
    pub const fn kinsoku_level(self) -> KinsokuLevel {
        self.kinsoku_level
    }

    /// The selected reduction table.
    #[must_use]
    pub const fn reduction_table(self) -> ReductionTable {
        self.reduction_table
    }

    /// The selected closing-punctuation line-end spacing.
    #[must_use]
    pub const fn line_end_punctuation(self) -> LineEndPunctuation {
        self.line_end_punctuation
    }

    /// The selected full-stop/comma line-end spacing.
    #[must_use]
    pub const fn line_end_full_stop_comma(self) -> LineEndFullStopComma {
        self.line_end_full_stop_comma
    }

    /// The selected opening-bracket line-head pattern.
    #[must_use]
    pub const fn line_head_opening_bracket(self) -> LineHeadOpeningBracket {
        self.line_head_opening_bracket
    }

    /// The selected ruby-overhang neighbor set.
    #[must_use]
    pub const fn ruby_overhang_kana(self) -> RubyOverhangKana {
        self.ruby_overhang_kana
    }

    /// Whether ruby can overhang the indent.
    #[must_use]
    pub const fn ruby_overhang_indent(self) -> RubyOverhangIndent {
        self.ruby_overhang_indent
    }

    /// The selected mono-ruby alignment.
    #[must_use]
    pub const fn ruby_alignment(self) -> RubyAlignment {
        self.ruby_alignment
    }

    /// The selected group-ruby distribution.
    #[must_use]
    pub const fn group_ruby_distribution(self) -> GroupRubyDistribution {
        self.group_ruby_distribution
    }

    /// The selected jukugo-ruby layout.
    #[must_use]
    pub const fn jukugo_ruby_layout(self) -> JukugoRubyLayout {
        self.jukugo_ruby_layout
    }

    /// The selected line-head iteration-mark treatment.
    #[must_use]
    pub const fn iteration_mark_at_line_head(self) -> IterationMarkAtLineHead {
        self.iteration_mark_at_line_head
    }

    /// The selected hanging-punctuation policy.
    #[must_use]
    pub const fn hanging_punctuation(self) -> HangingPunctuation {
        self.hanging_punctuation
    }

    /// The selected grouped-numeral/Western break rule.
    #[must_use]
    pub const fn grouped_numeral_before_western(self) -> GroupedNumeralBeforeWestern {
        self.grouped_numeral_before_western
    }

    /// The selected spacing around sentence-medial dividing marks.
    #[must_use]
    pub const fn sentence_medial_dividing_mark(self) -> SentenceMedialDividingMark {
        self.sentence_medial_dividing_mark
    }

    /// The typed inseparable-character-kind choice.
    #[must_use]
    pub const fn inseparable_kind(self) -> InseparableKind {
        self.inseparable_kind
    }

    /// The selected Japanese/Latin expansion ceiling.
    #[must_use]
    pub const fn japanese_latin_expansion_ceiling(self) -> JapaneseLatinExpansionCeiling {
        self.japanese_latin_expansion_ceiling
    }

    /// The selected expansion order.
    #[must_use]
    pub const fn expansion_order(self) -> ExpansionOrder {
        self.expansion_order
    }

    /// The selected paragraph objective.
    #[must_use]
    pub const fn adjustment_preference(self) -> AdjustmentPreference {
        self.adjustment_preference
    }

    /// The selected integer-remainder direction.
    #[must_use]
    pub const fn remainder(self) -> Remainder {
        self.remainder
    }

    /// The selected unlisted-code-point classification.
    #[must_use]
    pub const fn unlisted_code_point(self) -> UnlistedCodePoint {
        self.unlisted_code_point
    }

    /// The selected ambiguous-context resolution.
    #[must_use]
    pub const fn ambiguous_context(self) -> AmbiguousContext {
        self.ambiguous_context
    }

    /// The selected grouped-numeral qualification.
    #[must_use]
    pub const fn grouped_numeral_qualification(self) -> GroupedNumeralQualification {
        self.grouped_numeral_qualification
    }

    /// The selected kinsoku relaxation mechanism.
    #[must_use]
    pub const fn relaxation_mechanism(self) -> RelaxationMechanism {
        self.relaxation_mechanism
    }
}

impl Default for Style {
    fn default() -> Self {
        Self::jlreq_2020()
    }
}

/// A builder that validates cross-choice exclusions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StyleBuilder {
    style: Style,
}

impl StyleBuilder {
    /// Set the typed kinsoku-level choice.
    #[must_use]
    pub const fn kinsoku_level(mut self, value: KinsokuLevel) -> Self {
        self.style.kinsoku_level = value;
        self
    }

    /// Set the typed reduction-table choice.
    #[must_use]
    pub const fn reduction_table(mut self, value: ReductionTable) -> Self {
        self.style.reduction_table = value;
        self
    }

    /// Set the typed line-end punctuation choice.
    #[must_use]
    pub const fn line_end_punctuation(mut self, value: LineEndPunctuation) -> Self {
        self.style.line_end_punctuation = value;
        self
    }

    /// Set the typed full-stop/comma line-end choice.
    #[must_use]
    pub const fn line_end_full_stop_comma(mut self, value: LineEndFullStopComma) -> Self {
        self.style.line_end_full_stop_comma = value;
        self
    }

    /// Set the typed opening-bracket line-head choice.
    #[must_use]
    pub const fn line_head_opening_bracket(mut self, value: LineHeadOpeningBracket) -> Self {
        self.style.line_head_opening_bracket = value;
        self
    }

    /// Set the typed ruby-overhang neighbor choice.
    #[must_use]
    pub const fn ruby_overhang_kana(mut self, value: RubyOverhangKana) -> Self {
        self.style.ruby_overhang_kana = value;
        self
    }

    /// Set the typed ruby-overhang indent choice.
    #[must_use]
    pub const fn ruby_overhang_indent(mut self, value: RubyOverhangIndent) -> Self {
        self.style.ruby_overhang_indent = value;
        self
    }

    /// Set the typed mono-ruby alignment choice.
    #[must_use]
    pub const fn ruby_alignment(mut self, value: RubyAlignment) -> Self {
        self.style.ruby_alignment = value;
        self
    }

    /// Set the typed group-ruby distribution choice.
    #[must_use]
    pub const fn group_ruby_distribution(mut self, value: GroupRubyDistribution) -> Self {
        self.style.group_ruby_distribution = value;
        self
    }

    /// Set the typed jukugo-ruby layout choice.
    #[must_use]
    pub const fn jukugo_ruby_layout(mut self, value: JukugoRubyLayout) -> Self {
        self.style.jukugo_ruby_layout = value;
        self
    }

    /// Set the typed line-head iteration-mark choice.
    #[must_use]
    pub const fn iteration_mark_at_line_head(mut self, value: IterationMarkAtLineHead) -> Self {
        self.style.iteration_mark_at_line_head = value;
        self
    }

    /// Set the typed hanging-punctuation choice.
    #[must_use]
    pub const fn hanging_punctuation(mut self, value: HangingPunctuation) -> Self {
        self.style.hanging_punctuation = value;
        self
    }

    /// Set the typed grouped-numeral/Western boundary choice.
    #[must_use]
    pub const fn grouped_numeral_before_western(
        mut self,
        value: GroupedNumeralBeforeWestern,
    ) -> Self {
        self.style.grouped_numeral_before_western = value;
        self
    }

    /// Set the typed sentence-medial dividing-mark choice.
    #[must_use]
    pub const fn sentence_medial_dividing_mark(
        mut self,
        value: SentenceMedialDividingMark,
    ) -> Self {
        self.style.sentence_medial_dividing_mark = value;
        self
    }

    /// Set the typed inseparable-character-kind choice.
    #[must_use]
    pub const fn inseparable_kind(mut self, value: InseparableKind) -> Self {
        self.style.inseparable_kind = value;
        self
    }

    /// Set the typed Japanese/Latin expansion-ceiling choice.
    #[must_use]
    pub const fn japanese_latin_expansion_ceiling(
        mut self,
        value: JapaneseLatinExpansionCeiling,
    ) -> Self {
        self.style.japanese_latin_expansion_ceiling = value;
        self
    }

    /// Set the typed expansion-order choice.
    #[must_use]
    pub const fn expansion_order(mut self, value: ExpansionOrder) -> Self {
        self.style.expansion_order = value;
        self
    }

    /// Set the typed paragraph-objective choice.
    #[must_use]
    pub const fn adjustment_preference(mut self, value: AdjustmentPreference) -> Self {
        self.style.adjustment_preference = value;
        self
    }

    /// Set the typed integer-remainder choice.
    #[must_use]
    pub const fn remainder(mut self, value: Remainder) -> Self {
        self.style.remainder = value;
        self
    }

    /// Set the typed unlisted-code-point choice.
    #[must_use]
    pub const fn unlisted_code_point(mut self, value: UnlistedCodePoint) -> Self {
        self.style.unlisted_code_point = value;
        self
    }

    /// Set the typed ambiguous-context choice.
    #[must_use]
    pub const fn ambiguous_context(mut self, value: AmbiguousContext) -> Self {
        self.style.ambiguous_context = value;
        self
    }

    /// Set the typed grouped-numeral qualification choice.
    #[must_use]
    pub const fn grouped_numeral_qualification(
        mut self,
        value: GroupedNumeralQualification,
    ) -> Self {
        self.style.grouped_numeral_qualification = value;
        self
    }

    /// Set the typed kinsoku-relaxation choice.
    #[must_use]
    pub const fn relaxation_mechanism(mut self, value: RelaxationMechanism) -> Self {
        self.style.relaxation_mechanism = value;
        self
    }
    /// Set one answer by the published name of its question.
    ///
    /// The inverse of [`Style::answers`], and the reason a style survives being written to a file: the names are `spec/derived/questions.tsv`'s own, so a round trip through text is a round trip through the specification's own vocabulary rather than through this crate's field names.
    ///
    /// # Errors
    ///
    /// `style.unknown-question` when no question has that name, and `style.unknown-answer` when the question has no such answer.
    /// A combination two answers exclude is still reported by [`StyleBuilder::build`].
    pub fn answer(mut self, question: &str, answer: &str) -> Result<Self, StyleError> {
        match question {
            "kinsoku.level" => {
                self.style.kinsoku_level = KinsokuLevel::parse_answer(answer)?;
            },
            "adjustment.reduction_table" => {
                self.style.reduction_table = ReductionTable::parse_answer(answer)?;
            },
            "spacing.line_end_punctuation" => {
                self.style.line_end_punctuation = LineEndPunctuation::parse_answer(answer)?;
            },
            "spacing.line_end_full_stop_comma" => {
                self.style.line_end_full_stop_comma = LineEndFullStopComma::parse_answer(answer)?;
            },
            "spacing.line_head_opening_bracket" => {
                self.style.line_head_opening_bracket =
                    LineHeadOpeningBracket::parse_answer(answer)?;
            },
            "ruby.overhang_kana" => {
                self.style.ruby_overhang_kana = RubyOverhangKana::parse_answer(answer)?;
            },
            "ruby.overhang_indent" => {
                self.style.ruby_overhang_indent = RubyOverhangIndent::parse_answer(answer)?;
            },
            "ruby.alignment" => {
                self.style.ruby_alignment = RubyAlignment::parse_answer(answer)?;
            },
            "ruby.group_distribution" => {
                self.style.group_ruby_distribution = GroupRubyDistribution::parse_answer(answer)?;
            },
            "ruby.jukugo_layout" => {
                self.style.jukugo_ruby_layout = JukugoRubyLayout::parse_answer(answer)?;
            },
            "kinsoku.iteration_mark_at_line_head" => {
                self.style.iteration_mark_at_line_head =
                    IterationMarkAtLineHead::parse_answer(answer)?;
            },
            "adjustment.hanging_punctuation" => {
                self.style.hanging_punctuation = HangingPunctuation::parse_answer(answer)?;
            },
            "kinsoku.grouped_numeral_before_western" => {
                self.style.grouped_numeral_before_western =
                    GroupedNumeralBeforeWestern::parse_answer(answer)?;
            },
            "spacing.sentence_medial_dividing_mark" => {
                self.style.sentence_medial_dividing_mark =
                    SentenceMedialDividingMark::parse_answer(answer)?;
            },
            "adjustment.japanese_latin_expansion_ceiling" => {
                self.style.japanese_latin_expansion_ceiling =
                    JapaneseLatinExpansionCeiling::parse_answer(answer)?;
            },
            "spacing.inseparable_kind" => {
                self.style.inseparable_kind = InseparableKind::parse_answer(answer)?;
            },
            "adjustment.expansion_order" => {
                self.style.expansion_order = ExpansionOrder::parse_answer(answer)?;
            },
            "adjustment.preference" => {
                self.style.adjustment_preference = AdjustmentPreference::parse_answer(answer)?;
            },
            "adjustment.remainder" => {
                self.style.remainder = Remainder::parse_answer(answer)?;
            },
            "classification.unlisted_code_point" => {
                self.style.unlisted_code_point = UnlistedCodePoint::parse_answer(answer)?;
            },
            "classification.ambiguous_context" => {
                self.style.ambiguous_context = AmbiguousContext::parse_answer(answer)?;
            },
            "classification.grouped_numeral_qualification" => {
                self.style.grouped_numeral_qualification =
                    GroupedNumeralQualification::parse_answer(answer)?;
            },
            "kinsoku.relaxation_mechanism" => {
                self.style.relaxation_mechanism = RelaxationMechanism::parse_answer(answer)?;
            },
            _ => return Err(StyleError::UNKNOWN_QUESTION),
        }
        Ok(self)
    }

    /// Validate exclusions and return an immutable style.
    ///
    /// # Errors
    ///
    /// Very-strict kinsoku excludes two otherwise valid answers.
    /// `style.very-strict-grouped-numeral` reports a breakable grouped-numeral boundary.
    /// `style.very-strict-relaxation` reports the reclassify relaxation.
    pub fn build(self) -> Result<Style, StyleError> {
        if self.style.kinsoku_level == KinsokuLevel::VeryStrict
            && self.style.grouped_numeral_before_western == GroupedNumeralBeforeWestern::Breakable
        {
            return Err(StyleError {
                code: "style.very-strict-grouped-numeral",
                message: "very-strict kinsoku excludes a breakable grouped-numeral boundary",
            });
        }
        if self.style.kinsoku_level == KinsokuLevel::VeryStrict
            && self.style.relaxation_mechanism == RelaxationMechanism::Reclassify
        {
            return Err(StyleError {
                code: "style.very-strict-relaxation",
                message: "very-strict kinsoku excludes the reclassification relaxation",
            });
        }
        Ok(self.style)
    }
}

/// A contradictory combination of otherwise valid typed choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StyleError {
    code: &'static str,
    message: &'static str,
}

impl StyleError {
    /// No question has that published name.
    const UNKNOWN_QUESTION: Self = Self {
        code: "style.unknown-question",
        message: "no policy question has that published name",
    };

    /// The question has no answer by that published name.
    const UNKNOWN_ANSWER: Self = Self {
        code: "style.unknown-answer",
        message: "that policy question has no answer by that published name",
    };

    /// A stable, language-independent conflict code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        self.code
    }

    /// A human-readable explanation of the conflict.
    #[must_use]
    pub const fn message(self) -> &'static str {
        self.message
    }
}

impl core::fmt::Display for StyleError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.message)
    }
}

impl core::error::Error for StyleError {}

#[cfg(test)]
mod tests {
    mod product;

    use super::{
        HangingPunctuation, KinsokuLevel, LineEndFullStopComma, LineEndPunctuation,
        LineHeadOpeningBracket, ReductionTable, RubyOverhangKana, Style,
    };
    /// Every question and every answer `spec/derived/questions.tsv` permits.
    ///
    /// Written out rather than derived: a test that read the same table the code reads would agree with it by construction.
    /// `xtask api` holds the two tables above to that file in both directions, and this list is the third reading — if an answer here is not one `StyleBuilder::answer` accepts, the loop below says which.
    const EVERY_ANSWER: [(&str, &[&str]); Style::QUESTIONS] = [
        (
            "kinsoku.level",
            &["very-loose", "loose", "strict", "very-strict"],
        ),
        (
            "adjustment.reduction_table",
            &["table-3", "table-4", "table-5"],
        ),
        ("spacing.line_end_punctuation", &["half-em", "solid"]),
        ("spacing.line_end_full_stop_comma", &["preferred", "jis"]),
        (
            "spacing.line_head_opening_bracket",
            &["pattern-1", "pattern-2", "pattern-3"],
        ),
        ("ruby.overhang_kana", &["kana", "jis", "any", "none"]),
        ("ruby.overhang_indent", &["permitted", "prohibited"]),
        ("ruby.alignment", &["nakatsuki", "katatsuki"]),
        ("ruby.group_distribution", &["jis", "flush"]),
        ("ruby.jukugo_layout", &["group", "phonetic"]),
        (
            "kinsoku.iteration_mark_at_line_head",
            &["prohibited", "permitted", "replaced"],
        ),
        ("adjustment.hanging_punctuation", &["none", "hanging"]),
        (
            "kinsoku.grouped_numeral_before_western",
            &["breakable", "unbreakable"],
        ),
        (
            "spacing.sentence_medial_dividing_mark",
            &["solid", "quarter-em"],
        ),
        (
            "adjustment.japanese_latin_expansion_ceiling",
            &["half-em", "third-em", "rigid"],
        ),
        ("spacing.inseparable_kind", &["mark-family", "member"]),
        ("adjustment.expansion_order", &["jis", "implementation"]),
        (
            "adjustment.preference",
            &["least-adjustment", "even-texture"],
        ),
        ("adjustment.remainder", &["leading", "trailing"]),
        (
            "classification.unlisted_code_point",
            &["by-frame", "ideographic"],
        ),
        (
            "classification.ambiguous_context",
            &["lowest-class", "highest-class"],
        ),
        (
            "classification.grouped_numeral_qualification",
            &["by-width", "by-role"],
        ),
        ("kinsoku.relaxation_mechanism", &["reclassify", "matrix"]),
    ];

    /// Every answer is an answer, and each one changes the style it is set on.
    ///
    /// `Style::answers` and `StyleBuilder::answer` are one table read two ways, and the round trip over the five presets exercises only the arms those presets select — so every other arm of the reader could be deleted with nothing to say.
    /// Mutation testing said exactly that about twenty-one of them.
    /// This walks the whole table.
    #[test]
    fn every_permitted_answer_is_accepted_and_reported_back() {
        for (question, answers) in EVERY_ANSWER {
            for answer in answers {
                let built = Style::builder()
                    .answer(question, answer)
                    .unwrap_or_else(|error| {
                        panic!("{question}={answer} is not accepted: {}", error.code())
                    });

                let reported = built.style.answers();
                let found = reported
                    .iter()
                    .find(|(name, _)| *name == question)
                    .map(|(_, held)| *held);
                assert_eq!(
                    found,
                    Some(*answer),
                    "{question} was set to {answer} and reports {found:?}"
                );
            }
        }
    }

    #[test]
    fn every_question_rejects_an_unknown_answer() {
        let unknown = "quite-loose";
        for (question, permitted) in EVERY_ANSWER {
            assert!(
                !permitted.contains(&unknown),
                "{question} permits {unknown}"
            );
            let Err(error) = Style::builder().answer(question, unknown) else {
                panic!("{question} accepted {unknown}");
            };
            assert_eq!(error.code(), "style.unknown-answer", "{question}");
        }
    }

    /// The whole table is one table: every question is named once and no answer is shared between two questions in a way that would let the reader take the wrong arm.
    #[test]
    fn the_answer_table_names_every_question_exactly_once() {
        assert_eq!(EVERY_ANSWER.len(), Style::QUESTIONS);
        let published = Style::default().answers();
        for (question, answers) in EVERY_ANSWER {
            assert!(
                published.iter().any(|(name, _)| *name == question),
                "`Style::answers` does not report {question}"
            );
            assert!(
                answers.len() >= 2,
                "{question} permits {} answer(s); a question with one answer is not a question",
                answers.len()
            );
        }
        for (question, _) in published {
            assert!(
                EVERY_ANSWER.iter().any(|(name, _)| *name == question),
                "`Style::answers` reports {question}, which this table does not list"
            );
        }
    }

    use alloc::format;

    #[test]
    fn dated_profiles_override_every_documented_field() {
        let book = Style::book_2020();
        assert_eq!(book.reduction_table(), ReductionTable::Table5);
        assert_eq!(
            book.line_head_opening_bracket(),
            LineHeadOpeningBracket::Pattern3
        );
        assert_eq!(book.hanging_punctuation(), HangingPunctuation::Hanging);

        let jis = Style::jis_reading_2020();
        assert_eq!(jis.reduction_table(), ReductionTable::Table4);
        assert_eq!(jis.line_end_punctuation(), LineEndPunctuation::Solid);
        assert_eq!(jis.line_end_full_stop_comma(), LineEndFullStopComma::Jis);
        assert_eq!(jis.ruby_overhang_kana(), RubyOverhangKana::Jis);
    }

    #[test]
    fn style_error_exposes_and_displays_its_message() {
        let error = Style::builder()
            .kinsoku_level(KinsokuLevel::VeryStrict)
            .build()
            .expect_err("very strict conflicts with the default breakable numeral policy");
        assert_eq!(error.code(), "style.very-strict-grouped-numeral");
        assert_eq!(
            error.message(),
            "very-strict kinsoku excludes a breakable grouped-numeral boundary"
        );
        assert_eq!(
            format!("{error}"),
            "very-strict kinsoku excludes a breakable grouped-numeral boundary"
        );
    }
}
