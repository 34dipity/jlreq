// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Run finite products only after the reviewed inputs and observations agree.

use std::{ffi::OsStr, io, path::Path};

use crate::{process, shared};

use super::domains::{Domains, Product};

fn require(output: &process::Finished, command: &str) -> io::Result<()> {
    print!("{}", output.stdout_text()?);
    eprint!("{}", output.stderr_text()?);
    if output.succeeded() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{command} failed")))
    }
}

fn recipe(name: &str) -> io::Result<()> {
    require(
        &process::program(Path::new("just"), &[OsStr::new(name)])?,
        name,
    )
}

fn tests(rule: &str, options: &[&str]) -> io::Result<()> {
    let prefix = [
        "nextest",
        "run",
        "--locked",
        "--no-tests=fail",
        "--ignore-default-filter",
    ];
    let args = prefix
        .iter()
        .chain(options)
        .map(OsStr::new)
        .collect::<Vec<_>>();
    let output = process::cargo(
        &shared::workspace_root()?,
        &args,
        &[("JLREQ_MEASURE_RULE", OsStr::new(rule))],
    )?;
    require(&output, &format!("just conform-exhaustive '{rule}'"))
}

pub(super) fn run(domains: &Domains, rule: &str) -> io::Result<()> {
    let product = domains.product(rule);
    if !rule.is_empty() && product.is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("no observable rule {rule:?} in docs/design/rule-domains.tsv"),
        ));
    }
    tests(
        rule,
        &[
            "-p",
            "jlreq-conformance",
            "--test",
            "suite_soundness",
            "--",
            "--ignored",
            "--exact",
            "products::selected_measurements",
        ],
    )?;
    match product {
        None => {
            recipe("conform-styles")?;
            recipe("conform-tables")?;
            recipe("conform-sentences")?;
            recipe("conform-expansion")?;
            recipe("conform-marks")?;
            recipe("conform-jidori")?;
            recipe("conform-alignment")?;
            recipe("conform-ruby")?;
            recipe("conform-orientation")?;
            recipe("conform-tabs")?;
            constructs(rule)?;
            search(rule)
        },
        Some(Product::Expansion) => {
            recipe("conform-tables")?;
            recipe("conform-expansion")
        },
        Some(Product::Classification) if rule == "3.9.2" => {
            recipe("conform-tables")?;
            recipe("conform-marks")
        },
        Some(
            Product::Spacing | Product::Breaks | Product::Classification | Product::Adjustment,
        ) => recipe("conform-tables"),
        Some(Product::Constructs) => constructs(rule),
        Some(Product::Search) => search(rule),
        Some(Product::Paragraph) => {
            recipe("conform-jidori")?;
            recipe("conform-alignment")?;
            search(rule)
        },
        Some(Product::Sentence) => recipe("conform-sentences"),
        Some(Product::Tab) => recipe("conform-tabs"),
        Some(Product::Orientation) => recipe("conform-orientation"),
        Some(Product::Ruby) => {
            recipe("conform-ruby")?;
            recipe("conform-marks")
        },
    }
}

fn constructs(rule: &str) -> io::Result<()> {
    recipe("conform-sublines")?;
    tests(rule, &["-p", "jlreq-core", "--test", "construct_ranges"])
}

fn search(rule: &str) -> io::Result<()> {
    tests(rule, &["-p", "jlreq-core", "--test", "page_search"])
}
