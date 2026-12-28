// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    ConstructKind, Paragraph, Style, class_of_cluster_with_style, is_formula_operand_class,
    quarter_inline_size, sign_class,
};

/// The widest formula around both characters determines their spacing under §3.7.4.
/// Only a formula spanning the paragraph adds a quarter em between a symbol and an operand.
/// The visit starts at the innermost construct.
pub(super) fn formula_boundary_space_after(
    paragraph: &Paragraph,
    style: &Style,
    ordinal: usize,
) -> Option<i32> {
    let clusters = paragraph.text.clusters();
    let following = ordinal.checked_add(1)?;
    let boundary = clusters.get(ordinal)?.range().end;
    let mut widest = None;
    paragraph.visit_constructs_containing(ordinal, |_, construct| {
        if let ConstructKind::Formula(range) = construct.structure() {
            if boundary < range.end {
                widest = Some(range.clone());
            }
        }
    });
    if widest?.len() < paragraph.text.source().len() {
        return Some(0);
    }
    let symbol = [(ordinal, following), (following, ordinal)]
        .into_iter()
        .find(|&(symbol, operand)| {
            sign_class(paragraph, symbol) == Some(crate::spec::MATH_SYMBOL)
                && is_formula_operand(paragraph, style, operand)
        })
        .and_then(|(symbol, _)| clusters.get(symbol));
    Some(symbol.map_or(0, |symbol| quarter_inline_size(paragraph, symbol)))
}

/// A math symbol or operator can't also serve as an operand, even in a cluster with more than one scalar.
fn is_formula_operand(paragraph: &Paragraph, style: &Style, ordinal: usize) -> bool {
    sign_class(paragraph, ordinal).is_none()
        && is_formula_operand_class(class_of_cluster_with_style(paragraph, style, ordinal))
}
