// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Read engine commands from the same manifests that the repository checks.

use std::ffi::OsStr;
use std::{fs, io};

use super::{Manifest, discover};
use crate::{Gate, command, environment, process, shared};

pub(crate) const AVAILABLE: Gate = Gate {
    name: "available-engines",
    purpose: "each engine with an installed toolchain passed its gate",
    reference: "CONTRIBUTING.md",
    run: available,
};

fn manifests() -> io::Result<Vec<Manifest>> {
    let root = shared::workspace_root()?;
    let paths = process::tracked_paths(&root, &[])?;
    let (found, problems) = discover(&paths, |file| fs::read_to_string(root.join(file)))?;
    if !problems.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            problems.join("\n"),
        ));
    }
    Ok(found)
}

pub(crate) fn named(name: &str) -> io::Result<Manifest> {
    manifests()?
        .into_iter()
        .find(|m| m.name == name)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("unknown engine {name:?}"),
            )
        })
}

pub(crate) fn recipe(name: &str) -> io::Result<()> {
    let status = command(OsStr::new("just"), &[OsStr::new(name)])
        .current_dir(shared::workspace_root()?)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "just {name} failed with {status}"
        )));
    }
    Ok(())
}

fn available(args: &[String]) -> io::Result<Vec<String>> {
    if !args.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: available-engines",
        ));
    }
    let path = environment("PATH").ok_or_else(|| io::Error::other("missing PATH"))?;
    for manifest in manifests()? {
        let Manifest {
            toolchain,
            gate,
            verification_stage,
            ..
        } = manifest;
        if std::env::split_paths(&path).any(|dir| dir.join(&toolchain).is_file()) {
            recipe(&gate)?;
        } else {
            println!(
                "SKIPPED {gate}: no {toolchain} on PATH (required by just {verification_stage})"
            );
        }
    }
    Ok(Vec::new())
}
