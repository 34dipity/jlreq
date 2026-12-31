// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keep release preparation and the checks before publication on the same workspace version.

pub(crate) mod archives;
pub(crate) mod notes;
pub(crate) mod semver;

pub(crate) const PRODUCTS: [&str; 3] = ["jlreq-core", "jlreq", "jlreq-conformance"];
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

pub(crate) fn valid_date(date: &str) -> bool {
    let mut parts = date.split('-');
    let digits = |field: Option<&str>, width: usize| {
        field
            .filter(|text| text.len() == width && text.bytes().all(|byte| byte.is_ascii_digit()))
            .map(str::parse::<u16>)
    };
    let (Some(Ok(year)), Some(Ok(month)), Some(Ok(day))) = (
        digits(parts.next(), 4),
        digits(parts.next(), 2),
        digits(parts.next(), 2),
    ) else {
        return false;
    };
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return false,
    };
    parts.next().is_none() && year >= 2000 && (1..=days).contains(&day)
}

#[cfg(test)]
mod tests {
    #[test]
    fn release_notes_rejects_bad_arguments() {
        let result =
            crate::gate("release-notes").map(|gate| (gate.run)(&["2026-02-29".to_owned()]));
        assert!(
            matches!(result, Some(Err(error)) if error.kind() == std::io::ErrorKind::InvalidInput && error.to_string().contains("2026-02-29"))
        );
    }

    #[test]
    fn release_state_rejects_bad_arguments() {
        let result = crate::gate("release-state").map(|gate| (gate.run)(&["bad".to_owned()]));
        assert!(
            matches!(result, Some(Err(error)) if error.kind() == std::io::ErrorKind::InvalidInput)
        );
    }

    #[test]
    fn release_semver_rejects_bad_arguments() {
        let result = crate::gate("release-semver").map(|gate| (gate.run)(&["bad".to_owned()]));
        assert!(
            matches!(result, Some(Err(error)) if error.kind() == std::io::ErrorKind::InvalidInput)
        );
    }
}
