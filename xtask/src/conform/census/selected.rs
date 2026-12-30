// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compare one registered group without changing the full census inputs.

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use super::{OUTPUT, capture, invalid, kinds};
use crate::engines::{SAMPLE, commands};
use crate::{Gate, process, write};

pub(crate) const GATE: Gate = Gate {
    name: "census-engine",
    purpose: "the selected engine agrees with the Rust sample",
    reference: "docs/design/conformance.md",
    run,
};

fn run(args: &[String]) -> io::Result<Vec<String>> {
    let [name, kind, probe] = args else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: census-engine ENGINE KIND PROBE",
        ));
    };
    let manifest = commands::named(name)?;
    let registry = process::program(Path::new(probe), &[OsStr::new("kinds")])?;
    if !registry.succeeded() {
        return Err(io::Error::other(format!(
            "{probe} kinds failed: {}",
            registry.stderr_text()?
        )));
    }
    if !kinds(registry.stdout_text()?)?.contains(&kind.as_str()) {
        return Err(invalid(format!("unknown census kind {kind:?}")));
    }
    commands::recipe(&manifest.build)?;
    let engines = [
        format!("{}={}", SAMPLE.label, SAMPLE.executable),
        format!("{}={}", manifest.label, manifest.executable),
    ];
    super::engines::parse(&engines)?;
    let directory = format!("{OUTPUT}/selected/{name}");
    let lease = write::Reservation::acquire(Path::new(&directory).join("running"))?;
    let requests = format!("{directory}/{kind}.requests.ndjson");
    let rust = format!("{directory}/{kind}.rust.raw");
    let peer = format!("{directory}/{kind}.{name}.raw");
    let report = format!("{OUTPUT}/{kind}.{name}.diff");
    let input = Path::new(&requests);
    capture(probe, &["generate", kind], None, input)?;
    capture(&manifest.executable, &[], Some(input), Path::new(&peer))?;
    capture(SAMPLE.executable, &[], Some(input), Path::new(&rust))?;
    lease.check()?;
    super::run(&[requests, rust, peer, report])
}
