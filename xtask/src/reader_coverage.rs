// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Run disjoint sets of reader tests under the same coverage instrumentation.

use std::{ffi::OsStr, io};

use crate::{Gate, process, shared};

pub(crate) const GATE: Gate = Gate {
    name: "reader-coverage",
    purpose: "the selected reader tests contributed to coverage",
    reference: "CONTRIBUTING.md",
    run,
};

const MODULES: [&str; 3] = [
    "lean::tests::",
    "haskell_proof::tests::",
    "reference_tab_proof::tests::",
];

fn usage() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "expected reader-coverage run PART TOTAL",
    )
}

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let [mode, part, total] = arguments else {
        return Err(usage());
    };
    let part = part.parse::<usize>().map_err(|_| usage())?;
    let total = total.parse::<usize>().map_err(|_| usage())?;
    if mode != "run" || !(1..=total).contains(&part) {
        return Err(usage());
    }
    let mut filters = vec!["--list"];
    filters.extend(MODULES);
    let tests = run_tests(&filters, &[])?;
    let names = inventory(&tests)?;
    let selected = names
        .into_iter()
        .skip(part.saturating_sub(1))
        .step_by(total)
        .collect::<Vec<_>>();
    if selected.is_empty() {
        return Err(io::Error::other("empty reader partition"));
    }
    let mut command = vec!["--test-threads=1", "--nocapture", "--exact"];
    command.extend(&selected);
    let profile = format!("readers-{part}-of-{total}.profraw");
    let variable = ("LLVM_PROFILE_FILE_NAME", OsStr::new(&profile));
    let output = run_tests(&command, &[variable])?;
    print!("{output}");
    let summary = format!("test result: ok. {} passed;", selected.len());
    if !output.lines().any(|line| line.starts_with(&summary)) {
        return Err(io::Error::other("incomplete reader test run"));
    }
    Ok(Vec::new())
}

fn inventory(list: &str) -> io::Result<Vec<&str>> {
    let mut names = list
        .lines()
        .filter_map(|line| line.strip_suffix(": test"))
        .collect::<Vec<_>>();
    names.sort_unstable();
    for prefix in MODULES {
        if !names.iter().any(|name| name.starts_with(prefix)) {
            return Err(io::Error::other(format!("missing tests for {prefix}")));
        }
    }
    let summary = format!("{} tests, 0 benchmarks", names.len());
    if list.trim_end().lines().next_back() != Some(summary.as_str())
        || names.windows(2).any(|pair| pair.first() == pair.last())
        || names
            .iter()
            .any(|name| !MODULES.iter().any(|prefix| name.starts_with(prefix)))
    {
        return Err(io::Error::other("inconsistent reader inventory"));
    }
    Ok(names)
}

fn run_tests(arguments: &[&str], environment: &[(&str, &OsStr)]) -> io::Result<String> {
    let root = shared::workspace_root()?;
    let command = "llvm-cov --locked -p xtask --lib --no-report -- --ignored";
    let args = command
        .split_whitespace()
        .chain(arguments.iter().copied())
        .map(OsStr::new)
        .collect::<Vec<_>>();
    let result = process::cargo(&root, &args, environment)?;
    eprint!("{}", result.stderr_text()?);
    if !result.succeeded() {
        return Err(io::Error::other(format!(
            "reader tests failed: {}",
            result.stdout_text()?
        )));
    }
    String::from_utf8(result.stdout).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::inventory;

    #[test]
    fn the_inventory_covers_each_module_without_losing_or_repeating_a_test() {
        let listing = "lean::tests::a: test\nhaskell_proof::tests::b: test\nreference_tab_proof::tests::c: test\n\n3 tests, 0 benchmarks\n";
        assert_eq!(
            inventory(listing).expect("all modules"),
            [
                "haskell_proof::tests::b",
                "lean::tests::a",
                "reference_tab_proof::tests::c"
            ]
        );
        for broken in [
            listing.replace("3 tests", "4 tests"),
            listing.replace("3 tests, 0 benchmarks", ""),
            listing.replace("lean::tests::a", "other::tests::a"),
            listing.replace("lean::tests::a: test\n", ""),
            format!(
                "lean::tests::a: test\n{}",
                listing.replace("3 tests", "4 tests")
            ),
            format!(
                "other::tests::d: test\n{}",
                listing.replace("3 tests", "4 tests")
            ),
        ] {
            assert_eq!(
                inventory(&broken).err().map(|error| error.kind()),
                Some(std::io::ErrorKind::Other),
                "incomplete or ambiguous inventory"
            );
        }
    }
}
