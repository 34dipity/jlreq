// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `panics` gate: a ratchet on the ways this library can abort.
//!
//! `Cargo.toml`'s lint table already forbids the panics a reader can see — `unwrap`,
//! `expect`, `panic!`, `unreachable!` — and `arithmetic_side_effects` forbids the ones an overflow can reach.
//! It does not forbid `a[i]` or `&s[a..b]`, and those panic too.
//! A layout engine embedded in a renderer that aborts the process on a slice bound is a worse failure than any wrong glyph position, so the count matters.
//!
//! Turning `clippy::indexing_slicing` on outright is not the answer, and this gate exists because it is not.
//! There are a hundred and forty-nine such sites in the layout core, and every one of them is bounded by construction — a line's own cluster range indexing that line's own cluster vector.
//! Rewriting each as `.get(i)` with a fallback would replace a loud failure with a quiet one: a default value placed where a cluster should be is a wrong layout that no diagnostic reports, which is precisely the failure mode the rest of this repository is built to prevent.
//! That trade is worth making deliberately, one site at a time, and not by flipping a lint.
//!
//! So this gate does the other useful thing: it counts them, per file, and holds the count.
//! A hundred and forty-nine sites nobody has counted is a liability; a hundred and forty-nine sites written down, where the hundred and fiftieth fails the build, is a budget.
//! The count may fall freely — that is the direction the ratchet turns — and a rise is a finding that names the file.
//!
//! `cargo run -p xtask -- panics --bless` rewrites the ledger.
//! Read the diff first: a number that went up is a new way for this library to abort someone's renderer.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use crate::process;
use crate::shared::{self, Gate};
use crate::write;

/// The name this gate is invoked by.
const NAME: &str = "panics";

/// The `panics` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: NAME,
    purpose: "no file gains a panicking index or slice that the budget does not already hold",
    reference: "docs/panic-sites.toml",
    run,
};

/// Where the budget lives.
const LEDGER: &str = "docs/panic-sites.toml";

/// The two lint messages this gate counts.
const MESSAGES: [&str; 2] = ["indexing may panic", "slicing may panic"];

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let bless = arguments.iter().any(|argument| argument == "--bless");
    if let Some(unknown) = arguments.iter().find(|argument| *argument != "--bless") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{NAME}: unknown argument `{unknown}`"),
        ));
    }
    let root = shared::workspace_root()?;
    let measured = measure(&root)?;
    if bless {
        write::file(&root.join(LEDGER), render(&measured)?.as_bytes())?;
        println!(
            "{NAME}: wrote {LEDGER}: {total} site(s) across {files} file(s)",
            total = measured.values().sum::<usize>(),
            files = measured.len()
        );
        return Ok(Vec::new());
    }
    let recorded = read(&root)?;
    let mut violations = Vec::new();
    for (file, count) in &measured {
        let budget = recorded.get(file).copied().unwrap_or(0);
        if *count > budget {
            violations.push(format!(
                "{file}: {count} panicking index/slice site(s); the budget is {budget}. Use \
                 `.get(..)` where the bound is not already a construction invariant, or \
                 raise the budget with `cargo run -p xtask -- panics --bless` and say in the \
                 commit message why the new site cannot abort"
            ));
        }
    }
    for file in recorded.keys() {
        if !measured.contains_key(file) {
            violations.push(format!(
                "{LEDGER}: budgets {file}, which no longer has any such site; run \
                 `cargo run -p xtask -- panics --bless`"
            ));
        }
    }
    println!(
        "{NAME}: {total} panicking index/slice site(s) across {files} file(s), against a budget of {budget}",
        total = measured.values().sum::<usize>(),
        files = measured.len(),
        budget = recorded.values().sum::<usize>()
    );
    Ok(violations)
}

/// Count the sites `clippy::indexing_slicing` finds, per file.
///
/// The lint is asked for rather than enabled, so that production code keeps compiling under the workspace's own lint table and this gate is the only thing that has an opinion about the count.
/// Tests are excluded: a test that indexes a fixture it just built is asserting a construction invariant out loud, which is what a test is for.
fn measure(root: &Path) -> io::Result<BTreeMap<String, usize>> {
    let arguments = [
        "clippy",
        "--quiet",
        "--color",
        "never",
        "--workspace",
        "--lib",
        "--bins",
        "--all-features",
        "--",
        "--force-warn",
        "clippy::indexing_slicing",
    ]
    .map(OsStr::new);
    let output = process::cargo(root, &arguments, &[])?;
    if !output.succeeded() {
        return Err(io::Error::other(format!(
            "cargo clippy failed:\n{}",
            output.stderr_text()?
        )));
    }
    let text = output.stderr_text()?;
    let mut counts = BTreeMap::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if !MESSAGES.iter().any(|message| line.contains(message)) {
            continue;
        }

        let Some(location) = lines.next().map(str::trim) else {
            continue;
        };
        let Some(rest) = location.strip_prefix("--> ") else {
            continue;
        };
        let Some((file, _)) = rest.split_once(':') else {
            continue;
        };
        let slot = counts.entry(file.to_owned()).or_insert(0_usize);
        *slot = slot
            .checked_add(1)
            .ok_or_else(|| io::Error::other("too many indexing sites"))?;
    }
    Ok(counts)
}

/// Read the budget, or an empty one when the ledger is absent.
fn read(root: &Path) -> io::Result<BTreeMap<String, usize>> {
    let path = root.join(LEDGER);
    if !fs::metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
        return Ok(BTreeMap::new());
    }
    let text = fs::read_to_string(path)?;
    let mut budget = BTreeMap::new();
    for (number, raw) in (1_usize..).zip(text.lines()) {
        let line = shared::before_comment(raw).trim();
        if line.is_empty() || line == "[files]" {
            continue;
        }
        let invalid = |reason: &str| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{LEDGER}:{number}: {reason}"),
            )
        };
        let (name, count) = line
            .rsplit_once('=')
            .ok_or_else(|| invalid("expected a file and count"))?;
        let file = shared::basic_string(name.trim())
            .ok_or_else(|| invalid("expected a quoted file name"))?;
        let count = count
            .trim()
            .parse::<usize>()
            .map_err(|error| invalid(&format!("invalid count: {error}")))?;
        if budget.insert(file.to_owned(), count).is_some() {
            return Err(invalid("a file occurs twice in the indexing budget"));
        }
    }
    if shared::checked_total(budget.values().copied()).is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{LEDGER}: the indexing budget exceeds the host range"),
        ));
    }
    Ok(budget)
}

/// The ledger as this gate writes it.
fn render(counts: &BTreeMap<String, usize>) -> io::Result<String> {
    let mut out = String::new();
    render_into(&mut out, counts)?;
    Ok(out)
}

fn render_into<W: fmt::Write + ?Sized>(
    out: &mut W,
    counts: &BTreeMap<String, usize>,
) -> io::Result<()> {
    serialize(out, counts)
        .map_err(|error| io::Error::other(format!("{LEDGER}: formatting failed: {error}")))
}

fn serialize<W: fmt::Write + ?Sized>(out: &mut W, counts: &BTreeMap<String, usize>) -> fmt::Result {
    write!(
        out,
        "# SPDX-FileCopyrightText: 2026 jlreq contributors\n\
         #\n\
         # {license_tag} MIT OR Apache-2.0\n\
         \n\
         # The panicking index and slice budget, written by `cargo run -p xtask -- panics --bless` and checked by `cargo run -p xtask -- panics`.\n\
         #\n\
         # Every entry is a count of `clippy::indexing_slicing` sites in one file of shipped code.\n\
         # They are bounded by construction rather than by a check, which is a real choice and not an oversight: replacing one with `.get(..)` and a fallback would put a default value where a cluster belongs and produce a wrong layout no diagnostic reports, instead of an abort a caller can see.\n\
         # The lint is consequently not enabled;\n\
         # the count is held here instead, so that the next site is a decision somebody makes rather than one that arrives unannounced.\n\
         #\n\
         # A count may fall freely.\n\
         # A rise fails the gate and names the file.\n\
         \n\
         [files]\n",
        license_tag = shared::SPDX_LICENSE_TAG,
    )?;

    for (file, count) in counts {
        writeln!(out, "\"{file}\" = {count}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fmt;

    use super::{LEDGER, render, render_into, serialize};

    #[test]
    fn an_invalid_budget_cannot_skip_or_replace_a_file() -> std::io::Result<()> {
        for entries in [
            "\"a.rs\" = invalid",
            "\"a.rs\" = 1\n\"a.rs\" = 2",
            &format!("\"a.rs\" = {}\n\"b.rs\" = 1", usize::MAX),
        ] {
            let text = format!("[files]\n{entries}\n");
            let root = crate::write::Scratch::new("invalid-budget", &[(LEDGER, &text)])?;
            let error = super::read(root.path()).expect_err("the budget must reject invalid rows");
            if error.kind() != std::io::ErrorKind::InvalidData {
                return Err(error);
            }
        }
        Ok(())
    }

    #[test]
    fn ci_counts_indexing_sites_with_color_and_denied_warnings() -> std::io::Result<()> {
        let root = crate::write::Scratch::new(
            "indexing-budget",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname = \"indexing-budget\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
                ),
                (
                    ".cargo/config.toml",
                    "[build]\nrustflags = [\"-D\", \"warnings\"]\n[term]\ncolor = \"always\"\n",
                ),
                (
                    "src/lib.rs",
                    "pub fn at(bytes: &[u8], i: usize) -> u8 { bytes[i] }\n",
                ),
            ],
        )?;
        let counts = super::measure(root.path())?;
        if !counts.values().copied().eq([1]) {
            return Err(std::io::Error::other(format!(
                "expected one site: {counts:?}"
            )));
        }
        Ok(())
    }

    struct RejectAfter {
        bytes: usize,
    }

    impl fmt::Write for RejectAfter {
        fn write_str(&mut self, value: &str) -> fmt::Result {
            self.bytes = self.bytes.checked_sub(value.len()).ok_or(fmt::Error)?;
            Ok(())
        }
    }

    #[test]
    fn serialization_preserves_sorted_ledger_bytes() -> std::io::Result<()> {
        let counts = BTreeMap::from([(String::from("z.rs"), 3), (String::from("a.rs"), 12)]);
        let actual = render(&counts)?;
        if !actual.starts_with("# SPDX-FileCopyrightText: 2026 jlreq contributors\n#\n# SPDX-License-Identifier: MIT OR Apache-2.0\n\n")
            || !actual.ends_with("[files]\n\"a.rs\" = 12\n\"z.rs\" = 3\n")
        {
            return Err(std::io::Error::other("the serialized ledger bytes changed"));
        }
        let mut serialized = String::new();
        serialize(&mut serialized, &counts).map_err(std::io::Error::other)?;
        if actual != serialized {
            return Err(std::io::Error::other(
                "the renderer differs from its serializer",
            ));
        }
        Ok(())
    }

    #[test]
    fn serialization_reports_every_rejected_prefix() -> std::io::Result<()> {
        let counts = BTreeMap::from([(String::from("a.rs"), 12), (String::from("z.rs"), 3)]);
        let written = render(&counts)?;
        for bytes in 0..written.len() {
            let error = match render_into(&mut RejectAfter { bytes }, &counts) {
                Ok(()) => {
                    return Err(std::io::Error::other(format!(
                        "a writer accepting {bytes} bytes reported a complete ledger"
                    )));
                },
                Err(error) => error,
            };
            if error.kind() != std::io::ErrorKind::Other || !error.to_string().contains(LEDGER) {
                return Err(std::io::Error::other("the ledger failure lost its context"));
            }
        }
        render_into(
            &mut RejectAfter {
                bytes: written.len(),
            },
            &counts,
        )?;
        Ok(())
    }
}
