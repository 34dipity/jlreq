// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `kani` gate: every Kani harness in the workspace is proven, and proven about something.
//!
//! A harness is a `#[kani::proof]` function in a file named `kani_laws.rs` whose parent declares it `#[cfg(kani)] mod kani_laws;`.
//! Only `cargo kani` sets `cfg(kani)`, so a harness reaches no build, no test run and no mutant.
//!
//! The runnable harness list is read from the source with `syn`.
//! Kani is run once for each crate that has a harness, on exactly those harnesses or on one part of them, and its JSON export is held to the source:
//!
//! - each harness ran once and ended `Success`;
//! - every assertion a harness labels `jlreq-law-assertion:<name>` is in the report and passed, so none went unreached;
//! - every cover a harness states is satisfied, down to the `kani::cover!(true, "jlreq-law-reached")` that ends it, so its assumptions left an input to prove the law about;
//! - no unwinding assertion failed.
//!
//! A proof is a statement about one checker, so `cargo kani` is held to Kani 0.68.0 and CBMC 6.11.0, the versions `mise.toml` and the `kani` job in `.github/workflows/release-check.yml` install.
//! A harness names no solver of its own, because a solver chosen for the code of one day can be far slower on the code of the next.
//! `RUSTFLAGS` is removed from what Kani inherits, because it is meant for the stable compiler that builds this workspace and not for the nightly one Kani brings.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, ExprCall, ExprLit, Item, ItemFn, ItemMod, Lit, Macro, Meta, Stmt};

use crate::conform::Json;
use crate::process;
use crate::shared::{self, Gate};
use crate::syntax;
use crate::write;

/// The `kani` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: "kani",
    purpose: concat!(
        "every Kani harness the source states ran once under the pinned Kani and CBMC and ",
        "succeeded, with every labeled assertion reached and passing, every cover satisfied ",
        "and no unwinding assertion failed"
    ),
    reference: "xtask/src/kani.rs",
    run,
};

/// The Kani release every proof here is a statement about.
pub(crate) const KANI_VERSION: &str = "0.68.0";

/// The CBMC release that Kani release bundles.
const CBMC_VERSION: &str = "6.11.0";

/// The one file name a harness may be written in.
const HARNESS_FILE: &str = "kani_laws.rs";

/// The module name that file makes.
const HARNESS_MODULE: &str = "kani_laws";

/// The prefix of every assertion label.
const ASSERTION: &str = "jlreq-law-assertion:";

/// The prefix of every cover label but the one that ends a harness.
const BRANCH: &str = "jlreq-law-branch:";

/// The label of the cover every harness ends with.
const REACHED: &str = "jlreq-law-reached";

/// The prefix every label shares, which is how a label in Kani's report is told from Kani's own checks.
const LABEL: &str = "jlreq-law";

/// Where each crate's export is written, as `<package>.json`.
const EXPORTS: &str = "target/kani";

/// The assertion macros whose checks Kani reports under a message this gate cannot tell from any other.
const UNLABELED: &[&str] = &[
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
];

/// One harness, as its source states it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Harness {
    /// The path Kani reports it under: its module path within its crate, then its name.
    id: String,
    /// Every `kani::assert` label in its body, in source order.
    assertions: Vec<String>,
    /// Every `kani::cover!` label in its body, in source order.
    covers: Vec<String>,
}

/// Every harness of one package.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Package {
    /// The package name, as `cargo kani -p` takes it.
    name: String,
    /// Its harnesses, file by file in path order, and within a file in the order they are written.
    harnesses: Vec<Harness>,
}

pub(crate) const MAX_SELECTED_HARNESSES: usize = 4;
const CONTAINER_TARGET: &str = "x86_64-unknown-linux-gnu";
const CONTAINER_COMPILER: &str = "rustc 1.100.0-nightly (8925ea358 2026-08-20)";

#[derive(Clone, Copy, PartialEq, Eq)]
enum ContainerPackage {
    Core,
    Xtask,
}

impl ContainerPackage {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "jlreq-core" => Some(Self::Core),
            "xtask" => Some(Self::Xtask),
            _ => None,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Core => "jlreq-core",
            Self::Xtask => "xtask",
        }
    }

    const fn source(self) -> &'static str {
        match self {
            Self::Core => "crates/jlreq-core/src/lib.rs",
            Self::Xtask => "xtask/src/lib.rs",
        }
    }
}

#[derive(PartialEq, Eq)]
pub(crate) struct SelectedHarness {
    harness: Harness,
    package: ContainerPackage,
}

pub(crate) struct ContainerProofContext<'a> {
    pub(crate) workspace: &'a str,
    pub(crate) target_directory: &'a str,
}

impl SelectedHarness {
    pub(crate) fn id(&self) -> &str {
        &self.harness.id
    }

    pub(crate) const fn package_name(&self) -> &'static str {
        self.package.name()
    }

    pub(crate) fn validate_target(&self, metadata: &str, workspace: &str) -> io::Result<()> {
        validate_container_target(metadata, workspace, self.package)
    }

    pub(crate) fn audit_export(
        &self,
        export: &str,
        context: &ContainerProofContext<'_>,
    ) -> io::Result<()> {
        let report = Json::parse(&without_fractions(export)).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid Kani export: {error:?}"),
            )
        })?;
        validate_container_report(&report, context)?;
        self.audit_report(&report)
    }

    fn audit_report(&self, report: &Json) -> io::Result<()> {
        let mut findings = Vec::new();
        audit(
            self.package.name(),
            report,
            std::slice::from_ref(&self.harness),
            &mut findings,
        );
        if findings.is_empty() {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                findings.join("\n"),
            ))
        }
    }
}

pub(crate) fn select_container_harnesses(
    root: &Path,
    names: &[String],
) -> io::Result<Vec<SelectedHarness>> {
    validate_selected_count(names)?;
    let mut findings = Vec::new();
    let packages = collect(root, &mut findings)?;
    stray_paths(root, &mut findings)?;
    if !findings.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            findings.join("\n"),
        ));
    }
    select_from_packages(&packages, names)
}

fn validate_container_target(
    metadata: &str,
    workspace: &str,
    package: ContainerPackage,
) -> io::Result<()> {
    let metadata = Json::parse(metadata).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid container Cargo metadata: {error:?}"),
        )
    })?;
    let (target, source) = proof_target(&metadata, package.name()).map_err(io::Error::other)?;
    let expected = Path::new(workspace).join(package.source());
    if target == ProofTarget::Library && Path::new(&source) == expected {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "container Cargo target differs from the selected source owner",
        ))
    }
}

fn validate_container_report(report: &Json, context: &ContainerProofContext<'_>) -> io::Result<()> {
    let metadata = report.get("metadata");
    let project = report.get("project");
    let target = metadata
        .and_then(|value| value.get("target"))
        .and_then(Json::as_text);
    let workspace = project
        .and_then(|value| value.get("workspace_root"))
        .and_then(Json::as_text);
    let output = project
        .and_then(|value| value.get("output_dir"))
        .and_then(Json::as_text);
    let compiler = report
        .get("tools")
        .and_then(|value| value.get("rustc"))
        .and_then(Json::as_text);
    let output_matches = output.is_some_and(|output| {
        let path = Path::new(output);
        path.starts_with(context.target_directory)
            && path.components().all(|component| {
                matches!(
                    component,
                    std::path::Component::RootDir | std::path::Component::Normal(_)
                )
            })
    });
    if target == Some(CONTAINER_TARGET)
        && workspace == Some(context.workspace)
        && compiler == Some(CONTAINER_COMPILER)
        && output_matches
    {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Kani export compiler, target, workspace or per-run model directory differs",
        ))
    }
}

fn select_from_packages(
    packages: &[Package],
    names: &[String],
) -> io::Result<Vec<SelectedHarness>> {
    validate_selected_count(names)?;
    let mut selected = Vec::new();
    let mut seen = BTreeSet::new();
    for name in names {
        if !seen.insert(name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("duplicate Kani harness: {name}"),
            ));
        }
        let found: Vec<_> = packages
            .iter()
            .flat_map(|package| {
                package
                    .harnesses
                    .iter()
                    .filter_map(move |harness| (harness.id == *name).then_some((package, harness)))
            })
            .collect();
        let [(package, harness)] = found.as_slice() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Kani harness must resolve exactly once in current source: {name}"),
            ));
        };
        let Some(container_package) = ContainerPackage::from_name(&package.name) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "kani-container supports jlreq-core and xtask only",
            ));
        };
        selected.push(SelectedHarness {
            harness: (*harness).clone(),
            package: container_package,
        });
    }
    Ok(selected)
}

fn validate_selected_count(names: &[String]) -> io::Result<()> {
    if names.is_empty() || names.len() > MAX_SELECTED_HARNESSES {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "select between one and four exact Kani harnesses",
        ))
    } else {
        Ok(())
    }
}

/// Where a harness file sits, as far as its path says.
#[derive(Debug, PartialEq, Eq)]
struct Location {
    /// The package directory, as a repository path.
    package: String,
    /// The module path the file makes within its crate: `model::kani_laws`.
    module: String,
    /// The files that may declare it, as repository paths, in the order rustc looks for them.
    parents: Vec<String>,
}

/// Prove every harness the source states, or one part of them, and audit what Kani reports.
///
/// Kani is not started over a harness set with a finding in it, or by a checker of another version, because what it would then report is not a statement about the harnesses this gate names.
fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let root = shared::workspace_root()?;
    let mut findings = Vec::new();
    let packages = collect(&root, &mut findings)?;
    stray_paths(&root, &mut findings)?;
    println!("kani: {}", census(&packages));
    if !findings.is_empty() {
        return Ok(findings);
    }
    let words = arguments.join(" ");
    let Some(packages) = selected(arguments, packages) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("kani proves every harness, or one part such as `2/8`, observed `{words}`"),
        ));
    };
    if !arguments.is_empty() {
        let count: usize = packages.iter().map(|each| each.harnesses.len()).sum();
        println!("kani: part {words} holds {count} of them");
    }
    let reported = process::cargo(&root, &[OsStr::new("kani"), OsStr::new("--version")], &[])?;
    if !reported.succeeded() {
        return Err(io::Error::other(format!(
            "`cargo kani --version` failed; install kani-verifier {KANI_VERSION}, which mise.toml \
             pins, and run `cargo kani setup`: {}",
            reported.stderr_text()?.trim()
        )));
    }
    findings.extend(version_findings(reported.stdout_text()?));
    if !findings.is_empty() {
        return Ok(findings);
    }
    for package in &packages {
        prove(&root, package, &mut findings)?;
    }
    Ok(findings)
}

/// Keep the harnesses that the arguments name: all of them, or one part such as `2/8`.
///
/// The parts take turns through the inventory, so the costly harnesses of one file don't meet in one part.
/// A package without a harness in the part is dropped, because Kani proves a whole package when no harness is named.
fn selected(arguments: &[String], mut packages: Vec<Package>) -> Option<Vec<Package>> {
    if let Some((text, rest)) = arguments.split_first() {
        let (part, parts) = text.split_once('/')?;
        let (Ok(part), Ok(parts)) = (part.parse::<usize>(), parts.parse()) else {
            return None;
        };
        if !rest.is_empty() || !(1..=parts).contains(&part) {
            return None;
        }
        let mut turns = (1..=parts).cycle();
        for package in &mut packages {
            package.harnesses.retain(|_| turns.next() == Some(part));
        }
        packages.retain(|package| !package.harnesses.is_empty());
    }
    (!packages.is_empty()).then_some(packages)
}

/// What the source states, in one line: how many harnesses, in how many crates, holding how many labels.
fn census(packages: &[Package]) -> String {
    let harnesses = packages.iter().flat_map(|each| &each.harnesses);
    let assertions: usize = harnesses.clone().map(|each| each.assertions.len()).sum();
    let covers: usize = harnesses.clone().map(|each| each.covers.len()).sum();
    format!(
        "the source states {count} harness(es) in {crates} crate(s), with {assertions} labeled \
         assertion(s) and {covers} cover(s)",
        count = harnesses.count(),
        crates = packages.len()
    )
}

/// Every harness the source states, grouped by package, with a finding for every harness file this gate cannot read as one.
fn collect(root: &Path, findings: &mut Vec<String>) -> io::Result<Vec<Package>> {
    let mut packages: Vec<Package> = Vec::new();
    let pathspec = format!("*/{HARNESS_FILE}");
    for file in process::tracked_paths(root, &[pathspec.as_str()])? {
        if !fs::metadata(root.join(&file)).is_ok_and(|metadata| metadata.is_file()) {
            continue;
        }
        let Some(location) = locate(&file) else {
            findings.push(format!(
                "{file}: is not inside a package's `src/`, so no crate compiles it and no \
                 harness in it can run"
            ));
            continue;
        };
        let manifest = root.join(&location.package).join("Cargo.toml");
        let Some(name) = match fs::read_to_string(&manifest) {
            Ok(manifest_text) => Some(manifest_text),
            Err(_) => None,
        }
        .as_deref()
        .and_then(package_name)
        .map(str::to_owned) else {
            findings.push(format!(
                "{file}: `{package}/Cargo.toml` names no package, so `cargo kani -p` cannot be \
                 pointed at it",
                package = location.package
            ));
            continue;
        };
        let Some(parent) = location.parents.iter().find(|parent| {
            fs::metadata(root.join(parent)).is_ok_and(|metadata| metadata.is_file())
        }) else {
            findings.push(format!(
                "{file}: none of {parents} exists to declare it, so no crate compiles it",
                parents = location.parents.join(" and ")
            ));
            continue;
        };
        if let Some(finding) = declaration_finding(parent, &fs::read_to_string(root.join(parent))?)
        {
            findings.push(finding);
        }
        let harnesses = harnesses_in(
            &file,
            &location.module,
            &fs::read_to_string(root.join(&file))?,
            findings,
        );
        match packages.iter_mut().find(|each| each.name == name) {
            Some(package) => package.harnesses.extend(harnesses),
            None => packages.push(Package { name, harnesses }),
        }
    }
    check_inventory(&packages, findings);
    Ok(packages)
}

mod layout;

pub(crate) fn check_layout_sources(root: &Path, findings: &mut Vec<String>) -> io::Result<()> {
    collect(root, findings)?;
    Ok(())
}

fn check_inventory(packages: &[Package], findings: &mut Vec<String>) {
    if packages.iter().all(|each| each.harnesses.is_empty()) {
        findings.push(format!(
            "no `{HARNESS_FILE}` states a harness, so this gate would prove nothing and say it held"
        ));
    }
    layout::check(packages, findings);
}

/// Where a harness file sits: its package, the module path it makes, and the files that may declare it.
///
/// `None` when the path is not inside a package's `src/`.
fn locate(file: &str) -> Option<Location> {
    let (package, inside) = file.split_once("/src/")?;
    let module = inside.strip_suffix(".rs")?.split('/').collect::<Vec<_>>();
    let parents = match inside.rsplit_once('/') {
        None => vec![format!("{package}/src/lib.rs")],
        Some((directory, _)) => vec![
            format!("{package}/src/{directory}.rs"),
            format!("{package}/src/{directory}/mod.rs"),
        ],
    };
    Some(Location {
        package: package.to_owned(),
        module: module.join("::"),
        parents,
    })
}

/// The package name a manifest declares under `[package]`.
fn package_name(manifest: &str) -> Option<&str> {
    let mut inside = false;
    for line in manifest.lines() {
        let line = shared::before_comment(line).trim();
        if line.starts_with('[') {
            inside = line == "[package]";
            continue;
        }
        if let (true, Some((key, value))) = (inside, line.split_once('='))
            && key.trim() == "name"
        {
            return shared::basic_string(value);
        }
    }
    None
}

/// A finding when `source`, the file at `parent`, does not declare its harness module the one way a harness module may be declared.
///
/// That way is `#[cfg(kani)] mod kani_laws;`, once, at the top of the file, private, with no attribute but that and documentation.
/// Any other declaration compiles the harness file into ordinary builds, or not at all, or from somewhere this gate does not look.
pub(crate) fn declaration_finding(parent: &str, source: &str) -> Option<String> {
    let file = match syntax::parse_file(source) {
        Ok(file) => file,
        Err(error) => {
            return Some(format!(
                "{parent}: does not parse ({error}), so whether it declares `{HARNESS_MODULE}` \
                 under `cfg(kani)` is unknown"
            ));
        },
    };
    let declarations: Vec<&ItemMod> = file
        .items
        .iter()
        .filter_map(|item| {
            if let Item::Mod(declared) = item {
                (declared.ident == HARNESS_MODULE).then_some(declared)
            } else {
                None
            }
        })
        .collect();
    match declarations.as_slice() {
        [declaration] if is_harness_declaration(declaration) => None,
        [] => Some(format!(
            "{parent}: declares no `mod {HARNESS_MODULE};`, so the harness file beside it is \
             compiled by nothing, Kani included"
        )),
        [_] => Some(format!(
            "{parent}: declares `{HARNESS_MODULE}` otherwise than `#[cfg(kani)] mod \
             {HARNESS_MODULE};`, and only that declaration keeps a harness out of every build \
             but Kani's"
        )),
        _ => Some(format!(
            "{parent}: declares `{HARNESS_MODULE}` {count} times",
            count = declarations.len()
        )),
    }
}

/// Whether a module item is `#[cfg(kani)] mod kani_laws;`, documentation aside.
fn is_harness_declaration(declaration: &ItemMod) -> bool {
    let attributes: Vec<&Attribute> = declaration
        .attrs
        .iter()
        .filter(|attribute| !attribute.path().is_ident("doc"))
        .collect();
    declaration.content.is_none()
        && matches!(declaration.vis, syn::Visibility::Inherited)
        && matches!(attributes.as_slice(), [only] if is_cfg_kani(only))
}

/// Whether an attribute is exactly `#[cfg(kani)]`.
fn is_cfg_kani(attribute: &Attribute) -> bool {
    attribute.path().is_ident("cfg")
        && matches!(&attribute.meta, Meta::List(list) if list.tokens.to_string() == "kani")
}

/// The harnesses a harness file states, with a finding for everything in it this gate cannot audit.
fn harnesses_in(
    file: &str,
    module: &str,
    source: &str,
    findings: &mut Vec<String>,
) -> Vec<Harness> {
    let parsed = match syntax::parse_file(source) {
        Ok(parsed) => parsed,
        Err(error) => {
            findings.push(format!("{file}: does not parse: {error}"));
            return Vec::new();
        },
    };
    if module == "pipeline::search::kani_laws" {
        let mut calls = Statements::default();
        calls.visit_file(&parsed);
        if calls.assumes {
            findings.push(format!(
                "{file}: the search proofs must construct their inputs without `kani::assume`"
            ));
        }
    }
    let mut harnesses = Vec::new();
    for item in &parsed.items {
        if let Item::Fn(function) = item {
            if is_harness(function) {
                let (stated, unreadable) = harness(module, function);
                findings.extend(
                    unreadable
                        .into_iter()
                        .chain(harness_findings(&stated, function))
                        .map(|finding| format!("{file}: `{}`: {finding}", stated.id)),
                );
                harnesses.push(stated);
            } else {
                let mut body = Statements::default();
                body.visit_item_fn(function);
                if !body.assertions.is_empty() || !body.covers.is_empty() {
                    findings.push(format!(
                        "{file}: `{name}` is not a harness and states a label; Kani reports a \
                         check under the harness that reached it, so a label belongs in the \
                         harness body",
                        name = function.sig.ident
                    ));
                }
            }
        } else if let Item::Mod(inner) = item {
            findings.push(format!(
                "{file}: declares the module `{name}`, and a harness inside it is one this gate \
                 does not read",
                name = inner.ident
            ));
        }
    }
    let mut proofs = ProofAttributes::default();
    proofs.visit_file(&parsed);
    if proofs.sites.len() != harnesses.len() {
        findings.push(format!(
            "{file}: has {count} `#[kani::proof]` attribute(s) and {read} of them are on a \
             function at the top of the file, where this gate reads a harness",
            count = proofs.sites.len(),
            read = harnesses.len()
        ));
    }
    if harnesses.is_empty() {
        findings.push(format!("{file}: states no harness"));
    }
    harnesses
}

/// Whether a function is a harness: it carries `#[kani::proof]`.
fn is_harness(function: &ItemFn) -> bool {
    function
        .attrs
        .iter()
        .any(|attribute| path_is(attribute.path(), &["kani", "proof"]))
}

/// A harness as its source states it, and why each statement in its body this gate could not read is a finding.
fn harness(module: &str, function: &ItemFn) -> (Harness, Vec<String>) {
    let mut body = Statements::default();
    body.visit_block(&function.block);
    let stated = Harness {
        id: format!("{module}::{name}", name = function.sig.ident),
        assertions: body.assertions,
        covers: body.covers,
    };
    (stated, body.unreadable)
}

/// Everything else about one harness that keeps its report from saying what it proved.
fn harness_findings(harness: &Harness, function: &ItemFn) -> Vec<String> {
    let mut findings = Vec::new();
    if function
        .attrs
        .iter()
        .any(|attribute| path_is(attribute.path(), &["kani", "should_panic"]))
    {
        findings.push(
            "expects a failure; a harness here proves a law, and its report is held to success"
                .to_owned(),
        );
    }
    if function
        .attrs
        .iter()
        .any(|attribute| path_is(attribute.path(), &["kani", "solver"]))
    {
        findings.push(
            "names its own solver; the gate proves every harness with the default solver of the \
             pinned Kani"
                .to_owned(),
        );
    }
    if harness.assertions.is_empty() {
        findings.push(format!(
            "asserts nothing; state the law as `kani::assert(condition, \"{ASSERTION}<name>\")`"
        ));
    }
    for label in &harness.assertions {
        if label.strip_prefix(ASSERTION).is_none_or(str::is_empty) {
            findings.push(format!(
                "the assertion `{label}` is not labeled `{ASSERTION}<name>`"
            ));
        }
    }
    for label in &harness.covers {
        if label != REACHED && label.strip_prefix(BRANCH).is_none_or(str::is_empty) {
            findings.push(format!(
                "the cover `{label}` is labeled neither `{BRANCH}<name>` nor `{REACHED}`"
            ));
        }
    }
    let mut seen = BTreeSet::new();
    for label in harness.assertions.iter().chain(&harness.covers) {
        if !seen.insert(label) {
            findings.push(format!(
                "states `{label}` more than once, and the report is read by label"
            ));
        }
    }
    if !ends_reached(function) {
        findings.push(format!(
            "does not end with `kani::cover!(true, \"{REACHED}\")`, the cover that shows its \
             assumptions left an input for the law to hold of"
        ));
    }
    findings
}

/// Whether the last statement of a harness is `kani::cover!(true, "jlreq-law-reached")`.
fn ends_reached(function: &ItemFn) -> bool {
    let Some(Stmt::Macro(last)) = function.block.stmts.last() else {
        return false;
    };
    if !path_is(&last.mac.path, &["kani", "cover"]) {
        return false;
    }
    let Ok(arguments) = last
        .mac
        .parse_body_with(Punctuated::<Expr, syn::Token![,]>::parse_terminated)
    else {
        return false;
    };
    matches!(
        arguments.iter().collect::<Vec<_>>().as_slice(),
        [Expr::Lit(ExprLit { lit: Lit::Bool(condition), .. }), label]
            if condition.value && string_literal(label).as_deref() == Some(REACHED)
    )
}

/// The labels a harness body states, and what in it this gate cannot read.
#[derive(Debug, Default)]
struct Statements {
    assumes: bool,
    /// The label of every `kani::assert`, in source order.
    assertions: Vec<String>,
    /// The label of every `kani::cover!`, in source order.
    covers: Vec<String>,
    /// Why each statement this gate could not read as a labeled one is a finding.
    unreadable: Vec<String>,
}

fn labeled_condition(arguments: &Punctuated<Expr, syn::Token![,]>) -> Option<(&Expr, String)> {
    let mut expressions = arguments.iter();
    let (Some(condition), Some(label), None) =
        (expressions.next(), expressions.next(), expressions.next())
    else {
        return None;
    };
    Some((condition, string_literal(label)?))
}

fn vacuous_assertion(condition: &Expr) -> bool {
    syntax::constant(condition, true)
        || matches!(condition, Expr::Binary(compare)
        if matches!(compare.op, syn::BinOp::Eq(_) | syn::BinOp::Le(_) | syn::BinOp::Ge(_))
            && syntax::same_binding(&compare.left, &compare.right))
}

impl<'ast> Visit<'ast> for Statements {
    fn visit_path(&mut self, path: &'ast syn::Path) {
        self.assumes |= path_is(path, &["kani", "assume"]);
        visit::visit_path(self, path);
    }

    fn visit_expr_call(&mut self, call: &'ast ExprCall) {
        if matches!(&*call.func, Expr::Path(called) if path_is(&called.path, &["kani", "assert"])) {
            if let Some((condition, label)) = labeled_condition(&call.args) {
                if vacuous_assertion(condition) {
                    self.unreadable.push(format!(
                        "assertion `{label}` is always true or compares a binding with itself"
                    ));
                }
                self.assertions.push(label);
            } else {
                self.unreadable.push(
                    "calls `kani::assert` with a label that is not a string literal".to_owned(),
                );
            }
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_macro(&mut self, invoked: &'ast Macro) {
        if path_is(&invoked.path, &["kani", "cover"]) {
            let arguments =
                invoked.parse_body_with(Punctuated::<Expr, syn::Token![,]>::parse_terminated);
            if let Ok(Some((_, label))) = arguments.as_ref().map(labeled_condition) {
                self.covers.push(label);
            } else {
                self.unreadable
                    .push("invokes `kani::cover!` without a string literal label".to_owned());
            }
        } else if let Some(name) = UNLABELED
            .iter()
            .copied()
            .find(|name| path_is(&invoked.path, &[*name]))
        {
            self.unreadable.push(format!(
                "asserts with `{name}!`, whose check Kani reports under a message this gate \
                 cannot tell from its own; state it as `kani::assert(condition, \
                 \"{ASSERTION}<name>\")`"
            ));
        }
        visit::visit_macro(self, invoked);
    }
}

/// How many `#[kani::proof]` attributes a file carries, wherever they are.
#[derive(Debug, Default)]
struct ProofAttributes {
    /// Every proof attribute, including ones on nested items.
    sites: Vec<()>,
}

impl<'ast> Visit<'ast> for ProofAttributes {
    fn visit_attribute(&mut self, attribute: &'ast Attribute) {
        if path_is(attribute.path(), &["kani", "proof"]) {
            self.sites.push(());
        }
        visit::visit_attribute(self, attribute);
    }
}

/// Whether `path` is exactly the relative path `segments`, with no generic arguments.
fn path_is(path: &syn::Path, segments: &[&str]) -> bool {
    path.leading_colon.is_none()
        && path.segments.len() == segments.len()
        && path
            .segments
            .iter()
            .zip(segments)
            .all(|(segment, name)| segment.ident == name && segment.arguments.is_none())
}

/// The value of a string literal expression.
fn string_literal(expression: &Expr) -> Option<String> {
    if let Expr::Lit(ExprLit {
        lit: Lit::Str(text),
        ..
    }) = expression
    {
        Some(text.value())
    } else {
        None
    }
}

/// A finding for every product source outside a harness file that writes a `kani::` path.
///
/// Such a path is a harness, or a use of Kani, that this gate would neither run nor audit, and one a build without `cfg(kani)` either fails on or mutation testing reads.
/// Only `crates/` is read, because the gate itself, which names its own module `kani`, lives in `xtask/`.
fn stray_paths(root: &Path, findings: &mut Vec<String>) -> io::Result<()> {
    for file in process::tracked_paths(root, &["crates/*.rs"])? {
        if file.ends_with(&format!("/{HARNESS_FILE}"))
            || !fs::metadata(root.join(&file)).is_ok_and(|metadata| metadata.is_file())
        {
            continue;
        }
        let source = fs::read_to_string(root.join(&file))?;
        if source.contains("kani") && names_kani_path(&source) {
            findings.push(format!(
                "{file}: writes a `kani::` path outside a `{HARNESS_FILE}`, where this gate \
                 neither runs nor audits it"
            ));
        }
    }
    Ok(())
}

/// Whether `source` writes a path whose first segment is `kani`, read the way rustc lexes it, so a comment or a string that mentions one does not count.
///
/// A source that does not lex writes no such path as far as this gate can tell; the build is what refuses it.
pub(crate) fn names_kani_path(source: &str) -> bool {
    const QUALIFIED_PATH_TOKEN_WINDOW: usize = 4;
    let Ok(ranges) = syntax::token_ranges(source) else {
        return false;
    };
    let tokens: Vec<&str> = ranges
        .into_iter()
        .map(|range| source.get(range).unwrap_or_default())
        .collect();
    tokens
        .windows(QUALIFIED_PATH_TOKEN_WINDOW)
        .any(|window| matches!(window, [before, "kani", ":", ":"] if *before != ":"))
        || matches!(tokens.as_slice(), ["kani", ":", ":", ..])
}

/// The findings `cargo kani --version`'s report gives: a Kani or a CBMC other than the ones this gate names.
pub(crate) fn version_findings(report: &str) -> Vec<String> {
    let kani = report
        .lines()
        .find_map(|line| line.strip_prefix("Kani Rust Verifier "))
        .and_then(|rest| rest.split_whitespace().next());
    let cbmc = report
        .lines()
        .find_map(|line| line.strip_prefix("CBMC "))
        .map(str::trim);
    let mut findings = Vec::new();
    if kani != Some(KANI_VERSION) {
        findings.push(format!(
            "`cargo kani --version` reports Kani {found}, and every proof here is a statement \
             about Kani {KANI_VERSION}",
            found = kani.unwrap_or("of no version it states")
        ));
    }
    if cbmc != Some(CBMC_VERSION) {
        findings.push(format!(
            "`cargo kani --version` reports CBMC {found}, and Kani {KANI_VERSION} bundles CBMC \
             {CBMC_VERSION}",
            found = cbmc.unwrap_or("of no version it states")
        ));
    }
    findings
}

/// The words after `cargo` that prove the harnesses of a package one after another.
///
/// Kani gives up a proof after an hour, so the report names the harness that takes too long.
fn proof_arguments<'a>(
    package: &'a Package,
    target: &'a ProofTarget,
    export: &'a Path,
) -> Vec<&'a OsStr> {
    let mut arguments = vec!["kani", "-p", &package.name, "--exact"];
    match target {
        ProofTarget::Library => arguments.push("--lib"),
        ProofTarget::Binary(name) => arguments.extend(["--bin", name]),
    }
    for harness in &package.harnesses {
        arguments.extend(["--harness", &harness.id]);
    }
    arguments.extend(["-Z", "unstable-options", "--harness-timeout", "1h"]);
    arguments.extend(["--output-format", "terse", "--export-json"]);
    arguments
        .into_iter()
        .map(OsStr::new)
        .chain([export.as_os_str()])
        .collect()
}

/// Run Kani over one package's harnesses and audit what it exports.
fn prove(root: &Path, package: &Package, findings: &mut Vec<String>) -> io::Result<()> {
    let metadata = process::cargo(
        root,
        &["metadata", "--no-deps", "--format-version", "1", "--locked"].map(OsStr::new),
        &[],
    )?;
    if !metadata.succeeded() {
        return Err(io::Error::other(metadata.stderr_text()?.to_owned()));
    }
    let metadata = Json::parse(metadata.stdout_text()?)
        .map_err(|error| io::Error::other(format!("could not read Cargo metadata: {error:?}")))?;
    let (target, source) = proof_target(&metadata, &package.name).map_err(io::Error::other)?;
    if !fs::metadata(&source)?.is_file() {
        return Err(io::Error::other(format!(
            "Kani target source does not exist: {source}"
        )));
    }
    let export = root.join(EXPORTS).join(format!("{}.json", package.name));
    write::file(&export, b"")?;
    let arguments = proof_arguments(package, &target, &export);
    let code = process::cargo_shown_without(root, &arguments, &["RUSTFLAGS"])?;
    let before = findings.len();
    match Json::parse(&without_fractions(&fs::read_to_string(&export)?)) {
        Ok(report) => audit(&package.name, &report, &package.harnesses, findings),
        Err(error) => findings.push(format!(
            "{name}: Kani left no export this gate can read ({error:?}); `cargo kani` exited with \
             {code:?}",
            name = package.name
        )),
    }
    if code != Some(0) && findings.len() == before {
        findings.push(format!(
            "{name}: `cargo kani` exited with {code:?} and its export reports nothing wrong",
            name = package.name
        ));
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum ProofTarget {
    Library,
    Binary(String),
}

#[derive(Debug, PartialEq, Eq)]
enum TargetError {
    MissingPackages,
    PackageCardinality(String),
    MissingTargets(String),
    MissingDefault(String),
    BinaryCardinality(String),
    LibraryCardinality(String),
    MissingSource(String),
}

impl fmt::Display for TargetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingPackages => formatter.write_str("Cargo metadata has no package inventory"),
            Self::PackageCardinality(name) => write!(
                formatter,
                "Cargo metadata must name exactly one package {name}"
            ),
            Self::MissingTargets(name) => {
                write!(formatter, "{name}: Cargo metadata has no target inventory")
            },
            Self::MissingDefault(name) => write!(
                formatter,
                "{name}: a package without a library must declare default-run for Kani"
            ),
            Self::BinaryCardinality(name) => write!(
                formatter,
                "{name}: default-run must name exactly one binary target"
            ),
            Self::LibraryCardinality(name) => write!(
                formatter,
                "{name}: Cargo metadata names multiple library targets"
            ),
            Self::MissingSource(name) => write!(
                formatter,
                "{name}: the selected Kani target has no absolute source path"
            ),
        }
    }
}

impl std::error::Error for TargetError {}

fn proof_target(metadata: &Json, name: &str) -> Result<(ProofTarget, String), TargetError> {
    let packages = metadata
        .get("packages")
        .and_then(Json::as_array)
        .ok_or(TargetError::MissingPackages)?;
    let matching: Vec<_> = packages
        .iter()
        .filter(|package| package.get("name").and_then(Json::as_text) == Some(name))
        .collect();
    let [package] = matching.as_slice() else {
        return Err(TargetError::PackageCardinality(name.to_owned()));
    };
    let targets = package
        .get("targets")
        .and_then(Json::as_array)
        .ok_or_else(|| TargetError::MissingTargets(name.to_owned()))?;
    let libraries: Vec<_> = targets
        .iter()
        .filter(|target| target_kind(target, "lib"))
        .collect();
    let (selected, target) = match libraries.as_slice() {
        [library] => (*library, ProofTarget::Library),
        [] => {
            let default_run = package
                .get("default_run")
                .and_then(Json::as_text)
                .ok_or_else(|| TargetError::MissingDefault(name.to_owned()))?;
            let binaries: Vec<_> = targets
                .iter()
                .filter(|target| {
                    target_kind(target, "bin")
                        && target.get("name").and_then(Json::as_text) == Some(default_run)
                })
                .collect();
            let [binary] = binaries.as_slice() else {
                return Err(TargetError::BinaryCardinality(name.to_owned()));
            };
            (*binary, ProofTarget::Binary(default_run.to_owned()))
        },
        _ => {
            return Err(TargetError::LibraryCardinality(name.to_owned()));
        },
    };
    let source = selected
        .get("src_path")
        .and_then(Json::as_text)
        .filter(|source| Path::new(source).is_absolute())
        .ok_or_else(|| TargetError::MissingSource(name.to_owned()))?;
    Ok((target, source.to_owned()))
}

fn target_kind(target: &Json, kind: &str) -> bool {
    target
        .get("kind")
        .and_then(Json::as_array)
        .is_some_and(|kinds| kinds.iter().any(|held| held.as_text() == Some(kind)))
}

/// The export with every number that has a fraction or an exponent replaced by `null`.
///
/// The reader this gate shares with `xtask conform` refuses such a number, because a conformance case never holds one.
/// Kani's export holds CBMC's timings in fractions of a second, and this gate reads none of them.
pub(crate) fn without_fractions(export: &str) -> String {
    let mut kept = String::with_capacity(export.len());
    let mut characters = export.chars().peekable();
    let mut inside = false;
    let mut escaped = false;
    while let Some(character) = characters.next() {
        if inside {
            kept.push(character);
            match (escaped, character) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => inside = false,
                _ => {},
            }
        } else if character == '-' || character.is_ascii_digit() {
            let mut number = String::from(character);
            while let Some(&next) = characters.peek() {
                if !(next.is_ascii_digit() || matches!(next, '.' | 'e' | 'E' | '+' | '-')) {
                    break;
                }
                number.push(next);
                characters.next();
            }
            if number.contains(['.', 'e', 'E']) {
                kept.push_str("null");
            } else {
                kept.push_str(&number);
            }
        } else {
            inside = character == '"';
            kept.push(character);
        }
    }
    kept
}

/// Hold one package's export to the harnesses its source states.
fn audit(package: &str, report: &Json, harnesses: &[Harness], findings: &mut Vec<String>) {
    let tools = report.get("tools");
    let kani = tools
        .and_then(|each| each.get("kani"))
        .and_then(Json::as_text);
    if kani != Some(KANI_VERSION) {
        findings.push(format!(
            "{package}: the export was written by Kani {found}, not {KANI_VERSION}",
            found = kani.unwrap_or("of no version it states")
        ));
    }
    let cbmc = tools
        .and_then(|each| each.get("cbmc"))
        .and_then(Json::as_text)
        .and_then(|text| text.split_whitespace().next());
    if cbmc != Some(CBMC_VERSION) {
        findings.push(format!(
            "{package}: the export was checked by CBMC {found}, not {CBMC_VERSION}",
            found = cbmc.unwrap_or("of no version it states")
        ));
    }
    let Some(results) = report
        .get("verification_results")
        .and_then(|each| each.get("results"))
        .and_then(Json::as_array)
    else {
        findings.push(format!(
            "{package}: the export holds no verification results"
        ));
        return;
    };
    let stated: BTreeSet<&str> = harnesses.iter().map(|each| each.id.as_str()).collect();
    for result in results {
        match result.get("harness_id").and_then(Json::as_text) {
            Some(id) if stated.contains(id) => {},
            Some(id) => findings.push(format!(
                "{package}: Kani ran `{id}`, which no `{HARNESS_FILE}` states"
            )),
            None => findings.push(format!("{package}: a result names no harness")),
        }
    }
    for harness in harnesses {
        let ran: Vec<&Json> = results
            .iter()
            .filter(|result| {
                result.get("harness_id").and_then(Json::as_text) == Some(harness.id.as_str())
            })
            .collect();
        match ran.as_slice() {
            [result] => audit_result(Subject { package, harness }, result, findings),
            [] => findings.push(format!("{package}: `{id}` did not run", id = harness.id)),
            _ => findings.push(format!(
                "{package}: `{id}` ran {count} times",
                id = harness.id,
                count = ran.len()
            )),
        }
    }
}

/// The harness a finding is about, and the package it is in.
#[derive(Debug, Clone, Copy)]
struct Subject<'a> {
    /// The package.
    package: &'a str,
    /// The harness.
    harness: &'a Harness,
}

/// A check a harness states: its label, and the category and the status it holds only as.
#[derive(Debug, Clone, Copy)]
struct Wanted<'a> {
    /// The label, which Kani reports as the check's description.
    label: &'a str,
    /// `assertion` or `cover`.
    category: &'a str,
    /// `Success` for an assertion, `Satisfied` for a cover.
    status: &'a str,
}

/// Hold the result of one harness to what its body states.
fn audit_result(subject: Subject<'_>, result: &Json, findings: &mut Vec<String>) {
    let Subject { package, harness } = subject;
    let id = &harness.id;
    let status = result.get("status").and_then(Json::as_text);
    if status != Some("Success") {
        findings.push(format!(
            "{package}: `{id}` ended {status}",
            status = described(status)
        ));
    }
    let Some(checks) = result.get("checks").and_then(Json::as_array) else {
        findings.push(format!("{package}: `{id}` reports no checks"));
        return;
    };
    for label in &harness.assertions {
        let wanted = Wanted {
            label,
            category: "assertion",
            status: "Success",
        };
        expect(subject, checks, wanted, findings);
    }
    for label in &harness.covers {
        let wanted = Wanted {
            label,
            category: "cover",
            status: "Satisfied",
        };
        expect(subject, checks, wanted, findings);
    }
    for check in checks {
        let description = check.get("description").and_then(Json::as_text);
        let category = check.get("category").and_then(Json::as_text);
        let outcome = check.get("status").and_then(Json::as_text);
        if category == Some("unwind") && outcome != Some("Success") {
            findings.push(format!(
                "{package}: `{id}`: `{check}` is {outcome}; a loop runs past its \
                 `#[kani::unwind]` bound, so nothing after it was proven",
                check = description.unwrap_or("an unwinding assertion"),
                outcome = described(outcome)
            ));
        }
        if let Some(label) = description.filter(|text| text.starts_with(LABEL))
            && !harness
                .assertions
                .iter()
                .chain(&harness.covers)
                .any(|each| each == label)
        {
            findings.push(format!(
                "{package}: `{id}` reports `{label}`, which its body does not state"
            ));
        }
    }
}

/// Find the one check a harness states and hold it to its category and status.
fn expect(subject: Subject<'_>, checks: &[Json], wanted: Wanted<'_>, findings: &mut Vec<String>) {
    let Subject { package, harness } = subject;
    let id = &harness.id;
    let Wanted {
        label,
        category,
        status,
    } = wanted;
    let found: Vec<&Json> = checks
        .iter()
        .filter(|check| check.get("description").and_then(Json::as_text) == Some(label))
        .collect();
    let [check] = found.as_slice() else {
        findings.push(format!(
            "{package}: `{id}`: `{label}` is in Kani's report {count} time(s), and a label stated \
             once is reported once",
            count = found.len()
        ));
        return;
    };
    let reported = check.get("category").and_then(Json::as_text);
    let outcome = check.get("status").and_then(Json::as_text);
    if reported != Some(category) {
        findings.push(format!(
            "{package}: `{id}`: the {category} `{label}` is reported in the category {reported}",
            reported = described(reported)
        ));
    }
    if outcome != Some(status) {
        findings.push(format!(
            "{package}: `{id}`: the {category} `{label}` is {outcome}, and it holds only when \
             `{status}`",
            outcome = described(outcome)
        ));
    }
}

/// A status or a category as a finding names it.
fn described(value: Option<&str>) -> String {
    value.map_or_else(|| "unstated".to_owned(), |text| format!("`{text}`"))
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "runs the pinned verifier over the conformance production helpers"]
    fn conformance_proofs_run_through_the_required_gate() {
        let root = workspace_root().expect("the workspace root");
        let mut findings = Vec::new();
        let packages = collect(&root, &mut findings).expect("the harness inventory reads");
        let package = packages
            .iter()
            .find(|package| package.name == "jlreq-conformance")
            .expect("the conformance package states its required harnesses");
        let names: Vec<_> = package
            .harnesses
            .iter()
            .map(|harness| harness.id.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "runner::process::kani_laws::failed_or_completed_engine_work_is_terminal",
                "runner::process::kani_laws::retained_and_discarded_bytes_partition_every_read",
                "transport::kani_laws::blank_lines_accept_only_rfc_whitespace",
                "transport::kani_laws::a_measured_dimension_is_a_strictly_positive_protocol_integer",
                "transport::kani_laws::recorded_pages_follow_both_the_spread_and_the_preceding_side",
                "transport::kani_laws::engine_identity_checks_the_version_before_the_revision_and_identifier",
                "transport::kani_laws::short_number_tokens_require_a_digit_and_disallow_leading_zeroes",
                "transport::kani_laws::chunk_accounting_accepts_exactly_representable_in_limit_sums",
                "transport::kani_laws::decoding_agrees_with_rfc_3629_through_four_bytes",
                "transport::kani_laws::a_pair_of_suite_rules_needs_two_distinct_nonempty_names",
            ]
        );
        assert!(findings.is_empty(), "{findings:?}");
        super::prove(&root, package, &mut findings).expect("the pinned verifier runs");
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn proof_targets_bind_to_cargos_library_or_explicit_default_binary() {
        let root = if cfg!(windows) { "C:/w" } else { "/w" };
        let source = r#"{"packages":[{"name":"library","targets":[{"name":"library","kind":["lib"],"src_path":"/w/lib.rs"},{"name":"example","kind":["bin"],"src_path":"/w/main.rs"}]},{"name":"runner","default_run":"runner","targets":[{"name":"sample","kind":["bin"],"src_path":"/w/sample.rs"},{"name":"runner","kind":["bin"],"src_path":"/w/main.rs"}]}]}"#.replace("/w", root);
        let metadata = Json::parse(&source).expect("metadata fixture");
        assert_eq!(
            super::proof_target(&metadata, "library"),
            Ok((super::ProofTarget::Library, format!("{root}/lib.rs")))
        );
        assert_eq!(
            super::proof_target(&metadata, "runner"),
            Ok((
                super::ProofTarget::Binary("runner".to_owned()),
                format!("{root}/main.rs")
            ))
        );
        assert_eq!(
            super::proof_target(&metadata, "missing").expect_err("the package is absent"),
            super::TargetError::PackageCardinality("missing".to_owned())
        );
        for package in [
            r#"{"name":"runner","targets":[]}"#,
            r#"{"name":"runner","default_run":"missing","targets":[{"name":"runner","kind":["bin"],"src_path":"/w/main.rs"}]}"#,
            r#"{"name":"runner","default_run":"runner","targets":[{"name":"runner","kind":["test"],"src_path":"/w/main.rs"}]}"#,
            r#"{"name":"runner","default_run":"runner","targets":[{"name":"runner","kind":["bin"],"src_path":"relative.rs"}]}"#,
            r#"{"name":"runner","targets":[{"name":"runner","kind":["lib"]}]}"#,
        ] {
            let malformed = Json::parse(&format!(r#"{{"packages":[{package}]}}"#))
                .expect("invalid target fixture");
            let error = super::proof_target(&malformed, "runner")
                .expect_err("the metadata does not select a valid target");
            assert!(
                error.to_string().starts_with("runner:"),
                "{package}: {error}"
            );
        }
    }

    use super::{
        Harness, KANI_VERSION, Location, Package, audit, census, collect, declaration_finding,
        harnesses_in, locate, names_kani_path, package_name, proof_arguments, run, selected,
        stray_paths, version_findings, without_fractions,
    };
    use crate::conform::Json;
    use crate::shared::workspace_root;

    #[test]
    fn container_selection_refuses_unknown_duplicate_ambiguous_and_unsupported_harnesses()
    -> std::io::Result<()> {
        const TOO_MANY: usize = super::MAX_SELECTED_HARNESSES + 1;
        let name = "a::kani_laws::law";
        let names = vec![name.to_owned()];
        let core = Package {
            name: super::ContainerPackage::Core.name().to_owned(),
            harnesses: stated(),
        };
        let other = Package {
            name: "other".to_owned(),
            harnesses: stated(),
        };
        let packages = [core.clone()];
        refused(
            super::select_from_packages(&packages, &[]),
            std::io::ErrorKind::InvalidInput,
        )?;
        let too_many = vec![name.to_owned(); TOO_MANY];
        refused(
            super::select_from_packages(&packages, &too_many),
            std::io::ErrorKind::InvalidInput,
        )?;
        super::select_from_packages(&packages, &names)?;
        let tooling = Package {
            name: super::ContainerPackage::Xtask.name().to_owned(),
            harnesses: stated(),
        };
        let selected = super::select_from_packages(&[tooling], &names)?;
        let [selected] = selected.as_slice() else {
            return Err(std::io::Error::other(
                "tooling selection lost its cardinality",
            ));
        };
        if selected.package_name() != "xtask" || selected.id() != name {
            return Err(std::io::Error::other(
                "tooling selection lost its source owner",
            ));
        }
        refused(
            super::select_from_packages(&packages, &["unknown".to_owned()]),
            std::io::ErrorKind::InvalidInput,
        )?;
        refused(
            super::select_from_packages(&packages, &[name.to_owned(), name.to_owned()]),
            std::io::ErrorKind::InvalidInput,
        )?;
        let noncore = [other.clone()];
        refused(
            super::select_from_packages(&noncore, &names),
            std::io::ErrorKind::InvalidInput,
        )?;
        let ambiguous = [core, other];
        refused(
            super::select_from_packages(&ambiguous, &names),
            std::io::ErrorKind::InvalidInput,
        )
    }

    #[test]
    fn container_targets_require_each_selected_packages_actual_library() -> std::io::Result<()> {
        let workspace = if cfg!(windows) { "C:/w" } else { "/w" };
        for package in [
            super::ContainerPackage::Core,
            super::ContainerPackage::Xtask,
        ] {
            let (name, source) = match package {
                super::ContainerPackage::Core => ("jlreq-core", "crates/jlreq-core/src/lib.rs"),
                super::ContainerPackage::Xtask => ("xtask", "xtask/src/lib.rs"),
            };
            let owner = format!("{workspace}/{source}");
            let metadata = format!(
                "{{\"packages\":[{{\"name\":\"{name}\",\"targets\":[{{\"kind\":[\"lib\"],\"src_path\":\"{owner}\"}}]}}]}}"
            );
            super::validate_container_target(&metadata, workspace, package)?;
            let changed = metadata.replace(&owner, &format!("{workspace}/other/src/lib.rs"));
            refused(
                super::validate_container_target(&changed, workspace, package),
                std::io::ErrorKind::InvalidData,
            )?;
            let missing = "{\"packages\":[]}";
            refused(
                super::validate_container_target(missing, workspace, package),
                std::io::ErrorKind::Other,
            )?;
        }
        Ok(())
    }

    #[test]
    fn container_audit_retains_current_named_assertion_and_cover_refusals() -> std::io::Result<()> {
        let packages = [Package {
            name: super::ContainerPackage::Core.name().to_owned(),
            harnesses: stated(),
        }];
        let selected = super::select_from_packages(&packages, &["a::kani_laws::law".to_owned()])?;
        let harness = selected
            .first()
            .ok_or_else(|| std::io::Error::other("no selected fixture"))?;
        harness.audit_report(&report("Success", &passing_checks()))?;
        refused(
            harness.audit_report(&report("Failure", &passing_checks())),
            std::io::ErrorKind::InvalidData,
        )?;
        refused(
            harness.audit_report(&report("Success", "")),
            std::io::ErrorKind::InvalidData,
        )?;
        let context = super::ContainerProofContext {
            workspace: "workspace",
            target_directory: "cache",
        };
        refused(
            harness.audit_export("stale invalid JSON", &context),
            std::io::ErrorKind::InvalidData,
        )
    }

    #[test]
    fn container_report_refuses_a_different_compiler_target_checkout_or_model_cache()
    -> std::io::Result<()> {
        const WORKSPACE: &str = "/tmp/current";
        const TARGET_DIRECTORY: &str = "/cache/jobs/current/target";
        let context = super::ContainerProofContext {
            workspace: WORKSPACE,
            target_directory: TARGET_DIRECTORY,
        };
        let fixture = format!(
            "{{\"metadata\":{{\"target\":\"{}\"}},\"project\":{{\"workspace_root\":\"{WORKSPACE}\",\"output_dir\":\"{TARGET_DIRECTORY}/build\"}},\"tools\":{{\"rustc\":\"{}\"}}}}",
            super::CONTAINER_TARGET,
            super::CONTAINER_COMPILER,
        );
        let report =
            Json::parse(&fixture).map_err(|error| std::io::Error::other(format!("{error:?}")))?;
        super::validate_container_report(&report, &context)?;
        for changed in [
            fixture.replace(super::CONTAINER_TARGET, "aarch64-apple-darwin"),
            fixture.replace(super::CONTAINER_COMPILER, "another compiler"),
            fixture.replace(WORKSPACE, "another-checkout"),
            fixture.replace(TARGET_DIRECTORY, "another-cache"),
        ] {
            let changed_report = Json::parse(&changed)
                .map_err(|error| std::io::Error::other(format!("{error:?}")))?;
            refused(
                super::validate_container_report(&changed_report, &context),
                std::io::ErrorKind::InvalidData,
            )?;
        }
        Ok(())
    }

    fn refused<T>(result: std::io::Result<T>, kind: std::io::ErrorKind) -> std::io::Result<()> {
        match result {
            Err(error) if error.kind() == kind => Ok(()),
            Err(error) => Err(error),
            Ok(_) => Err(std::io::Error::other("invalid Kani fixture was admitted")),
        }
    }

    /// A harness file that states one well-formed harness.
    const WELL_FORMED: &str = r#"
use super::double;

/// Doubling is adding a value to itself.
#[kani::proof]
#[kani::unwind(2)]
fn doubling_is_adding() {
    let value: i8 = kani::any();
    kani::assume(value.abs() < 60);
    kani::assert(double(value) == value + value, "jlreq-law-assertion:doubling-is-adding");
    kani::cover!(value == 0, "jlreq-law-branch:zero");
    kani::cover!(true, "jlreq-law-reached");
}

fn helper() -> bool { true }
"#;

    /// The findings a harness file gives, and the harnesses it states.
    fn read(source: &str) -> (Vec<Harness>, Vec<String>) {
        let mut findings = Vec::new();
        let harnesses = harnesses_in(
            "x/src/a/kani_laws.rs",
            "a::kani_laws",
            source,
            &mut findings,
        );
        (harnesses, findings)
    }

    /// Whether some finding contains `text`.
    fn mentions(findings: &[String], text: &str) -> bool {
        findings.iter().any(|finding| finding.contains(text))
    }

    /// One harness whose statements are the two labels of [`report`].
    fn stated() -> Vec<Harness> {
        vec![Harness {
            id: "a::kani_laws::law".to_owned(),
            assertions: vec!["jlreq-law-assertion:holds".to_owned()],
            covers: vec!["jlreq-law-reached".to_owned()],
        }]
    }

    /// An export in the shape Kani 0.68 writes, over one harness, with `checks` as its checks.
    fn report(status: &str, checks: &str) -> Json {
        let source = format!(
            r#"{{
  "metadata": {{ "version": "1.0", "kani_version": "0.68.0" }},
  "tools": {{ "kani": "0.68.0", "cbmc": "6.11.0 (cbmc-6.11.0)" }},
  "cbmc": [ {{ "cbmc_stats": {{ "runtime_symex_s": 0.015366, "runtime_post_process_s": 2.2959e-05, "vccs_generated": 60 }} }} ],
  "verification_results": {{
    "summary": {{ "total_harnesses": 1, "executed": 1, "status": "completed" }},
    "results": [ {{ "harness_id": "a::kani_laws::law", "status": "{status}", "duration_ms": 109, "checks": [ {checks} ] }} ]
  }}
}}"#
        );
        Json::parse(&without_fractions(&source)).expect("the fixture reads")
    }

    /// A check, as the export writes one.
    fn check(category: &str, status: &str, description: &str) -> String {
        format!(
            r#"{{ "id": 1, "function": "a::kani_laws::law", "status": "{status}", "description": "{description}", "location": {{ "file": "x.rs", "line": "3", "column": "5" }}, "category": "{category}" }}"#
        )
    }

    /// The findings the audit gives for `report` against [`stated`].
    fn audited(report: &Json) -> Vec<String> {
        let mut findings = Vec::new();
        audit("x", report, &stated(), &mut findings);
        findings
    }

    /// The two checks a passing report of [`stated`] holds, and one of Kani's own.
    fn passing_checks() -> String {
        [
            check("assertion", "Success", "jlreq-law-assertion:holds"),
            check(
                "pointer_dereference",
                "Success",
                "dereference failure: pointer NULL",
            ),
            check(
                "assertion",
                "Unreachable",
                "attempt to shift left with overflow",
            ),
            check("cover", "Satisfied", "jlreq-law-reached"),
        ]
        .join(", ")
    }

    #[test]
    fn a_well_formed_harness_is_read_with_its_labels_and_no_finding() {
        let (harnesses, findings) = read(WELL_FORMED);
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(
            harnesses,
            [Harness {
                id: "a::kani_laws::doubling_is_adding".to_owned(),
                assertions: vec!["jlreq-law-assertion:doubling-is-adding".to_owned()],
                covers: vec![
                    "jlreq-law-branch:zero".to_owned(),
                    "jlreq-law-reached".to_owned()
                ],
            }]
        );
    }

    #[test]
    fn a_harness_that_asserts_nothing_or_with_an_unlabeled_macro_is_a_finding() {
        {
            let (_, findings) = read(
                "#[kani::proof]\nfn f() { assert!(true); kani::cover!(true, \"jlreq-law-reached\"); }\n",
            );
            assert!(mentions(&findings, "asserts nothing"), "{findings:?}");
            assert!(
                mentions(&findings, "asserts with `assert!`"),
                "{findings:?}"
            );
        }
        {
            let (_, findings) = read(
                "#[kani::proof]\nfn f() { kani::assert(true, LABEL); kani::cover!(true); kani::cover!(true, \"jlreq-law-reached\"); }\n",
            );
            assert!(mentions(&findings, "not a string literal"), "{findings:?}");
            assert!(
                mentions(&findings, "without a string literal label"),
                "{findings:?}"
            );
        }
    }

    #[test]
    fn a_label_outside_the_convention_or_stated_twice_is_a_finding() {
        let (_, findings) = read(
            "#[kani::proof]\nfn f() {\n kani::assert(true, \"holds\");\n kani::assert(true, \"jlreq-law-assertion:\");\n kani::cover!(true, \"some branch\");\n kani::cover!(true, \"jlreq-law-branch:b\");\n kani::cover!(true, \"jlreq-law-branch:b\");\n kani::cover!(true, \"jlreq-law-reached\");\n}\n",
        );
        assert!(
            mentions(&findings, "the assertion `holds` is not labeled"),
            "{findings:?}"
        );
        assert!(
            mentions(
                &findings,
                "the assertion `jlreq-law-assertion:` is not labeled"
            ),
            "{findings:?}"
        );
        assert!(
            mentions(&findings, "the cover `some branch` is labeled neither"),
            "{findings:?}"
        );
        assert!(
            mentions(&findings, "states `jlreq-law-branch:b` more than once"),
            "{findings:?}"
        );
    }

    #[test]
    fn a_harness_must_end_with_the_reached_cover() {
        for body in [
            "kani::assert(true, \"jlreq-law-assertion:a\");",
            "kani::cover!(true, \"jlreq-law-reached\"); kani::assert(true, \"jlreq-law-assertion:a\");",
            "kani::assert(true, \"jlreq-law-assertion:a\"); kani::cover!(false, \"jlreq-law-reached\");",
            "kani::assert(true, \"jlreq-law-assertion:a\"); kani::cover!(true, \"jlreq-law-branch:b\");",
            "kani::assert(true, \"jlreq-law-assertion:a\"); kani::assume(true);",
        ] {
            let (_, findings) = read(&format!("#[kani::proof]\nfn f() {{ {body} }}\n"));
            assert!(
                mentions(&findings, "does not end with `kani::cover!(true"),
                "{body}: {findings:?}"
            );
        }
    }

    #[test]
    fn a_harness_the_gate_cannot_reach_or_that_expects_failure_is_a_finding() {
        {
            let (harnesses, findings) = read(
                "mod inner {\n #[kani::proof]\n fn hidden() {}\n}\n\nfn helper() { kani::assert(true, \"jlreq-law-assertion:a\"); }\n",
            );
            assert_eq!(harnesses, []);
            assert!(
                mentions(&findings, "declares the module `inner`"),
                "{findings:?}"
            );
            assert!(
                mentions(&findings, "`helper` is not a harness"),
                "{findings:?}"
            );
            assert!(
                mentions(&findings, "has 1 `#[kani::proof]`"),
                "{findings:?}"
            );
            assert!(mentions(&findings, "states no harness"), "{findings:?}");
        }

        {
            let (_, findings) = read(
                "#[kani::proof]\n#[kani::should_panic]\nfn f() { kani::assert(false, \"jlreq-law-assertion:a\"); kani::cover!(true, \"jlreq-law-reached\"); }\n",
            );
            assert!(mentions(&findings, "expects a failure"), "{findings:?}");
        }

        {
            let (_, findings) = read("fn (");
            assert!(mentions(&findings, "does not parse"), "{findings:?}");
        }
    }

    #[test]
    fn a_harness_that_names_its_own_solver_is_a_finding() {
        let named =
            WELL_FORMED.replace("#[kani::proof]", "#[kani::proof]\n#[kani::solver(minisat)]");
        let (_, findings) = read(&named);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(mentions(&findings, "names its own solver"), "{findings:?}");
    }

    #[test]
    fn a_harness_module_is_declared_under_cfg_kani_and_no_other_way() {
        let declared = "use x;\n\n/// The proofs.\n#[cfg(kani)]\nmod kani_laws;\n";
        assert_eq!(declaration_finding("a.rs", declared), None);
        for (source, expected) in [
            ("mod kani_laws;\n", "otherwise than"),
            ("#[cfg(test)]\nmod kani_laws;\n", "otherwise than"),
            (
                "#[cfg(kani)]\n#[path = \"x.rs\"]\nmod kani_laws;\n",
                "otherwise than",
            ),
            (
                "#[cfg(kani)]\npub(crate) mod kani_laws;\n",
                "otherwise than",
            ),
            ("#[cfg(kani)]\nmod kani_laws {}\n", "otherwise than"),
            (
                "#[cfg(any(kani, test))]\nmod kani_laws;\n",
                "otherwise than",
            ),
            ("mod other;\n", "declares no `mod kani_laws;`"),
            (
                "#[cfg(kani)]\nmod kani_laws;\n#[cfg(kani)]\nmod kani_laws;\n",
                "2 times",
            ),
            ("mod (", "does not parse"),
        ] {
            let finding = declaration_finding("a.rs", source).unwrap_or_default();
            assert!(finding.contains(expected), "{source}: {finding}");
        }
    }

    #[test]
    fn a_harness_file_is_located_by_its_path() {
        assert_eq!(
            locate("crates/jlreq-core/src/model/kani_laws.rs"),
            Some(Location {
                package: "crates/jlreq-core".to_owned(),
                module: "model::kani_laws".to_owned(),
                parents: vec![
                    "crates/jlreq-core/src/model.rs".to_owned(),
                    "crates/jlreq-core/src/model/mod.rs".to_owned()
                ],
            })
        );
        assert_eq!(
            locate("x/src/kani_laws.rs").map(|location| (location.module, location.parents)),
            Some(("kani_laws".to_owned(), vec!["x/src/lib.rs".to_owned()]))
        );
        assert_eq!(
            locate("x/src/a/b/kani_laws.rs").map(|location| location.module),
            Some("a::b::kani_laws".to_owned())
        );
        assert_eq!(locate("fuzz/kani_laws.rs"), None);
    }

    #[test]
    fn a_package_name_is_read_from_the_package_table_only() {
        assert_eq!(
            package_name("[package]\nname = \"jlreq-core\" # the core\n\n[lib]\nname = \"x\"\n"),
            Some("jlreq-core")
        );
        assert_eq!(package_name("[lib]\nname = \"x\"\n"), None);
    }

    #[test]
    fn a_kani_path_is_one_that_starts_with_kani_in_code() {
        assert!(names_kani_path("kani::proof"));
        assert!(names_kani_path("#[kani::proof]\nfn f() {}"));
        assert!(names_kani_path("fn f() { let x: u8 = kani :: any(); }"));
        assert!(!names_kani_path("// kani::proof\n/// kani::any\nfn f() {}"));
        assert!(!names_kani_path("const S: &str = \"kani::proof\";"));
        assert!(!names_kani_path(
            "#[cfg(kani)]\nmod kani_laws;\nuse crate::kani::GATE;"
        ));
        assert!(!names_kani_path("\"unterminated kani::proof"));
    }

    #[test]
    fn versions_are_read_from_what_cargo_kani_reports() {
        let current = format!("Kani Rust Verifier {KANI_VERSION} (cargo plugin)\nCBMC 6.11.0\n");
        assert_eq!(version_findings(&current), Vec::<String>::new());
        let older = version_findings("Kani Rust Verifier 0.67.0 (cargo plugin)\nCBMC 6.10.0\n");
        assert!(mentions(&older, "reports Kani 0.67.0"), "{older:?}");
        assert!(mentions(&older, "reports CBMC 6.10.0"), "{older:?}");
        let silent = version_findings("");
        assert!(mentions(&silent, "of no version it states"), "{silent:?}");
        assert_eq!(silent.len(), 2);
    }

    #[test]
    fn a_fraction_is_read_as_null_and_nothing_inside_a_string_is_touched() {
        assert_eq!(
            without_fractions(
                r#"{"a": 0.5, "b": -2.2959e-05, "c": 60, "d": "1.5 \" 2e3", "e": -7}"#
            ),
            r#"{"a": null, "b": null, "c": 60, "d": "1.5 \" 2e3", "e": -7}"#
        );
    }

    #[test]
    fn a_passing_report_holds() {
        assert_eq!(
            audited(&report("Success", &passing_checks())),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_failed_harness_or_an_unreached_assertion_or_an_unsatisfied_cover_is_a_finding() {
        let checks = [
            check("assertion", "Unreachable", "jlreq-law-assertion:holds"),
            check("cover", "Unsatisfiable", "jlreq-law-reached"),
            check("unwind", "Failure", "unwinding assertion loop 0"),
            check("cover", "Satisfied", "jlreq-law-branch:unstated"),
        ]
        .join(", ");
        let findings = audited(&report("Failure", &checks));
        assert!(mentions(&findings, "ended `Failure`"), "{findings:?}");
        assert!(
            mentions(
                &findings,
                "the assertion `jlreq-law-assertion:holds` is `Unreachable`"
            ),
            "{findings:?}"
        );
        assert!(
            mentions(
                &findings,
                "the cover `jlreq-law-reached` is `Unsatisfiable`"
            ),
            "{findings:?}"
        );
        assert!(
            mentions(&findings, "`unwinding assertion loop 0` is `Failure`"),
            "{findings:?}"
        );
        assert!(
            mentions(
                &findings,
                "reports `jlreq-law-branch:unstated`, which its body does not"
            ),
            "{findings:?}"
        );
    }

    #[test]
    fn a_label_missing_from_the_report_or_reported_twice_is_a_finding() {
        let missing = audited(&report(
            "Success",
            &check("cover", "Satisfied", "jlreq-law-reached"),
        ));
        assert!(
            mentions(
                &missing,
                "`jlreq-law-assertion:holds` is in Kani's report 0 time(s)"
            ),
            "{missing:?}"
        );
        let twice = [
            passing_checks(),
            check("assertion", "Success", "jlreq-law-assertion:holds"),
        ]
        .join(", ");
        {
            let findings = audited(&report("Success", &twice));
            assert!(mentions(&findings, "report 2 time(s)"), "{findings:?}");
        }

        {
            let miscategorized = [
                check("cover", "Success", "jlreq-law-assertion:holds"),
                check("cover", "Satisfied", "jlreq-law-reached"),
            ]
            .join(", ");
            let findings = audited(&report("Success", &miscategorized));
            assert!(
                mentions(&findings, "is reported in the category `cover`"),
                "{findings:?}"
            );
            assert_eq!(findings.len(), 1, "{findings:?}");
        }
    }

    #[test]
    fn a_harness_that_did_not_run_ran_twice_or_was_never_stated_is_a_finding() {
        {
            let mut findings = Vec::new();
            let mut more = stated();
            more.push(Harness {
                id: "a::kani_laws::other".to_owned(),
                assertions: Vec::new(),
                covers: Vec::new(),
            });
            audit(
                "x",
                &report("Success", &passing_checks()),
                &more,
                &mut findings,
            );
            assert!(
                mentions(&findings, "`a::kani_laws::other` did not run"),
                "{findings:?}"
            );
        }

        {
            let doubled = Json::parse(&format!(
                r#"{{"tools": {{"kani": "0.68.0", "cbmc": "6.11.0"}}, "verification_results": {{"results": [{run}, {run}, {{"harness_id": "b::extra", "status": "Success", "checks": []}}, {{"status": "Success"}}]}}}}"#,
                run = format!(
                    r#"{{"harness_id": "a::kani_laws::law", "status": "Success", "checks": [{checks}]}}"#,
                    checks = passing_checks()
                )
            ))
            .expect("the fixture reads");
            let findings = audited(&doubled);
            assert!(mentions(&findings, "ran 2 times"), "{findings:?}");
            assert!(mentions(&findings, "Kani ran `b::extra`"), "{findings:?}");
            assert!(
                mentions(&findings, "a result names no harness"),
                "{findings:?}"
            );
        }
    }

    #[test]
    fn an_export_from_another_checker_or_without_results_is_a_finding() {
        {
            let findings = audited(
                &Json::parse(r#"{"tools": {"kani": "0.67.0", "cbmc": "6.10.0 (cbmc-6.10.0)"}}"#)
                    .expect("the fixture reads"),
            );
            assert!(
                mentions(&findings, "written by Kani 0.67.0"),
                "{findings:?}"
            );
            assert!(
                mentions(&findings, "checked by CBMC 6.10.0"),
                "{findings:?}"
            );
            assert!(
                mentions(&findings, "holds no verification results"),
                "{findings:?}"
            );
        }

        {
            let findings = audited(
                &Json::parse(
                    r#"{"verification_results": {"results": [{"harness_id": "a::kani_laws::law"}]}}"#,
                )
                .expect("the fixture reads"),
            );
            assert!(
                mentions(&findings, "of no version it states"),
                "{findings:?}"
            );
            assert!(mentions(&findings, "ended unstated"), "{findings:?}");
            assert!(mentions(&findings, "reports no checks"), "{findings:?}");
        }
    }

    #[test]
    fn one_run_names_every_harness_and_gives_up_a_proof_after_an_hour() {
        let package = Package {
            name: "a".to_owned(),
            harnesses: stated(),
        };
        let binary = super::ProofTarget::Binary("b".to_owned());
        for (target, words) in [
            (super::ProofTarget::Library, &["--lib"][..]),
            (binary, &["--bin", "b"]),
        ] {
            let expected = [
                &["kani", "-p", "a", "--exact"][..],
                words,
                &["--harness", "a::kani_laws::law"],
                &["-Z", "unstable-options", "--harness-timeout", "1h"],
                &["--output-format", "terse", "--export-json", "a.json"],
            ]
            .concat();
            let export = std::path::Path::new("a.json");
            assert_eq!(proof_arguments(&package, &target, export), expected);
        }
    }

    #[test]
    fn the_parts_of_the_gate_hold_every_harness_once() {
        let package = |name: &str, laws: &[&str]| Package {
            name: name.to_owned(),
            harnesses: laws
                .iter()
                .map(|law| Harness {
                    id: format!("{name}::{law}"),
                    assertions: Vec::new(),
                    covers: Vec::new(),
                })
                .collect(),
        };
        let whole = [
            package("a", &["x", "y", "z"]),
            package("b", &["x", "y", "z"]),
        ];
        let part = |arguments: &[&str]| {
            let arguments: Vec<_> = arguments.iter().copied().map(str::to_owned).collect();
            selected(&arguments, whole.to_vec())
        };
        let first = vec![package("a", &["x"]), package("b", &["y"])];
        let second = vec![package("a", &["y"]), package("b", &["z"])];
        assert_eq!(part(&[]), Some(whole.to_vec()));
        assert_eq!(part(&["1/4"]), Some(first));
        assert_eq!(part(&["2/4"]), Some(second));
        assert_eq!(part(&["3/4"]), Some(vec![package("a", &["z"])]));
        assert_eq!(part(&["4/4"]), Some(vec![package("b", &["x"])]));
        for none in [&["0/4"][..], &["5/4"], &["7/7"], &["4"], &["1/4", "2/4"]] {
            assert_eq!(part(none), None, "{none:?}");
        }
    }

    #[test]
    fn an_argument_that_names_no_part_is_refused_before_a_proof() {
        let refused = run(&["--list".to_owned()]).expect_err("the gate has no list");
        assert_eq!(
            refused.to_string(),
            "kani proves every harness, or one part such as `2/8`, observed `--list`"
        );
    }

    #[test]
    fn the_census_counts_harnesses_crates_and_labels() {
        let packages = [
            Package {
                name: "a".to_owned(),
                harnesses: stated(),
            },
            Package {
                name: "b".to_owned(),
                harnesses: stated(),
            },
        ];
        assert_eq!(
            census(&packages),
            "the source states 2 harness(es) in 2 crate(s), with 2 labeled assertion(s) and 2 \
             cover(s)"
        );
    }

    #[test]
    fn no_product_source_writes_a_kani_path_outside_a_harness_file() {
        let root = workspace_root().expect("the workspace root");
        let mut findings = Vec::new();
        stray_paths(&root, &mut findings).expect("the sources read");
        assert!(findings.is_empty(), "{findings:?}");
    }

    fn without_layout_law(packages: &[Package], missing: &str) -> Vec<Package> {
        let mut reduced = packages.to_vec();
        for package in &mut reduced {
            package
                .harnesses
                .retain(|proof| !proof.id.ends_with(missing));
            for proof in &mut package.harnesses {
                proof.assertions.retain(|name| !name.ends_with(missing));
                proof.covers.retain(|name| !name.ends_with(missing));
            }
        }
        assert!(reduced != packages, "source lacks {missing}");
        reduced
    }

    #[test]
    fn the_search_proofs_cannot_assume_the_width_order() {
        let mut findings = Vec::new();
        harnesses_in(
            "crates/jlreq-core/src/pipeline/search/kani_laws.rs",
            "pipeline::search::kani_laws",
            WELL_FORMED,
            &mut findings,
        );
        assert!(mentions(&findings, "kani::assume"));
    }

    #[test]
    fn the_search_proofs_account_for_the_terminal_reserve() {
        let root = workspace_root().expect("workspace");
        let mut findings = Vec::new();
        let packages = collect(&root, &mut findings).expect("proof sources");
        assert!(findings.is_empty(), "{findings:?}");
        let target = "pipeline::search::kani_laws::terminal_space_and_body_fit_the_prefix_reserve";
        assert!(
            packages
                .iter()
                .flat_map(|p| &p.harnesses)
                .any(|proof| proof.id == target)
        );
    }

    #[test]
    fn complete_packages_cannot_hide_missing_layout_laws() {
        let root = workspace_root().expect("workspace");
        let mut findings = Vec::new();
        let packages = collect(&root, &mut findings).expect("proof sources");
        assert!(findings.is_empty(), "{findings:?}");
        for missing in [
            "ruby_spacing_slots_use_the_actual_text_class_before_role_overrides",
            "actual-latin-text-slots-ignore-structural-role-labels",
            "japanese-text-keeps-a-slot-under-proportional-metrics",
            "actual-unit-symbol-roles",
            "actual-quantity-symbol-roles",
            "actual-latin-text",
            "actual-japanese-text",
            "slot-classes-apply-to-the-exact-characters-and-context",
            "latin-source-classes-match-the-production-classifier",
            "ideographs-source-classes-match-the-production-classifier",
            "horizontal-source-class",
            "vertical-source-class",
            "search_pruning_threshold_matches_exact_wide_difference",
            "terminal_space_and_body_fit_the_prefix_reserve",
            "the-terminal-gap-pays-for-its-reduction",
            "a-terminal-gap-and-body-beside-an-interior",
            "the-line-spends-the-entire-terminal-reserve",
            "width_steps_charge_only_the_unspent_measurement",
            "width-step-matches-the-exact-net-advance",
            "the-cost-uses-at-least-the-constructed-minimum",
            "saturated-step-prices-less-than-the-original-body",
            "overdrawn-step-disables-pruning",
            "the-terminal-reserve-rejects-an-unsafe-prefix",
            "ordered_prefixes_price_every_start_before_the_terminal_cluster",
            "every_native_floor_center_has_exact_gap_and_gain_coordinates",
            "every-admitted-floor-input-is-generated-with-its-source-parity",
            "floor-coordinates-reconstruct-the-stop-measure-and-exact-spacing",
            "floor-coordinates-keep-every-native-field-component",
            "the-predecessor-belongs-to-the-tested-unsigned-domain",
            "positive-even-floor-gap",
            "zero-odd-floor-gap",
            "floor-reconstruction-at-the-maximum-measure",
            "positive_native_center_floor_even_spacing_is_minimal_for_every_smaller_amount",
            "positive_native_center_floor_odd_spacing_is_minimal_for_every_smaller_amount",
            "the-previous-floor-physical-spacing-cannot-fill-the-center-field",
            "every-smaller-nonnegative-physical-spacing-leaves-the-floor-center-field-short",
            "minimum-width-excludes-the-terminal-advance",
            "moving-the-start-forward-cannot-increase-the-width-floor",
            "empty-and-singleton-width-floors-are-zero",
            "an-empty-internal-advance-preserves-the-bound",
            "an-earlier-start-can-increase-the-bound",
            "an-excluded-terminal-can-reach-the-signed-limit",
            "a-zero-origin-can-retain-the-largest-interior-bound",
            "pruned-width-cannot-improve-search-rank",
            "equal-overrun-lower-bound",
            "start-breaks-equal-cost",
            "line-badness-saturates-at-the-ceiling",
            "default-composition-cost-fits-u128",
            "overflow-refused-even-with-maximum-limit",
            "transition-refusal-preserves-resource-and-bounded-observation",
            "preserve-the-optimum-at-the-cost-ceiling",
            "three-line-region-geometry-matches-brute-force",
            "region-break-penalties-match-independent-model",
            "unequal-weights-trailing",
        ] {
            let reduced = without_layout_law(&packages, missing);
            let mut errors = Vec::new();
            super::check_inventory(&reduced, &mut errors);
            assert!(
                errors.iter().any(|message| message.contains(missing)),
                "accepted the loss of {missing} with {errors:?}"
            );
        }
    }

    #[test]
    fn the_quotient_proof_states_a_remainder_and_no_second_division() {
        let root = workspace_root().expect("workspace");
        let mut findings = Vec::new();
        let packages = collect(&root, &mut findings).expect("proof sources");
        let name = "units::kani_laws::the_block_em_gives_an_exact_truncated_quotient";
        let stated = packages
            .iter()
            .flat_map(|package| &package.harnesses)
            .find(|harness| harness.id == name)
            .map(|harness| harness.assertions.as_slice())
            .unwrap_or_default();
        assert_eq!(
            stated,
            [
                "jlreq-law-assertion:the-rest-is-smaller-than-the-block-em",
                "jlreq-law-assertion:the-rest-keeps-the-sign-of-the-product",
            ]
        );
    }

    #[test]
    fn an_assertion_label_cannot_stand_in_for_a_check() {
        for replacement in [
            "true",
            "!false",
            "(value) == value",
            "value <= value",
            "double(value) == value + value || true",
            "!(false && value != 0)",
        ] {
            let source = WELL_FORMED.replace("double(value) == value + value", replacement);
            let (_, findings) = read(&source);
            assert!(
                findings
                    .iter()
                    .any(|issue| issue.contains("doubling-is-adding")
                        && issue.contains("always true")),
                "accepted {replacement} with {findings:?}"
            );
        }
    }

    #[test]
    fn proportional_remainders_require_both_directions_with_unequal_weights() {
        let root = workspace_root().expect("workspace");
        let mut findings = Vec::new();
        let packages = collect(&root, &mut findings).expect("proof sources");
        assert!(findings.is_empty(), "{findings:?}");
        let shares = packages.iter()
            .filter(|package| package.name == "jlreq-core")
            .flat_map(|package| &package.harnesses)
            .find(|proof| proof.id == "pipeline::placement::kani_laws::proportional_shares_preserve_total_quota_and_direction")
            .expect("proportional distribution proof");
        assert!(
            shares
                .assertions
                .iter()
                .any(|name| name
                    == "jlreq-law-assertion:fractional-sites-round-up-in-remainder-order"),
            "nonuniform shares lack a direction check"
        );
        for required in [
            "jlreq-law-branch:unequal-weights-leading",
            "jlreq-law-branch:unequal-weights-trailing",
        ] {
            assert!(
                shares.covers.iter().any(|name| name == required),
                "{required}"
            );
        }
    }

    #[test]
    fn the_tree_states_well_formed_harnesses_in_every_verified_package() {
        let root = workspace_root().expect("the workspace root");
        let mut findings = Vec::new();
        let packages = collect(&root, &mut findings).expect("the harness files read");
        assert!(findings.is_empty(), "{findings:?}");
        let named: Vec<&str> = packages.iter().map(|each| each.name.as_str()).collect();
        assert_eq!(named, ["jlreq-conformance", "jlreq-core", "jlreq", "xtask"]);
        assert!(
            packages
                .iter()
                .all(|Package { harnesses, .. }| !harnesses.is_empty()),
            "{packages:?}"
        );
        let conformance = packages
            .iter()
            .find(|package| package.name == "jlreq-conformance")
            .expect("the conformance proofs are required");
        assert_eq!(
            conformance
                .harnesses
                .iter()
                .map(|harness| harness.id.as_str())
                .collect::<Vec<_>>(),
            [
                "runner::process::kani_laws::failed_or_completed_engine_work_is_terminal",
                "runner::process::kani_laws::retained_and_discarded_bytes_partition_every_read",
                "transport::kani_laws::blank_lines_accept_only_rfc_whitespace",
                "transport::kani_laws::a_measured_dimension_is_a_strictly_positive_protocol_integer",
                "transport::kani_laws::recorded_pages_follow_both_the_spread_and_the_preceding_side",
                "transport::kani_laws::engine_identity_checks_the_version_before_the_revision_and_identifier",
                "transport::kani_laws::short_number_tokens_require_a_digit_and_disallow_leading_zeroes",
                "transport::kani_laws::chunk_accounting_accepts_exactly_representable_in_limit_sums",
                "transport::kani_laws::decoding_agrees_with_rfc_3629_through_four_bytes",
                "transport::kani_laws::a_pair_of_suite_rules_needs_two_distinct_nonempty_names",
            ]
        );
        let tooling = packages
            .iter()
            .find(|package| package.name == "xtask")
            .expect("the formatting and dependency scope proofs are required");
        assert_eq!(
            tooling
                .harnesses
                .iter()
                .map(|harness| harness.id.as_str())
                .collect::<Vec<_>>(),
            [
                "api::source::kani_laws::module_files_require_exactly_one_source",
                "classes::kani_laws::range_counts_match_wide_inclusive_lengths",
                "comments::scan::kani_laws::one_scalar_advances_to_the_end_exactly_once",
                "conform::kani_laws::the_reader_counts_only_consumed_line_feeds",
                "defects::kani_laws::a_table_reference_is_exactly_one_above_the_caption",
                "engines::kani_laws::a_prefix_adds_two_unrestricted_partition_sizes",
                "kani_container::policy::kani_laws::normalized_durations_keep_exact_deadlines_operation_caps_and_cleanup_reserve",
                "kani_container::policy::kani_laws::completion_keeps_all_four_result_states_and_exact_payloads",
                "purity::kani_laws::development_only_dependencies_keep_their_scope",
                "shared::kani_laws::the_total_rejects_overflow_in_any_position",
                "spacing::kani_laws::spacing_terms_keep_first_writer_rejection",
            ]
        );
    }

    /// Whether some line of `text`, trimmed, is exactly `wanted`.
    fn has_line(text: &str, wanted: &str) -> bool {
        text.lines().any(|line| line.trim() == wanted)
    }

    #[test]
    fn the_tools_that_install_kani_pin_the_version_this_gate_names() {
        let root = workspace_root().expect("the workspace root");
        let mise = std::fs::read_to_string(root.join("mise.toml")).expect("mise.toml reads");
        assert!(
            has_line(
                &mise,
                &format!("\"cargo:kani-verifier\" = \"{KANI_VERSION}\"")
            ),
            "mise.toml pins kani-verifier {KANI_VERSION}; xtask/tests/workflows.rs holds every tool CI installs to the version mise.toml pins"
        );
        let workflow = std::fs::read_to_string(root.join(".github/workflows/release-check.yml"))
            .expect("the release check workflow reads");
        assert!(
            has_line(&workflow, &format!("tool: kani-verifier@{KANI_VERSION}")),
            "the `gates` job installs kani-verifier {KANI_VERSION}"
        );
        assert!(
            has_line(
                &workflow,
                &format!("key: kani-{KANI_VERSION}-${{{{ runner.os }}}}-${{{{ runner.arch }}}}")
            ),
            "the `gates` job caches the bundle of kani-verifier {KANI_VERSION} under its own key"
        );
        let justfile = std::fs::read_to_string(root.join("Justfile")).expect("the Justfile reads");
        assert!(
            has_line(
                &justfile,
                &format!("kani_bundle := \"~/.kani/kani-{KANI_VERSION}\"")
            ),
            "`just kani-setup` reads the bundle of kani-verifier {KANI_VERSION}"
        );
    }
}
