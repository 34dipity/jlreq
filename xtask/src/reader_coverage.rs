// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Run disjoint sets of reader tests under the same coverage instrumentation.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use crate::{Gate, process, shared, write};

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
        "expected reader-coverage run PART TOTAL or reader-coverage merge TOTAL",
    )
}

fn number(value: &str) -> io::Result<usize> {
    value.parse::<usize>().map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} ({value:?}: {error})", usage()),
        )
    })
}

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    if let [action, count] = arguments
        && action == "merge"
    {
        let total = number(count)?;
        if total == 0 {
            return Err(usage());
        }
        let target = process::environment("CARGO_TARGET_DIR")
            .map_or_else(|| PathBuf::from("target"), PathBuf::from);
        let destination = process::environment("CARGO_LLVM_COV_TARGET_DIR")
            .map_or_else(|| target.join("llvm-cov-target"), PathBuf::from);
        combine(
            &inventory(&listing()?)?,
            total,
            &target.join("reader-parts"),
            &destination,
        )?;
        return Ok(Vec::new());
    }
    let [mode, part, total] = arguments else {
        return Err(usage());
    };
    let part = number(part)?;
    let total = number(total)?;
    if mode != "run" || !(1..=total).contains(&part) {
        return Err(usage());
    }
    let tests = listing()?;
    let names = inventory(&tests)?;
    let selected = selection(&names, part, total)?;
    let mut command = vec!["--test-threads=1", "--nocapture", "--exact"];
    command.extend(&selected);
    let profile = profile(part, total, &selected);
    let variable = ("LLVM_PROFILE_FILE_NAME", OsStr::new(&profile));
    let output = run_tests(&command, &[variable])?;
    print!("{output}");
    let summary = format!("test result: ok. {} passed;", selected.len());
    if !output.lines().any(|line| line.starts_with(&summary)) {
        return Err(io::Error::other("incomplete reader test run"));
    }
    Ok(Vec::new())
}

fn listing() -> io::Result<String> {
    let mut filters = vec!["--list"];
    filters.extend(MODULES);
    run_tests(&filters, &[])
}

fn selection<'a>(names: &[&'a str], part: usize, total: usize) -> io::Result<Vec<&'a str>> {
    if !(1..=total).contains(&part) || total > names.len() {
        return Err(usage());
    }
    Ok(names
        .iter()
        .copied()
        .skip(part.checked_sub(1).ok_or_else(usage)?)
        .step_by(total)
        .collect())
}

fn profile(part: usize, total: usize, selected: &[&str]) -> String {
    let digest = crate::generate::sha256(selected.join("\n").as_bytes());
    format!("readers-{part}-of-{total}-{digest}.profraw")
}

fn combine(names: &[&str], total: usize, incoming: &Path, destination: &Path) -> io::Result<()> {
    let received = fs::read_dir(incoming)?.try_fold(0usize, |count, entry| {
        entry?;
        count
            .checked_add(1)
            .ok_or_else(|| io::Error::other("too many reader profiles"))
    })?;
    if total == 0 || received != total {
        return Err(io::Error::other(format!(
            "expected {total} reader profiles, found {received}"
        )));
    }
    let mut files = Vec::new();
    for part in 1..=total {
        let file = profile(part, total, &selection(names, part, total)?);
        let metadata = fs::symlink_metadata(incoming.join(&file))?;
        if !metadata.is_file() || metadata.len() == 0 {
            return Err(io::Error::other(format!("invalid reader profile {file}")));
        }
        files.push(file);
    }
    for file in files {
        let mut source = fs::File::open(incoming.join(&file))?;
        io::copy(&mut source, &mut write::new_file(&destination.join(file))?)?;
    }
    println!("Combined {total} reader profiles for {} tests", names.len());
    Ok(())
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
            let cause = inventory(&broken).expect_err("incomplete or ambiguous inventory");
            assert_eq!(cause.kind(), std::io::ErrorKind::Other);
        }
    }

    #[test]
    fn all_parts_reconstruct_the_sorted_inventory_once() {
        let names = (1..=138)
            .map(|n| format!("test_{n:03}"))
            .collect::<Vec<_>>();
        let names = names.iter().map(String::as_str).collect::<Vec<_>>();
        for total in [1, 2, 3, 12, 137, 138] {
            let mut union = Vec::new();
            for part in 1..=total {
                let selected = super::selection(&names, part, total).expect("a nonempty part");
                let expected = names
                    .iter()
                    .copied()
                    .zip((1..=total).cycle())
                    .filter_map(|(name, index)| (part == index).then_some(name))
                    .collect::<Vec<_>>();
                assert_eq!(selected, expected);
                union.extend(selected);
            }
            union.sort_unstable();
            assert_eq!(union, names);
        }
        for (part, total) in [(0, 12), (1, 0), (13, 12), (1, 139)] {
            super::selection(&names, part, total).expect_err("empty or invalid part");
        }
    }

    #[test]
    fn the_combined_report_requires_a_fresh_profile_for_each_part() {
        let scratch = crate::write::Scratch::empty("reader-profiles").expect("fixture");
        let source = scratch.path().join("source");
        let target = scratch.path().join("report");
        crate::write::directory(&target).expect("fixture");
        let names = ["a", "b", "c"];
        let first = super::profile(1, 2, &["a", "c"]);
        let second = super::profile(2, 2, &["b"]);
        let combine = |inventory: &[&str]| super::combine(inventory, 2, &source, &target);

        crate::write::file(&source.join(&first), b"first").expect("fixture");
        let missing = combine(&names).expect_err("missing part");
        assert_eq!(missing.to_string(), "expected 2 reader profiles, found 1");
        crate::write::file(&source.join(&second), b"").expect("fixture");
        combine(&names).expect_err("empty part");
        crate::write::file(&source.join(&second), b"second").expect("fixture");
        combine(&["a", "d", "e"]).expect_err("part for different tests");
        assert_eq!(std::fs::read_dir(&target).expect("empty report").count(), 0);
        combine(&names).expect("fixture");
        combine(&names).expect_err("stale report");
        assert_eq!(
            std::fs::read(target.join(&first)).expect("combined profile"),
            b"first"
        );
        assert_eq!(
            std::fs::read(target.join(&second)).expect("combined profile"),
            b"second"
        );
        crate::write::file(&source.join("extra.profraw"), b"surplus").expect("fixture");
        super::combine(&names, 2, &source, scratch.path()).expect_err("extra profile");
    }
}
