// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::string::String;
#[cfg(all(test, jlreq_lean_vectors))]
use alloc::vec::Vec;
#[cfg(all(test, jlreq_lean_vectors))]
use core::fmt::Debug;
use core::fmt::{Display, Formatter};
#[cfg(all(test, jlreq_lean_vectors))]
use core::str::FromStr;

#[cfg(all(test, jlreq_lean_vectors))]
use crate::model::{Cluster, Frame, ShapedText, Size};
#[cfg(all(test, jlreq_lean_vectors))]
use crate::style::{GroupRubyDistribution, Remainder};

#[cfg(kani)]
mod kani_laws;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct VectorError {
    pub(super) line: usize,
    pub(super) context: &'static str,
    pub(super) token: String,
    reason: String,
}

impl Display for VectorError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> core::fmt::Result {
        write!(
            formatter,
            "line {}, {} token {:?}: {}",
            self.line, self.context, self.token, self.reason
        )
    }
}

impl core::error::Error for VectorError {}

#[derive(Debug, Clone, Copy)]
pub(super) struct VectorLine<'a> {
    pub(super) number: usize,
    pub(super) text: &'a str,
}

#[cfg(all(test, jlreq_lean_vectors))]
#[derive(Clone, Copy)]
pub(super) struct VectorText<'a> {
    pub(super) character: char,
    pub(super) advances: &'a [i32],
    pub(super) em: i32,
}

impl VectorLine<'_> {
    pub(super) fn error(
        &self,
        context: &'static str,
        token: &str,
        reason: impl Display,
    ) -> VectorError {
        VectorError {
            line: self.number,
            context,
            token: String::from(token),
            reason: alloc::format!("{reason}"),
        }
    }

    pub(super) fn require<T>(
        &self,
        context: &'static str,
        value: Option<T>,
        reason: &str,
    ) -> Result<T, VectorError> {
        value.ok_or_else(|| self.error(context, self.text, reason))
    }

    pub(super) fn distance(
        &self,
        context: &'static str,
        from: i64,
        to: i64,
    ) -> Result<i64, VectorError> {
        self.require(context, to.checked_sub(from), "i64 difference overflow")
    }
}

#[cfg(all(test, jlreq_lean_vectors))]
impl<'a> VectorLine<'a> {
    pub(super) fn equal<T>(
        &self,
        actual: &T,
        expected: &T,
        reason: impl Display,
    ) -> Result<(), VectorError>
    where
        T: Debug + PartialEq,
    {
        if actual == expected {
            Ok(())
        } else {
            Err(self.error(
                "comparison",
                self.text,
                alloc::format!("{reason}: actual {actual:?}, expected {expected:?}"),
            ))
        }
    }

    pub(super) fn fields<const N: usize>(&self) -> Result<[&'a str; N], VectorError> {
        self.text
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|fields: Vec<&str>| {
                self.error(
                    "row",
                    self.text,
                    alloc::format!("expected {N} fields, found {}", fields.len()),
                )
            })
    }

    pub(super) fn number<T>(&self, context: &'static str, token: &str) -> Result<T, VectorError>
    where
        T: FromStr,
        T::Err: Display,
    {
        token
            .parse()
            .map_err(|error| self.error(context, token, error))
    }

    pub(super) fn numbers<T>(
        &self,
        context: &'static str,
        field: &str,
    ) -> Result<Vec<T>, VectorError>
    where
        T: FromStr,
        T::Err: Display,
    {
        Self::items(field)
            .into_iter()
            .map(|token| self.number(context, token))
            .collect()
    }

    pub(super) fn items(field: &str) -> Vec<&str> {
        if field == "none" {
            Vec::new()
        } else {
            field.split(',').collect()
        }
    }

    pub(super) fn remainder(&self, field: &str) -> Result<Remainder, VectorError> {
        match field {
            "leading" => Ok(Remainder::Leading),
            "trailing" => Ok(Remainder::Trailing),
            _ => Err(self.error("remainder", field, "expected leading or trailing")),
        }
    }

    pub(super) fn distribution(&self, field: &str) -> Result<GroupRubyDistribution, VectorError> {
        match field {
            "jis" => Ok(GroupRubyDistribution::Jis),
            "flush" => Ok(GroupRubyDistribution::Flush),
            _ => Err(self.error("distribution", field, "expected jis or flush")),
        }
    }

    pub(super) fn flag(&self, context: &'static str, field: &str) -> Result<bool, VectorError> {
        match field {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(self.error(context, field, "expected true or false")),
        }
    }

    pub(super) fn sum(
        &self,
        context: &'static str,
        values: impl IntoIterator<Item = i64>,
    ) -> Result<i64, VectorError> {
        values.into_iter().try_fold(0_i64, |sum, value| {
            self.require(context, sum.checked_add(value), "i64 sum overflow")
        })
    }

    pub(super) fn shaped(
        &self,
        context: &'static str,
        text: VectorText<'_>,
    ) -> Result<ShapedText, VectorError> {
        let VectorText {
            character,
            advances,
            em,
        } = text;
        let bytes = character.len_utf8();
        let total = self.require(
            context,
            advances.len().checked_mul(bytes),
            "source length overflow",
        )?;
        let mut source = String::new();
        source
            .try_reserve_exact(total)
            .map_err(|error| self.error(context, self.text, error))?;
        source.extend(core::iter::repeat_n(character, advances.len()));
        let clusters = advances
            .iter()
            .enumerate()
            .map(|(ordinal, advance)| {
                let start = self.require(
                    context,
                    ordinal.checked_mul(bytes),
                    "cluster start overflow",
                )?;
                let end =
                    self.require(context, start.checked_add(bytes), "cluster end overflow")?;
                Ok(Cluster::new(
                    start..end,
                    crate::axis::InlineExtent::from_units(*advance),
                ))
            })
            .collect::<Result<Vec<_>, VectorError>>()?;
        ShapedText::new(
            source,
            Size::square(em).map_err(|error| self.error("size", &alloc::format!("{em}"), error))?,
            Frame::FullEm,
            clusters,
        )
        .map_err(|error| self.error(context, self.text, error))
    }
}

#[cfg(all(test, jlreq_lean_vectors))]
pub(super) fn rows<'a>(
    vectors: &'a str,
    columns: &str,
    least: usize,
) -> Result<Vec<VectorLine<'a>>, VectorError> {
    const FIRST_DATA_LINE: usize = 2;
    let mut lines = vectors.lines();
    let Some(header_text) = lines.next() else {
        return Err(VectorLine {
            number: 1,
            text: "",
        }
        .error("header", "", "missing vector header"));
    };
    let header = VectorLine {
        number: 1,
        text: header_text,
    };
    if header.text != columns {
        return Err(header.error(
            "header",
            header.text,
            alloc::format!("expected {columns:?}"),
        ));
    }
    let rows: Vec<_> = (FIRST_DATA_LINE..)
        .zip(lines)
        .map(|(number, text)| VectorLine { number, text })
        .collect();
    if rows.len() <= least {
        return Err(header.error(
            "row count",
            header.text,
            alloc::format!("expected more than {least} rows, found {}", rows.len()),
        ));
    }
    Ok(rows)
}

#[test]
fn lean_vector_comparison_reports_differences_and_accepts_matches() {
    let row = VectorLine {
        number: 29,
        text: "1\t2",
    };
    row.equal(&1_i32, &1_i32, "matching vector answers")
        .expect("matching vector answers succeed");
    let error = row
        .equal(&1_i32, &2_i32, "different vector answers")
        .expect_err("different vector answers must fail");
    assert_eq!(
        (error.line, error.context, error.token.as_str()),
        (29, "comparison", "1\t2")
    );
    assert_eq!(
        alloc::format!("{error}"),
        "line 29, comparison token \"1\\t2\": different vector answers: actual 1, expected 2"
    );
}

#[test]
fn malformed_lean_vector_tokens_keep_their_location() {
    let row = VectorLine {
        number: 17,
        text: "invalid\tvalue",
    };
    for (context, token) in [
        ("number", "invalid"),
        ("number", ""),
        ("number", "2147483648"),
    ] {
        let error = row
            .number::<i32>(context, token)
            .expect_err("invalid integer must be rejected");
        assert_eq!(
            (error.line, error.context, error.token.as_str()),
            (17, context, token)
        );
    }
    assert_eq!(row.fields::<3>().expect_err("missing field").context, "row");
    assert_eq!(
        row.numbers::<i32>("reading", "1,,2")
            .expect_err("empty number")
            .context,
        "reading"
    );
    assert_eq!(
        row.remainder("unknown")
            .expect_err("unknown remainder")
            .context,
        "remainder"
    );
    assert_eq!(
        row.distribution("unknown")
            .expect_err("unknown distribution")
            .context,
        "distribution"
    );
    assert_eq!(
        row.flag("head", "1").expect_err("invalid flag").context,
        "head"
    );
    assert_eq!(
        row.sum("sum", [i64::MAX, 1])
            .expect_err("sum overflow")
            .context,
        "sum"
    );
    assert_eq!(
        row.distance("difference", i64::MIN, i64::MAX)
            .expect_err("difference overflow")
            .context,
        "difference"
    );
    assert_eq!(
        rows("wrong\n1", "value", 0)
            .expect_err("wrong header")
            .context,
        "header"
    );
    assert_eq!(
        rows("value", "value", 0)
            .expect_err("missing data rows")
            .context,
        "row count"
    );
}
