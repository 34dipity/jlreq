// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    FontVariation, LayoutError, MAX_UNITS_26_6, OpenTypeFeature, OptionKind, malformed, number,
    tag_of,
};

fn assignment<'a>(text: &'a str, error: &'static str) -> Result<(&'a str, &'a str), LayoutError> {
    let (tag, value) = text
        .split_once(['=', ':'])
        .ok_or_else(|| malformed(error))?;
    Ok((tag.trim(), value))
}

pub(super) fn feature_of(text: &str) -> Result<OpenTypeFeature, LayoutError> {
    let (tag, value) = assignment(text, "a feature is not `tag=value`")?;
    Ok(OpenTypeFeature {
        tag: tag_of(tag)?,
        value: number(value)?,
    })
}

pub(super) fn variation_of(text: &str) -> Result<FontVariation, LayoutError> {
    let (tag, value) = assignment(text, "a variation is not `tag=value`")?;
    let value = variation_value(value)?;
    Ok(FontVariation {
        tag: tag_of(tag)?,
        value,
    })
}

pub(super) fn variation_value(text: &str) -> Result<i32, LayoutError> {
    let value = number::<i32>(text)?;
    if !(-MAX_UNITS_26_6..=MAX_UNITS_26_6).contains(&value) {
        return Err(LayoutError::invalid_option(
            OptionKind::Variation,
            "value must be representable in 26.6 fixed point",
        ));
    }
    Ok(value)
}
