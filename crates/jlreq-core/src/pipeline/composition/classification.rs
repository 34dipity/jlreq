// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::super::ruby::{class_from_construct, listed_class_of_cluster};
use super::{Fact, Paragraph, Style, class_of_cluster_with_style};

/// Record the class of an occurrence as [ADR 0008](https://github.com/34dipity/jlreq/blob/main/docs/adr/0008-classification-is-a-function-of-an-occurrence.md) describes.
/// The class reflects the rules for ambiguous contexts, unlisted code points, compatibility ideographs, grouped numerals, and advances.
/// Only a change of class needs both the construct and the class from the code point.
pub(super) fn cluster_classification(paragraph: &Paragraph, style: &Style, ordinal: usize) -> Fact {
    let class = class_of_cluster_with_style(paragraph, style, ordinal);
    let (construct, listed) = class_from_construct(paragraph, ordinal)
        .and_then(|(construct, _)| {
            let listed = listed_class_of_cluster(paragraph, Some(style), ordinal)?;
            (listed != class).then_some((construct, listed))
        })
        .unzip();
    Fact::ClusterClassified {
        ordinal,
        class,
        listed,
        construct,
    }
}
