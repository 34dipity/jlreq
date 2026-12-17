// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pass the guard selected by a native compiler through the audited stream theorem.

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use crate::{process, write};

const SOURCE: &str = include_str!("../../proofs/lean/Jlreq/Wire.lean");

#[derive(Clone, Copy)]
pub(crate) enum Outcome {
    Accepted,
    Counterexample,
}

fn invalid(problem: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, problem.into())
}

pub(crate) fn check_targets(path: &str, changes: &[(&str, &str)]) -> io::Result<()> {
    let source = std::fs::read_to_string(crate::shared::workspace_root()?.join(path))?;
    for &(before, after) in changes {
        let count = source.matches(before).count();
        if before == after || count != 1 {
            return Err(invalid(format!(
                "{path} contains {count} targets for {before:?} -> {after:?}"
            )));
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) enum Reader {
    Haskell,
    HaskellChunks,
    HaskellDelivery,
    HaskellJson,
    HaskellWidth,
    HaskellPair,
    HaskellLine,
    HaskellHeading,
    HaskellSpreads,
    HaskellLabel,
    HaskellLeading,
    HaskellSeparator,
    HaskellColumn,
    HaskellPage,
    OcamlJson,
    OcamlWidth,
    OcamlPair,
    OcamlLine,
    OcamlHeading,
    OcamlSpreads,
    OcamlLabel,
    OcamlLeading,
    OcamlSeparator,
    OcamlColumn,
    OcamlPage,
    OcamlSymbol,
    RacketJson,
    RacketWidth,
    RacketPair,
    RacketLine,
    RacketHeading,
    RacketSpreads,
    RacketLabel,
    RacketLeading,
    RacketSeparator,
    RacketColumn,
    RacketPage,
    RustJson,
    Ocaml,
    OcamlLoop,
    RacketLoop,
    RacketHex,
    Racket,
}

const RUST_JSON: (&str, &str, &str) = (
    "json",
    "def rustJson : JsonOrder :=\n",
    "theorem rust_json ",
);

const RACKET_JSON: (&str, &str, &str) = (
    "json",
    "def racketJson : JsonOrder :=\n",
    "theorem racket_json ",
);

const OCAML_JSON: (&str, &str, &str) = (
    "json",
    "def ocamlJson : JsonOrder :=\n",
    "theorem ocaml_json ",
);

const HASKELL_JSON: (&str, &str, &str) = (
    "json",
    "def haskellJson : JsonOrder :=\n",
    "theorem haskell_json ",
);

const OCAML_PAIR: (&str, &str, &str) = (
    "metadata",
    "def ocamlMismatch (expected rules : Bool) : Bool :=\n",
    "theorem ocaml_pair ",
);

const HASKELL_PAIR: (&str, &str, &str) = (
    "metadata",
    "def haskellMismatch (expected rules : Bool) : Bool :=\n",
    "theorem haskell_pair ",
);

const RACKET_PAIR: (&str, &str, &str) = (
    "metadata",
    "def racketMismatch (expected rules : Bool) : Bool :=\n",
    "theorem racket_pair ",
);

const OCAML_SYMBOL: (&str, &str, &str) = (
    "symbol-bound",
    "def ocamlComplete (width size : Nat) : Bool :=\n",
    "private theorem ocaml_span ",
);

const OCAML_PAGE: (&str, &str, &str) = (
    "page-direction",
    "def ocamlVerticalPage : Bool :=\n",
    "private theorem page_direction ",
);

const OCAML_COLUMN: (&str, &str, &str) = (
    "column-limit",
    "def ocamlColumn (n count : Int) : Bool :=\n",
    "theorem recorded_column ",
);

const OCAML_SEPARATOR: (&str, &str, &str) = (
    "first-separator",
    "def ocamlSeparator (first : Bool) : Bool :=\n",
    "private theorem same_separator ",
);

const OCAML_LEADING: (&str, &str, &str) = (
    "leading-rule",
    "def ocamlRule (leading : Bool) : Bool :=\n",
    "private theorem same_leading ",
);

const OCAML_LABEL: (&str, &str, &str) = (
    "blank-label",
    "def ocamlPrinted (blank : Bool) : Bool :=\n",
    "private theorem same_label ",
);

const OCAML_SPREADS: (&str, &str, &str) = (
    "empty-spreads",
    "def ocamlNoSpreads (empty : Bool) : Bool :=\n",
    "theorem continuous_spreads ",
);

const OCAML_HEADING: (&str, &str, &str) = (
    "heading-start",
    "def ocamlWholeHeading (start : Int) : Bool :=\n",
    "theorem refusal_endpoints ",
);

const OCAML_LINE: (&str, &str, &str) = (
    "line-width",
    "def ocamlInlineExtent : SavedMeasure :=\n",
    "private theorem same_width ",
);

const RACKET_PAGE: (&str, &str, &str) = (
    "page-direction",
    "def racketVerticalPage : Bool :=\n",
    "private theorem page_direction ",
);

const RACKET_COLUMN: (&str, &str, &str) = (
    "column-limit",
    "def racketColumn (n count : Nat) : Bool :=\n",
    "theorem recorded_column ",
);

const RACKET_SEPARATOR: (&str, &str, &str) = (
    "first-separator",
    "def racketSeparator (first : Bool) : Bool :=\n",
    "private theorem same_separator ",
);

const RACKET_LEADING: (&str, &str, &str) = (
    "leading-rule",
    "def racketRule (leading : Bool) : Bool :=\n",
    "private theorem same_leading ",
);

const RACKET_LABEL: (&str, &str, &str) = (
    "blank-label",
    "def racketPrinted (blank : Bool) : Bool :=\n",
    "private theorem same_label ",
);

const RACKET_SPREADS: (&str, &str, &str) = (
    "empty-spreads",
    "def racketNoSpreads (empty : Bool) : Bool :=\n",
    "theorem continuous_spreads ",
);

const RACKET_HEADING: (&str, &str, &str) = (
    "heading-start",
    "def racketWholeHeading (start : Int) : Bool :=\n",
    "theorem refusal_endpoints ",
);

const RACKET_LINE: (&str, &str, &str) = (
    "line-width",
    "def racketInlineExtent : SavedMeasure :=\n",
    "private theorem same_width ",
);

const HASKELL_PAGE: (&str, &str, &str) = (
    "page-direction",
    "def haskellVerticalPage : Bool :=\n",
    "private theorem page_direction ",
);

const HASKELL_COLUMN: (&str, &str, &str) = (
    "column-limit",
    "def haskellColumn (n count : Int) : Bool :=\n",
    "theorem recorded_column ",
);

const HASKELL_SEPARATOR: (&str, &str, &str) = (
    "first-separator",
    "def haskellSeparator (first : Bool) : Bool :=\n",
    "private theorem same_separator ",
);

const HASKELL_LEADING: (&str, &str, &str) = (
    "leading-rule",
    "def haskellRule (leading : Bool) : Bool :=\n",
    "private theorem same_leading ",
);

const HASKELL_LABEL: (&str, &str, &str) = (
    "blank-label",
    "def haskellPrinted (blank : Bool) : Bool :=\n",
    "private theorem same_label ",
);

const HASKELL_SPREADS: (&str, &str, &str) = (
    "empty-spreads",
    "def haskellNoSpreads (empty : Bool) : Bool :=\n",
    "theorem continuous_spreads ",
);

const HASKELL_HEADING: (&str, &str, &str) = (
    "heading-start",
    "def haskellWholeHeading (start : Int) : Bool :=\n",
    "theorem refusal_endpoints ",
);

const HASKELL_LINE: (&str, &str, &str) = (
    "line-width",
    "def haskellInlineExtent : SavedMeasure :=\n",
    "private theorem same_width ",
);

const RACKET_WIDTH: (&str, &str, &str) = (
    "decimal",
    "def racketWidth : Nat :=\n",
    "theorem racket_decimal ",
);

const OCAML_WIDTH: (&str, &str, &str) = (
    "decimal",
    "def ocamlWidth : Nat :=\n",
    "theorem ocaml_decimal ",
);

const HASKELL_WIDTH: (&str, &str, &str) = (
    "decimal",
    "def haskellWidth : Nat :=\n",
    "theorem haskell_decimal ",
);

fn symbol_test(value: &str) -> io::Result<String> {
    match value {
        "0" => Ok("  width == size".to_owned()),
        "1" => Ok("  width != size".to_owned()),
        _ => Err(invalid("expected one symbol length comparison")),
    }
}

fn json_order(first: &str, second: &str) -> io::Result<&'static str> {
    match (first, second) {
        ("1", "2") => Ok(".keys, .integers"),
        ("2", "1") => Ok(".integers, .keys"),
        _ => Err(invalid("expected one key and one integer guard")),
    }
}

fn page_test(value: &str) -> io::Result<String> {
    match value {
        "0" => Ok("  true".to_owned()),
        "1" => Ok("  false".to_owned()),
        _ => Err(invalid("expected one page axis selection")),
    }
}

fn column_test(value: &str) -> io::Result<String> {
    match value {
        "0" => Ok("  decide (n < count)".to_owned()),
        "1" => Ok("  decide (n ≤ count)".to_owned()),
        _ => Err(invalid("expected one column comparison")),
    }
}

fn separator_test(value: &str) -> io::Result<String> {
    match value {
        "0" => Ok("  first".to_owned()),
        "1" => Ok("  !first".to_owned()),
        _ => Err(invalid("expected one separator test")),
    }
}

fn leading_test(value: &str) -> io::Result<String> {
    match value {
        "0" => Ok("  leading".to_owned()),
        "1" => Ok("  !leading".to_owned()),
        _ => Err(invalid("expected one leading rule")),
    }
}

fn label_test(value: &str) -> io::Result<String> {
    match value {
        "0" => Ok("  !blank".to_owned()),
        "1" => Ok("  blank".to_owned()),
        _ => Err(invalid("expected one blank page check")),
    }
}

fn spread_test(value: &str) -> io::Result<String> {
    match value {
        "0" => Ok("  empty".to_owned()),
        "1" => Ok("  !empty".to_owned()),
        _ => Err(invalid("expected one empty spread check")),
    }
}

fn heading_test(value: &str) -> io::Result<String> {
    match value {
        "0" => Ok("  start == 0".to_owned()),
        "1" => Ok("  start != 0".to_owned()),
        _ => Err(invalid("expected one heading start comparison")),
    }
}

fn extent_test(value: &str) -> io::Result<String> {
    match value {
        "0" => Ok("  .extent".to_owned()),
        "1" => Ok("  .dimension".to_owned()),
        _ => Err(invalid("expected one line width bound")),
    }
}

fn metadata_test(reader: Reader, operator: &str) -> io::Result<String> {
    match (reader, operator) {
        (Reader::HaskellPair | Reader::RacketPair, "1") => Ok("  !(expected == rules)".to_owned()),
        (Reader::HaskellPair | Reader::RacketPair, "0") => Ok("  !(expected != rules)".to_owned()),
        (Reader::OcamlPair, "1") => Ok("  expected != rules".to_owned()),
        (Reader::OcamlPair, "0") => Ok("  expected == rules".to_owned()),
        _ => Err(invalid("expected one presence comparison")),
    }
}

impl Reader {
    fn definition(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::RustJson => RUST_JSON,
            Self::RacketWidth => RACKET_WIDTH,
            Self::RacketJson => RACKET_JSON,
            Self::OcamlWidth => OCAML_WIDTH,
            Self::OcamlJson => OCAML_JSON,
            Self::HaskellPair => HASKELL_PAIR,
            Self::HaskellLine => HASKELL_LINE,
            Self::HaskellHeading => HASKELL_HEADING,
            Self::HaskellSpreads => HASKELL_SPREADS,
            Self::HaskellLabel => HASKELL_LABEL,
            Self::HaskellLeading => HASKELL_LEADING,
            Self::HaskellSeparator => HASKELL_SEPARATOR,
            Self::HaskellColumn => HASKELL_COLUMN,
            Self::HaskellPage => HASKELL_PAGE,
            Self::OcamlPair => OCAML_PAIR,
            Self::OcamlLine => OCAML_LINE,
            Self::OcamlHeading => OCAML_HEADING,
            Self::OcamlSpreads => OCAML_SPREADS,
            Self::OcamlLabel => OCAML_LABEL,
            Self::OcamlLeading => OCAML_LEADING,
            Self::OcamlSeparator => OCAML_SEPARATOR,
            Self::OcamlColumn => OCAML_COLUMN,
            Self::OcamlPage => OCAML_PAGE,
            Self::OcamlSymbol => OCAML_SYMBOL,
            Self::RacketPair => RACKET_PAIR,
            Self::RacketLine => RACKET_LINE,
            Self::RacketHeading => RACKET_HEADING,
            Self::RacketSpreads => RACKET_SPREADS,
            Self::RacketLabel => RACKET_LABEL,
            Self::RacketLeading => RACKET_LEADING,
            Self::RacketSeparator => RACKET_SEPARATOR,
            Self::RacketColumn => RACKET_COLUMN,
            Self::RacketPage => RACKET_PAGE,
            Self::HaskellWidth => HASKELL_WIDTH,
            Self::HaskellJson => HASKELL_JSON,
            Self::HaskellDelivery => (
                "deliver",
                "def haskellDelivery : Delivery :=\n",
                "theorem haskell_record ",
            ),
            Self::HaskellChunks => (
                "chunks",
                "def haskellLoop : ChunkLoop :=\n",
                "theorem haskell_charge ",
            ),
            Self::Haskell => (
                "all-chars",
                "def haskellBlank (chars : List Char) : Bool :=\n",
                "theorem haskell_blank ",
            ),
            Self::RacketHex => (
                "hex-digits",
                "def racketAlphabet : Alphabet :=\n",
                "theorem racket_digit ",
            ),
            Self::Racket => (
                "skip-chars",
                "def racketBlank (chars : List Char) : Bool :=\n",
                "theorem racket_blank ",
            ),
            Self::RacketLoop => (
                "byte-loop",
                "def racketLoop : ByteLoop :=\n",
                "theorem racket_step ",
            ),
            Self::OcamlLoop => (
                "byte-loop",
                "def ocamlLoop : ByteLoop :=\n",
                "theorem ocaml_step ",
            ),
            Self::Ocaml => (
                "all-bytes",
                "def ocamlBlank (bytes : List UInt8) : Bool :=\n",
                "theorem ocaml_blank ",
            ),
        }
    }

    fn literal(self, field: &str) -> io::Result<String> {
        let number = field
            .parse::<u32>()
            .map_err(|err| invalid(err.to_string()))?;
        if number.to_string() != field {
            return Err(invalid("noncanonical reader constant"));
        }
        match self {
            Self::Haskell | Self::Racket if char::from_u32(number).is_some() => {
                Ok(format!("Char.ofNat {number}"))
            },
            Self::HaskellChunks
            | Self::OcamlLoop
            | Self::RacketLoop
            | Self::HaskellDelivery
            | Self::HaskellJson
            | Self::HaskellWidth
            | Self::HaskellPair
            | Self::HaskellLabel
            | Self::HaskellLeading
            | Self::HaskellSeparator
            | Self::HaskellPage
            | Self::HaskellColumn
            | Self::HaskellLine
            | Self::HaskellHeading
            | Self::HaskellSpreads
            | Self::OcamlPair
            | Self::OcamlLabel
            | Self::OcamlLeading
            | Self::OcamlSeparator
            | Self::OcamlPage
            | Self::OcamlColumn
            | Self::OcamlLine
            | Self::OcamlHeading
            | Self::OcamlSpreads
            | Self::OcamlSymbol
            | Self::RacketPair
            | Self::RacketLabel
            | Self::RacketLeading
            | Self::RacketSeparator
            | Self::RacketPage
            | Self::RacketColumn
            | Self::RacketLine
            | Self::RacketHeading
            | Self::RacketSpreads
            | Self::OcamlJson
            | Self::OcamlWidth
            | Self::RacketJson
            | Self::RacketWidth
            | Self::RustJson => Ok(field.to_owned()),
            Self::RacketHex if char::from_u32(number).is_some() => Ok(field.to_owned()),
            Self::Ocaml if u8::try_from(number).is_ok() => Ok(field.to_owned()),
            Self::Haskell | Self::Ocaml | Self::Racket | Self::RacketHex => {
                Err(invalid("invalid character in reader program"))
            },
        }
    }

    fn operands(self, output: &str) -> io::Result<(Vec<String>, bool)> {
        let row = output
            .strip_suffix('\n')
            .ok_or_else(|| invalid("incomplete reader program"))?;
        let mut fields = row.split('\t');
        if fields.next() != Some(self.definition().0) {
            return Err(invalid("unsupported reader operation"));
        }
        let ties = if matches!(self, Self::HaskellChunks) {
            match fields.next_back() {
                Some("<") => false,
                Some("<=") => true,
                _ => return Err(invalid("unknown limit comparison")),
            }
        } else {
            false
        };
        let operands = fields
            .map(|s| self.literal(s))
            .collect::<io::Result<Vec<_>>>()?;
        if operands.is_empty() {
            return Err(invalid("missing reader operands"));
        }
        Ok((operands, ties))
    }

    fn expression(self, output: &str) -> io::Result<String> {
        let (operands, ties) = self.operands(output)?;
        let values = operands.join(", ");
        match self {
            Self::HaskellChunks => {
                let [request, delimiter, limit, total] = operands.as_slice() else {
                    return Err(invalid("expected chunk size, delimiter, and both limits"));
                };
                delimiter
                    .parse::<u8>()
                    .map_err(|error| invalid(error.to_string()))?;
                Ok(format!(
                    "  ⟨{request}, {delimiter}, {limit}, {total}, {ties}⟩"
                ))
            },
            Self::HaskellHeading | Self::OcamlHeading | Self::RacketHeading => {
                heading_test(&values)
            },
            Self::HaskellSpreads | Self::RacketSpreads | Self::OcamlSpreads => spread_test(&values),
            Self::HaskellLabel | Self::RacketLabel | Self::OcamlLabel => label_test(&values),
            Self::HaskellLeading | Self::RacketLeading | Self::OcamlLeading => {
                leading_test(&values)
            },
            Self::HaskellSeparator | Self::RacketSeparator | Self::OcamlSeparator => {
                separator_test(&values)
            },
            Self::OcamlPage | Self::RacketPage | Self::HaskellPage => page_test(&values),
            Self::HaskellColumn | Self::RacketColumn | Self::OcamlColumn => column_test(&values),
            Self::OcamlSymbol => symbol_test(&values),
            Self::HaskellLine | Self::OcamlLine | Self::RacketLine => extent_test(&values),
            Self::HaskellPair | Self::OcamlPair | Self::RacketPair => metadata_test(self, &values),
            Self::HaskellWidth | Self::OcamlWidth | Self::RacketWidth => {
                let [limit] = operands.as_slice() else {
                    return Err(invalid("expected one decimal conversion limit"));
                };
                Ok(format!("  {limit}"))
            },
            Self::HaskellJson | Self::OcamlJson | Self::RacketJson | Self::RustJson => {
                let [limit, first, second] = operands.as_slice() else {
                    return Err(invalid("expected a depth limit and two JSON guards"));
                };
                let order = json_order(first, second)?;
                Ok(format!("  ⟨{limit}, {order}⟩"))
            },
            Self::HaskellDelivery => {
                let [debit, end] = operands.as_slice() else {
                    return Err(invalid("expected a charge and response terminator"));
                };
                let value = end.parse::<u32>().map_err(|err| invalid(err.to_string()))?;
                char::from_u32(value).ok_or_else(|| invalid("invalid response terminator"))?;
                Ok(format!("  ⟨{debit}, Char.ofNat {end}⟩"))
            },
            Self::Haskell => Ok(format!("  chars.all [{values}].contains")),
            Self::RacketHex => {
                let [decimal, upper, lower] = operands.as_slice() else {
                    return Err(invalid("expected three hexadecimal range endpoints"));
                };
                Ok(format!("  ⟨{decimal}, {upper}, {lower}⟩"))
            },
            Self::Racket => Ok(format!(
                "  decide (skipChars [{values}] chars 0 = chars.length)"
            )),
            Self::OcamlLoop | Self::RacketLoop => {
                let [total, delimiter, limit] = operands.as_slice() else {
                    return Err(invalid("expected total, delimiter, and line bound"));
                };
                delimiter
                    .parse::<u8>()
                    .map_err(|error| invalid(error.to_string()))?;
                Ok(format!("  ⟨{total}, {delimiter}, {limit}⟩"))
            },
            Self::Ocaml => Ok(format!("  bytes.all [{values}].contains")),
        }
    }

    fn counterexample(self, report: &str) -> bool {
        match self {
            Self::OcamlPage | Self::RacketPage | Self::HaskellPage => {
                report.contains("is not definitionally equal") && report.contains("VerticalPage")
            },
            Self::HaskellColumn
            | Self::RacketColumn
            | Self::OcamlColumn
            | Self::HaskellHeading
            | Self::OcamlHeading
            | Self::RacketHeading => {
                report.contains("omega could not prove the goal")
                    && report.contains("a possible counterexample")
            },
            Self::HaskellSpreads | Self::RacketSpreads | Self::OcamlSpreads | Self::OcamlSymbol => {
                report.contains("unsolved goals") && report.contains("⊢ False")
            },
            Self::HaskellLine | Self::OcamlLine | Self::RacketLine => {
                report.contains("SavedMeasure.dimension")
                    && report.contains("SavedMeasure.extent")
                    && report.contains("same_measure")
            },
            Self::HaskellChunks => {
                report.contains("is false") || report.contains("a possible counterexample")
            },
            Self::Racket => {
                report.contains("is false")
                    && report.contains("UInt8.toNat 9")
                    && report.contains("Char.ofNat 12")
            },
            Self::Haskell
            | Self::HaskellDelivery
            | Self::HaskellJson
            | Self::HaskellWidth
            | Self::HaskellPair
            | Self::HaskellLabel
            | Self::HaskellLeading
            | Self::HaskellSeparator
            | Self::OcamlPair
            | Self::OcamlLabel
            | Self::OcamlLeading
            | Self::OcamlSeparator
            | Self::RacketPair
            | Self::RacketLabel
            | Self::RacketLeading
            | Self::RacketSeparator
            | Self::OcamlJson
            | Self::OcamlWidth
            | Self::RacketJson
            | Self::RacketWidth
            | Self::RustJson
            | Self::OcamlLoop
            | Self::RacketLoop
            | Self::RacketHex => report.contains("is false"),
            Self::Ocaml => {
                report.contains("unsolved goals")
                    && report.contains("x = 12")
                    && report.contains("a = 9")
            },
        }
    }

    fn theorem_error(self, program: &str, report: &str) -> bool {
        program
            .lines()
            .zip(1..)
            .skip_while(|(line, _)| !line.starts_with(self.definition().2))
            .take_while(|(line, _)| !line.is_empty())
            .any(|(_, number)| {
                let prefix = format!("Wire.lean:{number}:");
                report
                    .lines()
                    .any(|line| line.starts_with(&prefix) && line.contains(": error:"))
            })
    }

    /// Replace only the expression under the original theorem and keep its statement and proof intact.
    pub(crate) fn check(self, directory: &Path, output: &str, outcome: Outcome) -> io::Result<()> {
        let (_, header, _) = self.definition();
        let (_, tail) = SOURCE
            .split_once(header)
            .ok_or_else(|| invalid("missing reader definition"))?;
        let (original, _) = tail
            .split_once('\n')
            .ok_or_else(|| invalid("missing reader expression"))?;
        let term = self.expression(output)?;
        let source = SOURCE.replacen(
            &format!("{header}{original}"),
            &format!("{header}{term}"),
            1,
        );
        if (SOURCE == source) != matches!(outcome, Outcome::Accepted) {
            return Err(invalid("native expression and model disagree"));
        }
        write::file(&directory.join("Wire.lean"), source.as_bytes())?;
        let arguments = [
            "env",
            "lean",
            "-DautoImplicit=false",
            "-DrelaxedAutoImplicit=false",
            "-DwarningAsError=true",
            "Wire.lean",
        ]
        .map(OsStr::new);
        let checked = process::verifier(
            directory,
            OsStr::new("lake"),
            &arguments,
            &[
                "LEAN_PATH",
                "LEAN_SRC_PATH",
                "LAKE_PACKAGES_DIR",
                "ELAN_TOOLCHAIN",
            ],
        )?;
        let report = checked.stdout_text()?;
        let expected = match outcome {
            Outcome::Accepted => checked.succeeded() && report.is_empty(),
            Outcome::Counterexample => {
                checked.code == Some(1)
                    && self.theorem_error(&source, report)
                    && self.counterexample(report)
            },
        };
        if !expected || !checked.stderr.is_empty() {
            return Err(invalid(format!(
                "reader proof failed: {report}{}",
                checked.stderr_text()?
            )));
        }
        Ok(())
    }
}
