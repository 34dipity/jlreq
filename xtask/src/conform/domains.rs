// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Match one distinguishing observation per rule to its passage and tested input.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};

use super::{Case, Json, Suite, is_skippable, read_if_present};

const FILE: &str = "docs/design/rule-domains.tsv";
const MEASUREMENTS: &str = "crates/jlreq-conformance/tests/products/measurements.tsv";
const COLUMNS: &str = "rule\tproduct\tcase\tmeasure\tfield\thorizontal-minus\thorizontal\thorizontal-plus\tvertical-minus\tvertical\tvertical-plus";
const HEADER: &str = "rule\tline\tproduct\tcase\twhen\tobserve\tbefore\tanchor\ten\tja";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Product {
    Adjustment,
    Breaks,
    Classification,
    Constructs,
    Expansion,
    Orientation,
    Paragraph,
    Ruby,
    Search,
    Sentence,
    Spacing,
    Tab,
}

impl Product {
    fn requirement(rule: &str) -> Option<(Self, &'static str)> {
        Some(match rule {
            "3.1.2" | "3.1.4" | "3.2.6" => (Self::Spacing, "source"),
            "3.1.3" => (Self::Spacing, "clusters/0/role"),
            "3.1.5" => (Self::Spacing, "style/spacing.line_head_opening_bracket"),
            "3.1.6" => (Self::Sentence, "line_extent"),
            "3.1.7" | "3.1.10" => (Self::Breaks, "breaks/0/offset"),
            "3.1.8" => (Self::Breaks, "clusters/1/role"),
            "3.1.9" => (Self::Adjustment, "line_extent"),
            "3.1.11" => (Self::Ruby, "alignment"),
            "3.1.12" => (Self::Adjustment, "style/adjustment.reduction_table"),
            "3.2.2" => (Self::Spacing, "frame"),
            "3.2.3" => (Self::Orientation, "writing_mode"),
            "3.2.4" => (Self::Orientation, "source"),
            "3.2.5" => (Self::Orientation, "constructs/0/kind"),
            "3.3.1" | "3.3.7" => (Self::Ruby, "constructs/0/ruby_kind"),
            "3.3.4" => (Self::Ruby, "writing_mode"),
            "3.3.5" => (Self::Ruby, "style/ruby.alignment"),
            "3.3.6" => (Self::Ruby, "style/ruby.group_distribution"),
            "3.3.8" => (Self::Ruby, "source"),
            "3.3.9" => (Self::Ruby, "constructs/0/mark"),
            "3.4.1" | "3.7.2" => (Self::Constructs, "constructs/0/kind"),
            "3.4.2" => (Self::Constructs, "style/kinsoku.level"),
            "3.4.3" => (Self::Constructs, "line_extent"),
            "3.5.1" | "3.5.2" => (Self::Paragraph, "first_line_indent"),
            "3.5.3" => (Self::Paragraph, "alignment"),
            "3.5.4" => (Self::Search, "widow_minimum_clusters"),
            "3.6.1" | "3.6.3" => (Self::Tab, "tab_stops/0/position"),
            "3.6.2" => (Self::Tab, "tab_stops/0/character"),
            "3.7.1" => (Self::Ruby, "constructs/0/kind"),
            "3.7.3" => (Self::Paragraph, "constructs/0/cells"),
            "3.7.4" => (Self::Constructs, "clusters/2/role"),
            "3.8.1" => (Self::Search, "line_extent"),
            "3.8.2" => (Self::Search, "style/adjustment.preference"),
            "3.8.3" => (Self::Adjustment, "clusters/3/size/inline"),
            "3.8.4" => (Self::Expansion, "alignment"),
            "3.9.1" => (
                Self::Classification,
                "style/classification.unlisted_code_point",
            ),
            "3.9.2" => (
                Self::Classification,
                "style/classification.ambiguous_context",
            ),
            _ => return Self::appendix(rule),
        })
    }

    fn appendix(rule: &str) -> Option<(Self, &'static str)> {
        Some(match rule {
            "B.2#3" => (Self::Spacing, "source"),
            "B.2#12" => (Self::Spacing, "clusters/0/role"),
            "B.2#17" => (Self::Spacing, "style/spacing.line_head_opening_bracket"),
            "C" | "C.2#12" => (Self::Breaks, "breaks/0/offset"),
            "D.2#5" => (Self::Adjustment, "line_extent"),
            "D" | "D.1" | "D.2#1" | "D.2#2" => {
                (Self::Adjustment, "style/adjustment.reduction_table")
            },
            "B.2#10" | "B.2#11" => (Self::Ruby, "constructs/0/ruby_kind"),
            "B.2#1" => (Self::Ruby, "source"),
            "B.2#9" => (Self::Ruby, "constructs/0/kind"),
            "E.2#10" => (Self::Expansion, "alignment"),
            "B" => (Self::Spacing, "clusters/1/advance"),
            "B.2#2" => (Self::Spacing, "breaks/0/offset"),
            "B.2#4" => (Self::Spacing, "line_extent"),
            "B.2#5" => (Self::Spacing, "style"),
            "B.2#6" => (Self::Spacing, "style/spacing.line_end_punctuation"),
            "B.2#7" => (Self::Ruby, "style/ruby.overhang_kana"),
            "B.2#8" => (Self::Ruby, "constructs/0/range/0"),
            "B.2#13" => (Self::Spacing, "constructs/0/kind"),
            "B.2#14" => (
                Self::Classification,
                "style/kinsoku.iteration_mark_at_line_head",
            ),
            "B.2#15" | "B.2#16" => (Self::Classification, "source"),
            "C.2#1" | "C.2#2" => (Self::Breaks, "style/kinsoku.relaxation_mechanism"),
            "C.2#3" | "C.3" => (Self::Breaks, "style/kinsoku.level"),
            "C.2#4" => (Self::Sentence, "clusters/1/role"),
            "C.2#5" => (Self::Breaks, "source"),
            "C.2#6" => (Self::Breaks, "constructs/0/range/1"),
            "C.2#7" => (Self::Breaks, "constructs/0/ruby_kind"),
            "C.2#8" => (Self::Ruby, "constructs/0/runs/0/base/1"),
            "C.2#9" | "C.2#11" => (Self::Breaks, "clusters/0/role"),
            "C.2#10" => (Self::Breaks, "style/kinsoku.grouped_numeral_before_western"),
            "C.2#13" => (Self::Breaks, "breaks/1/offset"),
            "D.2#3" => (Self::Adjustment, "style"),
            "D.2#4" => (Self::Adjustment, "clusters/0/advance"),
            "E" | "E.2#8" => (Self::Expansion, "line_extent"),
            "E.2#1" | "E.2#2" | "E.2#3" => (Self::Expansion, "source"),
            "E.2#4" => (Self::Expansion, "style/spacing.inseparable_kind"),
            "E.2#5" | "E.2#12" => (Self::Expansion, "constructs/1/kind"),
            "E.2#6" | "E.2#7" => (Self::Expansion, "constructs/1/ruby_kind"),
            "E.2#9" => (Self::Expansion, "clusters/0/role"),
            "E.2#11" => (Self::Expansion, "style/adjustment.expansion_order"),
            "F" | "F.3" => (Self::Ruby, "style/ruby.jukugo_layout"),
            "F.1" | "F.2" => (Self::Ruby, "constructs/0/runs/0/annotation/1"),
            "F.4" => (Self::Ruby, "constructs/0/runs/1/annotation/1"),
            _ => return None,
        })
    }

    fn parse(name: &str) -> Option<Self> {
        match name {
            "adjustment" => Some(Self::Adjustment),
            "breaks" => Some(Self::Breaks),
            "classification" => Some(Self::Classification),
            "constructs" => Some(Self::Constructs),
            "expansion" => Some(Self::Expansion),
            "orientation" => Some(Self::Orientation),
            "paragraph" => Some(Self::Paragraph),
            "ruby" => Some(Self::Ruby),
            "search" => Some(Self::Search),
            "sentence" => Some(Self::Sentence),
            "spacing" => Some(Self::Spacing),
            "tab" => Some(Self::Tab),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Domains {
    source: String,
    measurements: String,
    passages: BTreeMap<(String, String), Paragraph>,
}

#[derive(Debug)]
struct Paragraph {
    anchor: String,
    en: String,
    ja: String,
}

impl Paragraph {
    fn supports(&self, claim: &Binding<'_>) -> bool {
        self.anchor == claim.anchor
            && contains_clause(&self.en, claim.en)
            && contains_clause(&self.ja, claim.ja)
    }
}

fn contains_clause(reading: &str, clause: &str) -> bool {
    let Some((kind, range)) = clause.split_once('@') else {
        return false;
    };
    let Some((from, to)) = range.split_once("..") else {
        return false;
    };
    if !matches!(
        kind,
        "condition"
            | "outcome"
            | "alternative"
            | "preference"
            | "exception"
            | "definition"
            | "formula"
            | "instruction"
    ) {
        return false;
    }
    let mut start = "0";
    for span in reading.split(' ') {
        let Some((role, end)) = span.split_once('@') else {
            return false;
        };
        if (role, start, end) == (kind, from, to) {
            return true;
        }
        start = end;
    }
    false
}

fn field<'a>(mut value: &'a Json, path: &str) -> Option<&'a Json> {
    for step in path.split('/') {
        if let Some(array) = value.as_array() {
            let Ok(index) = step.parse::<usize>() else {
                return None;
            };
            value = array.get(index)?;
        } else {
            value = value.get(step)?;
        }
    }
    Some(value)
}

fn matches<'a>(value: &'a Json, condition: &'a str) -> Option<(&'a str, &'a Json)> {
    let (path, term) = condition.split_once('=')?;
    let observed = field(value, path)?;
    Json::parse(term)
        .is_ok_and(|expected| &expected == observed)
        .then_some((path, observed))
}

fn observation_path(rule: &str) -> Option<&'static str> {
    Some(match rule {
        "3.1.2" | "3.2.2" | "3.7.4" | "B.2#13" => "lines/0/clusters/2/advance",
        "3.1.3" | "3.1.5" | "B.2#3" | "D.2#4" | "F.3" => "lines/0/clusters/0/advance",
        "3.1.4" | "3.1.11" | "3.2.6" | "3.7.3" | "3.8.4" | "3.9.1" | "3.9.2" | "B.2#5"
        | "B.2#9" | "B.2#10" | "B.2#11" | "B.2#12" | "B.2#14" | "B.2#15" | "B.2#16" | "D.2#2"
        | "D.2#3" | "E.2#1" | "E.2#2" | "E.2#3" | "E.2#10" => "lines/0/clusters/1/inline",
        "3.1.6" | "3.1.9" | "3.1.12" | "B" | "B.2#2" | "B.2#4" | "B.2#6" | "D" | "D.1"
        | "D.2#1" | "D.2#5" | "E" | "E.2#8" | "E.2#9" => "lines/0/inline_extent",
        "3.1.7" | "3.1.8" | "3.1.10" | "3.4.3" | "3.5.4" | "3.6.3" | "3.8.1" | "3.8.2" | "C"
        | "C.2#1" | "C.2#2" | "C.2#5" | "C.2#6" | "C.2#7" | "C.2#8" | "C.2#9" | "C.2#10"
        | "C.2#11" | "C.2#12" | "C.3" => "lines/0/range/1",
        "3.2.3" => "lines/0/clusters/0/transform",
        "3.2.4" => "lines/0/clusters/1/transform",
        "3.2.5" => "lines/0/clusters/2/transform",
        "3.3.1" => "lines/0/attachments/0/range/1",
        "3.3.4" => "lines/0/clusters/0/block",
        "3.3.5" | "3.3.8" | "3.5.2" | "3.7.1" | "B.2#1" | "B.2#7" | "B.2#8" => {
            "lines/0/attachments/0/inline"
        },
        "3.3.6" | "3.3.7" | "3.3.9" | "F" => "lines/0/attachments/1/inline",
        "3.4.1" => "lines/0/clusters/3/block",
        "3.4.2" | "C.2#3" => "lines/0/clusters/2/block",
        "3.5.1" | "B.2#17" => "lines/0/clusters/0/inline",
        "3.5.3" => "lines/0/inline_origin",
        "3.6.1" => "lines/0/clusters/1/advance",
        "3.6.2" => "lines/0/clusters/3/inline",
        "3.7.2" => "lines/0/clusters/1/block",
        "3.8.3" | "C.2#4" | "E.2#4" | "E.2#5" | "E.2#6" | "E.2#7" | "E.2#11" | "E.2#12" | "F.4" => {
            "lines/0/clusters/2/inline"
        },
        "C.2#13" => "refusal/code",
        "F.1" => "lines/0/attachments/2/inline",
        "F.2" => "lines/0/attachments/4/inline",
        _ => return None,
    })
}

fn distinguishes(answer: &Json, before: &str) -> bool {
    let Ok(other) = Json::parse(before) else {
        return false;
    };
    let comparable = matches!(
        (answer, &other),
        (Json::Text(_), Json::Text(_)) | (Json::Integer(_), Json::Integer(_))
    );
    comparable && answer != &other
}

fn at_measure(input: &Json, mode: &str, measure: i64) -> Option<Json> {
    let mut fields = input.as_object()?.to_vec();
    fields.retain(|(name, _)| !matches!(name.as_str(), "line_extent" | "writing_mode"));
    fields.push(("writing_mode".to_owned(), Json::Text(mode.to_owned())));
    fields.push(("line_extent".to_owned(), Json::Integer(measure)));
    Some(super::request_key(Json::Object(fields)))
}

struct Reading<'a> {
    rule: &'a str,
    case: &'a str,
    mode: &'a str,
    measure: i64,
    path: &'a str,
    value: Json,
}

struct Schedule<'a> {
    published: BTreeMap<Json, &'a Case>,
    readings: BTreeMap<(Json, &'a str), Reading<'a>>,
}

impl<'a> Schedule<'a> {
    fn new(cases: &'a [Case]) -> Self {
        let published = cases
            .iter()
            .filter_map(|case| Some((super::request_key(case.supplied()?.clone()), case)))
            .collect();
        Self {
            published,
            readings: BTreeMap::new(),
        }
    }

    fn compare(
        &mut self,
        input: Json,
        entry: Reading<'a>,
        problems: &mut Vec<String>,
    ) -> Option<()> {
        let Reading {
            rule: address,
            case,
            mode,
            measure,
            path,
            value: ref reading,
        } = entry;
        if let Some(known) = self.published.get(&input) {
            let (_, result) = known.expected()?;
            let answer = field(result, path.strip_prefix('/')?);
            if answer != Some(reading) {
                problems.push(format!(
                    "{address} disagrees with {} at {mode} width {measure}, {path} expected {answer:?}, got {reading:?} (just conform-exhaustive '{address}')",
                    known.id
                ));
            }
        }
        let slot = self.readings.entry((input, path));
        slot.and_modify(|expected| {
            if &expected.value != reading {
                problems.push(format!(
                    "conflicting measurements for {} and {address} at {mode} width {measure}, {case} {path} expected {:?}, got {reading:?} (just conform-exhaustive '{address}')",
                    expected.rule, expected.value
                ));
            }
        }).or_insert(entry);
        Some(())
    }
}

struct Binding<'a> {
    rule: &'a str,
    line: &'a str,
    anchor: &'a str,
    en: &'a str,
    ja: &'a str,
    product: Product,
    case: &'a Case,
    when: &'a str,
    observe: &'a str,
    before: &'a str,
}

impl<'a> Binding<'a> {
    fn read(row: &'a str, cases: &'a [Case]) -> Option<Self> {
        let fields = row.split('\t').collect::<Vec<_>>();
        let &[
            rule,
            line,
            product,
            id,
            when,
            observe,
            before,
            anchor,
            en,
            ja,
        ] = fields.as_slice()
        else {
            return None;
        };
        Some(Self {
            rule,
            line,
            anchor,
            en,
            ja,
            product: Product::parse(product)?,
            case: cases.iter().find(|case| case.id == id)?,
            when,
            observe,
            before,
        })
    }

    fn observation(&self) -> Option<(&'a str, &'a Json)> {
        let (path, answer) = matches(self.case.expected()?.1, self.observe)?;
        (observation_path(self.rule) == Some(path)).then_some((path, answer))
    }

    fn applies(&self, domains: &Domains) -> bool {
        let Some((path, _)) = self
            .case
            .supplied()
            .and_then(|request| matches(request, self.when))
        else {
            return false;
        };
        domains
            .passages
            .get(&(self.rule.to_owned(), self.line.to_owned()))
            .is_some_and(|passage| passage.supports(self))
            && self.case.credited().contains(&self.rule)
            && Product::requirement(self.rule) == Some((self.product, path))
            && self
                .observation()
                .is_some_and(|(_, answer)| distinguishes(answer, self.before))
    }

    fn measures(
        &self,
        row: &'a str,
        schedule: &mut Schedule<'a>,
        problems: &mut Vec<String>,
    ) -> Option<()> {
        let data = row.split('\t').collect::<Vec<_>>();
        let &[address, family, case, width, pointer, ref values @ ..] = data.as_slice() else {
            return None;
        };
        let (column, value) = self.observe.split_once('=')?;
        let input = self.case.supplied()?;
        let stated = input.get("line_extent")?.as_integer()?;
        let center = if input.get("writing_mode").and_then(Json::as_text) == Some("vertical-rl") {
            4
        } else {
            1
        };
        if (address, Product::parse(family)?, case)
            != (self.rule, self.product, self.case.id.as_str())
            || width != stated.to_string()
            || pointer.strip_prefix('/')? != column
            || values.len() != 6
            || *values.get(center)? != value
        {
            return None;
        }
        let (triples, _) = values.as_chunks::<3>();
        for (mode, triple) in ["horizontal-tb", "vertical-rl"].into_iter().zip(triples) {
            for (delta, term) in (-1..=1).zip(triple) {
                let measure = stated.checked_add(delta)?;
                let (path, text) = term.split_once('=').unwrap_or((pointer, term));
                let Ok(reading) = Json::parse(text) else {
                    return None;
                };
                let entry = Reading {
                    rule: address,
                    case,
                    mode,
                    measure,
                    path,
                    value: reading,
                };
                entry.check_boundary(self, problems)?;
                schedule.compare(at_measure(input, mode, measure)?, entry, problems)?;
            }
        }
        Some(())
    }
}

impl Reading<'_> {
    fn delta(&self, input: &Json) -> Option<i64> {
        let offset = self
            .measure
            .checked_sub(input.get("line_extent")?.as_integer()?)?;
        (-1..=1).contains(&offset).then_some(offset)
    }

    fn expected<'a>(&self, binding: &Binding<'a>) -> Option<(&'a str, Json)> {
        let Self {
            rule,
            mode,
            measure,
            ..
        } = *self;
        let input = binding.case.supplied()?;
        let (column, original) = binding.observation()?;
        let delta = self.delta(input)?;
        let em = field(input, "size/inline")?.as_integer()?;
        let vertical = mode == "vertical-rl";
        let mut required = column;
        let expected = match rule {
            "3.1.6" => {
                required = "lines/0/inline_extent";
                Json::Integer(super::obligations::sentence_end(input, measure)?)
            },
            "3.8.3" => {
                required = "lines/0/clusters/2/inline";
                Json::Integer(super::obligations::middle_letter(input, measure)?)
            },
            "3.1.3" if !vertical => Json::Integer(em.checked_mul(3)?.checked_div(4)?),
            "3.2.3" | "3.2.5" if !vertical => Json::Text("identity".to_owned()),
            "3.3.5" if !vertical => Json::Integer(em.checked_div(4)?),
            "3.4.1" if delta < 0 => {
                required = "lines/0/range/1";
                Json::Integer(field(input, "clusters/2/range/1")?.as_integer()?)
            },
            "3.3.4" | "3.4.1" | "3.7.2" if vertical => {
                Json::Integer(original.as_integer()?.checked_neg()?)
            },
            _ => self.at_width(original, em, delta)?,
        };
        Some((required, expected))
    }

    fn at_width(&self, original: &Json, em: i64, delta: i64) -> Option<Json> {
        Some(match self.rule {
            "B.2#2" | "B.2#4" | "B.2#6" if delta < 0 => {
                Json::Integer(original.as_integer()?.checked_sub(em.checked_div(2)?)?)
            },
            "3.1.4" | "D.2#1" => Json::Integer(original.as_integer()?.checked_add(delta.max(0))?),
            "E.2#12" if self.mode == "horizontal-tb" => Json::Integer(em.checked_mul(2)?),
            "3.5.3" | "3.8.4" | "B.2#14" | "B.2#15" | "B.2#16" | "D.2#3" | "E" | "E.2#1"
            | "E.2#2" | "E.2#3" | "E.2#4" | "E.2#5" | "E.2#6" | "E.2#7" | "E.2#10" | "E.2#11"
            | "E.2#12" => Json::Integer(original.as_integer()?.checked_add(delta)?),
            _ => original.clone(),
        })
    }

    fn check_boundary(&self, binding: &Binding<'_>, problems: &mut Vec<String>) -> Option<()> {
        let Self {
            rule,
            case,
            mode,
            measure,
            path,
            ref value,
        } = *self;
        let (required, expected) = self.expected(binding)?;
        if path.strip_prefix('/') != Some(required) || value != &expected {
            problems.push(format!(
                "{rule} {case} at {mode} width {measure}, expected /{required}={expected:?}, got {path}={value:?} (just conform-exhaustive '{rule}')"
            ));
        }
        Some(())
    }
}

impl Domains {
    pub(super) fn product(&self, selected: &str) -> Option<Product> {
        let (required, _) = Product::requirement(selected)?;
        self.source
            .lines()
            .any(|row| {
                let mut fields = row.split('\t');
                fields.next() == Some(selected)
                    && fields.nth(1).and_then(Product::parse) == Some(required)
            })
            .then_some(required)
    }

    pub(super) fn read(root: &Path) -> io::Result<Self> {
        let roles = read_if_present(&root.join(super::passages::ROLES))?.unwrap_or_default();
        let mut passages = BTreeMap::new();
        for row in roles.lines() {
            let fields = row.split('\t').collect::<Vec<_>>();
            if let &[_, "paragraph", anchor, line, _, _, rule, en, ja] = fields.as_slice() {
                passages.insert(
                    (rule.to_owned(), line.to_owned()),
                    Paragraph {
                        anchor: anchor.to_owned(),
                        en: en.to_owned(),
                        ja: ja.to_owned(),
                    },
                );
            }
        }
        Ok(Self {
            source: read_if_present(&root.join(FILE))?.unwrap_or_default(),
            measurements: read_if_present(&root.join(MEASUREMENTS))?.unwrap_or_default(),
            passages,
        })
    }

    pub(super) fn check(&self, suite: &Suite, cases: &[Case]) -> Vec<String> {
        let Some(rules) = &suite.rules else {
            return Vec::new();
        };
        let classified = suite.deferrals.classified();
        let mut required = rules
            .iter()
            .map(String::as_str)
            .filter(|rule| !classified.contains(rule))
            .collect::<BTreeSet<_>>();
        let mut rows = self.source.lines().filter(|line| !is_skippable(line));
        if rows.next() != Some(HEADER) {
            return vec![format!("missing rule domain header in {FILE}")];
        }
        let mut problems = Vec::new();
        let mut schedule = Schedule::new(cases);
        let mut checks = self.measurements.lines().filter(|line| !is_skippable(line));
        if checks.next() != Some(COLUMNS) {
            problems.push(format!("missing measurements header in {MEASUREMENTS}"));
        }
        for row in rows {
            let check = checks.next();
            let Some(binding) = Binding::read(row, cases) else {
                problems.push(format!("invalid rule domain in {FILE}: {row}"));
                continue;
            };
            if check
                .and_then(|values| binding.measures(values, &mut schedule, &mut problems))
                .is_none()
            {
                problems.push(format!("missing or incorrect measurements for {row}"));
            }
            if !binding.applies(self) || !required.remove(binding.rule) {
                problems.push(format!("invalid or repeated rule domain in {FILE}: {row}"));
            }
        }
        if let Some(extra) = checks.next() {
            problems.push(format!("extra measurements in {MEASUREMENTS}: {extra}"));
        }
        problems.extend(
            required
                .into_iter()
                .map(|rule| format!("missing rule domain for {rule}")),
        );
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::Suite;

    fn check_each_binding(check: impl Fn(super::Binding<'_>, &super::Domains)) {
        let root = crate::shared::workspace_root().expect("workspace");
        let suite = Suite::read(&root).expect("published suite");
        let source = suite.protocol_cases.as_deref().expect("cases");
        let (errors, cases) = super::super::examine_protocol_suite("suite", source);
        assert!(errors.is_empty(), "{errors:?}");
        let mut checked = 0_usize;
        for row in suite
            .domains
            .source
            .lines()
            .filter(|line| !super::is_skippable(line))
            .skip(1)
        {
            let original = super::Binding::read(row, &cases).expect("binding");
            assert!(original.applies(&suite.domains), "{row}");
            check(original, &suite.domains);
            checked = checked.checked_add(1).expect("checked count");
        }
        assert_eq!(checked, 101);
    }

    #[test]
    fn a_clause_covers_one_complete_span_in_each_language() {
        let reading = "context@32 condition@78 outcome@103";
        assert!(super::contains_clause(reading, "outcome@78..103"));
        for wrong in [
            "context@0..32",
            "reason@78..103",
            "condition@78..103",
            "outcome@32..103",
            "outcome@78..102",
        ] {
            assert!(!super::contains_clause(reading, wrong), "{wrong}");
        }
        check_each_binding(|original, domains| {
            let missing = "outcome@0..0";
            for altered in [
                super::Binding {
                    en: missing,
                    ..original
                },
                super::Binding {
                    ja: missing,
                    ..original
                },
                super::Binding {
                    anchor: "nonexistent",
                    ..original
                },
            ] {
                assert!(!altered.applies(domains), "{}", original.rule);
            }
        });
    }

    #[test]
    fn another_paragraph_in_the_same_section_cannot_supply_the_tested_clause() {
        let roles = include_str!("../../../docs/design/passage-roles.tsv");
        check_each_binding(|original, domains| {
            for passage in roles.lines() {
                let columns = passage.split('\t').collect::<Vec<_>>();
                let &[_, "paragraph", _, line, _, _, rule, _, _] = columns.as_slice() else {
                    continue;
                };
                if rule == original.rule && line != original.line {
                    let redirected = super::Binding { line, ..original };
                    assert!(
                        !redirected.applies(domains),
                        "{rule} moved from {} to {line}",
                        original.line
                    );
                }
            }
        });
    }

    #[test]
    fn an_incidental_size_cannot_stand_in_for_the_condition_of_any_rule() {
        check_each_binding(|original, domains| {
            let input = original.case.supplied().expect("request");
            let size = super::field(input, "size/inline")
                .and_then(super::Json::as_integer)
                .expect("inline size");
            let when = format!("size/inline={size}");
            assert!(super::matches(input, &when).is_some());
            let changed = super::Binding {
                when: &when,
                ..original
            };
            assert!(
                !changed.applies(domains),
                "{} accepted {when} in place of the rule condition",
                changed.rule
            );
        });
    }

    #[test]
    fn the_first_byte_cannot_replace_the_distinguishing_observation() {
        check_each_binding(|original, domains| {
            let (_, answer) = original.case.expected().expect("response");
            let path = if answer.get("refusal").is_some() {
                "refusal/range/0"
            } else {
                "lines/0/range/0"
            };
            let first = super::field(answer, path)
                .and_then(super::Json::as_integer)
                .expect("first offset");
            let observe = format!("{path}={first}");
            let before = first.checked_add(1).expect("offset").to_string();
            assert!(super::matches(answer, &observe).is_some());
            let changed = super::Binding {
                observe: &observe,
                before: &before,
                ..original
            };
            assert!(
                !changed.applies(domains),
                "{} accepted {observe} in place of the rule outcome",
                changed.rule
            );
        });
    }

    #[test]
    fn agreeing_files_cannot_redirect_the_rule_to_an_unrelated_product() {
        let root = crate::shared::workspace_root().expect("workspace");
        let mut suite = Suite::read(&root).expect("published suite");
        let mut changed = Vec::new();
        for row in suite
            .domains
            .source
            .clone()
            .lines()
            .filter(|line| !super::is_skippable(line))
            .skip(1)
        {
            let mut fields = row.split('\t');
            let [rule, line, product, id] =
                std::array::from_fn(|_| fields.next().expect("binding field"));
            let substitute = if product == "ruby" {
                "sentence"
            } else {
                "ruby"
            };
            for (source, prefix) in [
                (&mut suite.domains.source, format!("{rule}\t{line}")),
                (&mut suite.domains.measurements, rule.to_owned()),
            ] {
                let original = format!("{prefix}\t{product}\t{id}\t");
                assert!(source.contains(&original), "no {original}");
                *source = source.replace(&original, &format!("{prefix}\t{substitute}\t{id}\t"));
            }
            changed.push(format!("{rule}\t{line}\t{substitute}\t{id}\t"));
        }
        assert_eq!(changed.len(), 101);
        let (_, errors) = suite.examine();
        for row in changed {
            assert!(
                errors
                    .iter()
                    .any(|problem| problem.contains("rule domain") && problem.contains(&row)),
                "accepted {row}"
            );
        }
    }

    #[test]
    fn every_field_and_value_must_follow_the_rule_at_both_adjacent_widths() {
        let root = crate::shared::workspace_root().expect("workspace");
        let suite = Suite::read(&root).expect("published suite");
        let source = suite.protocol_cases.as_deref().expect("cases");
        let (errors, cases) = super::super::examine_protocol_suite("suite", source);
        assert!(errors.is_empty(), "{errors:?}");
        let rows = |text: &str| !super::is_skippable(text);
        let mut count = 0_usize;
        for (row, schedule) in suite
            .domains
            .source
            .lines()
            .filter(|line| rows(line))
            .skip(1)
            .zip(
                suite
                    .domains
                    .measurements
                    .lines()
                    .filter(|line| rows(line))
                    .skip(1),
            )
        {
            let binding = super::Binding::read(row, &cases).expect("binding");
            let accepts = |values: &str| {
                let mut problems = Vec::new();
                let mut isolated = super::Schedule::new(&[]);
                binding
                    .measures(values, &mut isolated, &mut problems)
                    .is_some()
                    && problems.is_empty()
            };
            assert!(accepts(schedule), "rejected {schedule}");
            for (index, term) in schedule.split('\t').enumerate().skip(5) {
                let (path, expected) = term.split_once('=').unwrap_or(("", term));
                let altered = match expected.parse::<i64>() {
                    Ok(number) => number.checked_add(1).expect("neighbor").to_string(),
                    Err(_) => r#""other""#.to_owned(),
                };
                let wrong = if path.is_empty() {
                    altered
                } else {
                    format!("{path}={altered}")
                };
                for replacement in [wrong, format!("/lines/0/range/0={expected}")] {
                    let changed = schedule
                        .split('\t')
                        .enumerate()
                        .map(|(i, field)| {
                            if i == index {
                                replacement.as_str()
                            } else {
                                field
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("\t");
                    assert!(
                        !accepts(&changed),
                        "accepted {changed} instead of {schedule}"
                    );
                }
                count = count.checked_add(1).expect("cell count");
            }
        }
        assert_eq!(count, 606);
    }

    #[test]
    fn unequal_word_spaces_still_lose_equal_amounts_up_to_either_floor() {
        let root = crate::shared::workspace_root().expect("workspace");
        let mut suite = Suite::read(&root).expect("published suite");
        let schedule = suite.domains.measurements.clone();
        let row = schedule
            .lines()
            .find(|line| line.starts_with("3.8.3\t"))
            .expect("word spaces");
        assert!(row.contains("western-spaces-take-equal-amounts-at-mixed-sizes"));
        let (head, _) = row
            .split_once("\t/lines/0/clusters/2/inline\t")
            .expect("middle letter");
        for index in 0..6 {
            for wrong in ["17", "19", "/lines/0/inline_extent=64"] {
                let readings = (0..6)
                    .map(|n| if index == n { wrong } else { "18" })
                    .collect::<Vec<_>>()
                    .join("\t");
                let changed = format!("{head}\t/lines/0/clusters/2/inline\t{readings}");
                suite.domains.measurements = schedule.replace(row, &changed);
                let (_, errors) = suite.examine();
                assert!(
                    errors.iter().any(|error| error.contains("3.8.3")),
                    "missed changed word spacing at position {index} in {changed}, got {errors:?}"
                );
            }
        }
    }

    #[test]
    fn a_neighbor_cannot_disagree_with_a_published_answer() {
        let root = crate::shared::workspace_root().expect("workspace");
        let mut suite = Suite::read(&root).expect("published suite");
        let source = suite.protocol_cases.as_deref().expect("cases");
        let id = "B/table-one-japanese-western-quarter-em";
        let neighboring = source
            .lines()
            .find(|row| row.contains(id))
            .expect("spacing")
            .replace(id, "B/adjacent-japanese-western-quarter-em")
            .replace(r#""line_extent":3000"#, r#""line_extent":3001"#)
            .replace(r#""writing_mode":"horizontal-tb","style""#, r#""style""#);
        let (errors, cases) =
            super::super::examine_protocol_suite("suite", &format!("{source}\n{neighboring}\n"));
        assert!(errors.is_empty(), "{errors:?}");
        let schedule = suite.domains.measurements.clone();
        let row = schedule
            .lines()
            .find(|line| line.starts_with("3.2.6\t"))
            .expect("spacing");
        assert_eq!(suite.domains.check(&suite, &cases), Vec::<String>::new());
        for wrong in ["1249", "/lines/8/inline_extent=1250", r#""1250""#] {
            let changed = row.replacen("\t1250\t1250\t1250", &format!("\t1250\t1250\t{wrong}"), 1);
            assert_ne!(row, changed);
            suite.domains.measurements = schedule.replace(row, &changed);
            let disagreements = suite.domains.check(&suite, &cases);
            assert!(
                disagreements.iter().any(|error| error.contains("3.2.6")
                    && error.contains("3001")
                    && error.contains("horizontal-tb")
                    && error.contains("B/adjacent-japanese-western")),
                "missed conflicting published answer {wrong}: {disagreements:?}"
            );
        }
    }

    #[test]
    fn rules_that_share_an_adjacent_input_must_agree_on_the_same_field() {
        let root = crate::shared::workspace_root().expect("workspace");
        let mut suite = Suite::read(&root).expect("published suite");
        let input = suite.domains.measurements.clone();
        let row = input
            .lines()
            .find(|line| line.starts_with("3.1.12\t"))
            .expect("reduction");
        for wrong in ["1499", "null", r#""1500""#, "/lines/0/inline_extent=2000"] {
            let changed = row.replacen("\t1500", &format!("\t{wrong}"), 1);
            assert_ne!(row, changed);
            suite.domains.measurements = input.replace(row, &changed);
            let (_, errors) = suite.examine();
            assert!(
                errors.iter().any(|error| error.contains("3.1.12")
                    && error.contains("1699")
                    && error.contains("inline_extent")
                    && error.contains("horizontal-tb")
                    && error.contains("1500")),
                "missed incompatible reading {wrong} for rules 3.1.9 and 3.1.12: {errors:?}"
            );
        }
    }
}
