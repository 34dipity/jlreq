// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `api` gate.
//!
//! Holds the released 0.1.0 surface exactly to `docs/public-api.toml`, including the bidirectional mapping from all 23 specification questions to dedicated Style enums.
//! The retired pre-0.1 crate surfaces are deliberately outside this gate.
//! Their structural parser remains unit-tested for repository archaeology, but is inactive unless somebody restores the deleted `docs/api-frozen.toml` control.
//!
//! That historical parser checked four things, each against its control file rather than against a list kept here, so that relaxing any of them is a reviewed edit to a code-owned file, and a fifth is checked about the gate itself:
//!
//! - every public type is `#[non_exhaustive]` unless `[[exempt]]` names it — and an `[[exempt]]` entry whose type turns out to be `#[non_exhaustive]` after all is a relaxation nobody needs, reported so the list cannot rot into permission for a decision the code has already reversed;
//! - every `[[frozen]]` projection still exists, is public, is inherent to the type it projects, takes a receiver, and answers with a set that cannot grow — `bool`, or a type `[[exempt]]` records the specification as closing.
//!   A projection whose answer set grows is exactly the outcome ADR 0012 forbids, and it is the part of that decision a signature can be read for;
//! - every `#[non_exhaustive]` type an adopter has to pass in can still be obtained;
//! - no `[[forbidden]]` shape appears, matched against declared item identifiers only;
//! - nothing in the published surface is a name this reader failed to resolve, because a gate blind to part of what it governs must say so rather than pass.
//!
//! # The two pinned definitions, and one stated widening
//!
//! *Input position* and *named constructor* are pinned in `docs/design/api-spine.md` rather than settled by whatever the code turns out to do.
//! A public type is in an input position when it appears in the parameter list of a public function anywhere in the workspace other than as the receiver, including inside a reference, a slice, a range,
//! an `Option` or a `Result`.
//! A named constructor is an associated function returning `Self`, `Result<Self, _>` or `Option<Self>`.
//!
//! This gate reads "associated function" as one *without* a receiver, because the same decision puts consuming builder methods in a separate category, and a builder needing a `Self` to start from is not how a caller obtains the first one.
//!
//! It then checks something wider than the pinned sentence, and says so here and in its own output rather than taking the widening silently.
//! ADR 0012 states the purpose of this check as "otherwise the type is unconstructible and the compatibility regime has quietly made the API unusable", and three types of the published design are unconstructible under the sentence while being perfectly obtainable in fact: `Policy` is named (`Policy::JLREQ`), `Question` is enumerated (`Question::ALL`, `Question::KINSOKU_LEVEL`),
//! and `Choice` is reached through `Question::permits`.
//! None of the three may gain a constructor — a public `Question::new(u16)` would hand a caller an ordinal with no row in the generated policy space — so the sentence applied to the letter fails on the design it protects, which is the one thing ADR 0012 says a gate must not do.
//!
//! So the gate asks the question the decision asks: starting from nothing, can a caller outside the crate get one?
//! A type is obtainable when some public item of its own crate hands it over and the caller can reach that item — an associated constant, a function with no receiver, or a method on a type that is itself obtainable — iterated to a fixed point.
//! Every named constructor satisfies it, a builder method alone does not, and a sealed input with no public producer anywhere still fails, which is the failure the check exists for.
//! The API spine's sentence is what should gain the clause; until it does, this note and the gate's own output carry it.
//!
//! The requirement itself falls only on the types `#[non_exhaustive]` genuinely seals: a struct or a union, whose literal a caller outside the crate cannot write, and an enum every variant of which is itself `#[non_exhaustive]`.
//! A plain `#[non_exhaustive]` enum leaves every variant nameable, so the failure the check exists to prevent cannot occur there, and demanding a constructor for `Frame` or `Role` would be the same gate failing on the same design.
//!
//! # How the surface is read
//!
//! Hand-rolled: this reader was written while `xtask` had no dependencies, before `crate::syntax` brought it a Rust parser, and it still reads the source text itself.
//! Sources are stripped of comments and of string and character literals — so prose naming a forbidden word is not a finding — then read as items: types with their attributes, functions with their parameter and result types, associated constants with their declared type, and macro-generated surfaces, whose expansions are instantiated at each invocation.
//!
//! Visibility is read literally: a type is public when it is declared `pub`, whether or not a `pub use` re-exports it.
//! That is the outer bound and it fails closed — a `pub` type is one export line away from an adopter's hands, so holding it to the frozen shape now is what keeps the shape from being decided by that line.
//! The 0.1.0 surface governed by the active path covers the `jlreq` facade plus the `jlreq_core` root and style namespace, compared exactly with `docs/public-api.toml`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use crate::shared::{self, Gate};

mod answers;
mod checks;
#[cfg(test)]
mod contract;
#[cfg(test)]
mod exports;
mod operations;
#[cfg(test)]
mod policy;
mod source;

/// The `api` gate, as the dispatcher sees it.
pub(crate) const GATE: Gate = Gate {
    name: "api",
    purpose: "jlreq and jlreq-core match docs/public-api.toml and all typed Style mappings exactly",
    reference: concat!(
        "docs/adr/0012-outcome-and-detail-compatibility.md ",
        "and docs/design/api-spine.md"
    ),
    run,
};

/// Read the control file and the workspace, report what was examined, and check it.
/// Takes no arguments.
fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    if let Some(first) = arguments.first() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the api gate takes no arguments; got `{first}`"),
        ));
    }
    let root = shared::workspace_root()?;
    let mut violations = Vec::new();

    if fs::metadata(root.join("docs").join("api-frozen.toml"))
        .is_ok_and(|metadata| metadata.is_file())
    {
        let control = Control::read(&root)?;
        let surface = Surface::read(&root)?;
        control.resolve_against(&surface)?;
        report(&control, &surface)?;
        check_readability(&surface, &mut violations);
        check_exhaustiveness(&control, &surface, &mut violations);
        check_projections(&control, &surface, &mut violations);
        check_construction(&surface, &mut violations);
        check_forbidden_names(&control, &surface, &mut violations);
        check_forbidden_signatures(&control, &surface, &mut violations);
        if let Some(derived) = derived_questions(&root)? {
            violations.extend(check_closed_choices(&control, &derived));
        }
    }
    let mut sources = source::Sources::read(&root)?;
    check_policy_space(&root, &mut sources, &mut violations)?;
    check_zero_one_zero_allowlist(&root, &mut sources, &mut violations)?;
    check_sealed_traits(&root, &mut sources, &mut violations)?;
    println!("api: checked both public Rust libraries against docs/public-api.toml");
    Ok(violations)
}

/// One public module whose directly exported item names are frozen for 0.1.0.
#[derive(Debug)]
struct AllowedModule {
    /// A crate root, or a public module path such as `jlreq_core::style`.
    path: String,
    /// Every directly nameable item in that module, in no significant order.
    items: BTreeSet<String>,
}

/// One specification choice mapped onto its dedicated public Rust enum.
#[derive(Debug)]
struct StyleChoiceMapping {
    /// Stable dotted path from `spec/derived/questions.tsv`.
    question: String,
    /// Public enum in `jlreq_core::style`.
    rust_type: String,
    /// Number of choices the dated specification records.
    count: usize,
}

/// Read the explicit 0.1.0 surface and reject missing, extra, or duplicated module rows.
fn allowed_modules(root: &Path) -> io::Result<Vec<AllowedModule>> {
    let path = root.join("docs").join("public-api.toml");
    let text = fs::read_to_string(path)?;
    let entries = entries_of(&text);
    let mut modules = Vec::new();
    let mut paths = BTreeSet::new();
    for entry in entries.iter().filter(|entry| entry.table == "module") {
        let module_path = entry.single("path").ok_or_else(|| {
            malformed("a `[[module]]` entry in docs/public-api.toml has no path".to_owned())
        })?;
        let items: BTreeSet<String> = entry.list("items").iter().cloned().collect();
        if items.is_empty() {
            return Err(malformed(format!(
                "the `[[module]]` entry for `{module_path}` in docs/public-api.toml has no items"
            )));
        }
        if !paths.insert(module_path.to_owned()) {
            return Err(malformed(format!(
                "docs/public-api.toml lists the module `{module_path}` more than once"
            )));
        }
        modules.push(AllowedModule {
            path: module_path.to_owned(),
            items,
        });
    }
    if modules.is_empty() {
        return Err(malformed(
            "docs/public-api.toml has no `[[module]]` entries".to_owned(),
        ));
    }
    Ok(modules)
}

/// Read the complete mapping from specification questions to typed public enums.
fn style_choice_mappings(root: &Path) -> io::Result<Vec<StyleChoiceMapping>> {
    let path = root.join("docs").join("public-api.toml");
    let text = fs::read_to_string(path)?;
    let entries = entries_of(&text);
    let mut mappings = Vec::new();
    for entry in entries.iter().filter(|entry| entry.table == "style_choice") {
        let question = entry
            .single("question")
            .ok_or_else(|| malformed("a `[[style_choice]]` entry has no `question`".to_owned()))?;
        let rust_type = entry
            .single("type")
            .ok_or_else(|| malformed(format!("the style choice `{question}` has no `type`")))?;
        let count = entry
            .single("count")
            .and_then(|value| match value.parse() {
                Ok(count) => Some(count),
                Err(_) => None,
            })
            .or_else(|| entry.count("count"))
            .ok_or_else(|| {
                malformed(format!(
                    "the style choice `{question}` has no integer `count`"
                ))
            })?;
        mappings.push(StyleChoiceMapping {
            question: question.to_owned(),
            rust_type: rust_type.to_owned(),
            count,
        });
    }
    if mappings.is_empty() {
        return Err(malformed(
            "docs/public-api.toml has no `[[style_choice]]` entries".to_owned(),
        ));
    }
    Ok(mappings)
}

/// Compare the typed public choices with generated specification data in both directions.
fn check_style_choice_mappings(
    mappings: &[StyleChoiceMapping],
    derived: &[DerivedQuestion],
    style_items: &BTreeSet<String>,
) -> Vec<String> {
    let mut violations = Vec::new();
    let mut seen_questions = BTreeSet::new();
    let mut seen_types = BTreeSet::new();
    for mapping in mappings {
        if !seen_questions.insert(&mapping.question) {
            violations.push(format!(
                "docs/public-api.toml maps `{}` more than once",
                mapping.question
            ));
        }
        if !seen_types.insert(&mapping.rust_type) {
            violations.push(format!(
                "docs/public-api.toml maps more than one question to `{}`",
                mapping.rust_type
            ));
        }
        if !style_items.contains(&mapping.rust_type) {
            violations.push(format!(
                "docs/public-api.toml maps `{}` to `{}`, which jlreq_core::style does not export",
                mapping.question, mapping.rust_type
            ));
        }
        let Some(question) = derived
            .iter()
            .find(|question| question.path == mapping.question)
        else {
            violations.push(format!(
                "docs/public-api.toml maps `{}`, which {POLICY_SPACE} does not record",
                mapping.question
            ));
            continue;
        };
        if mapping.count != question.answers {
            violations.push(format!(
                "`{rust_type}` records {mapped} choices for `{path}`, but {POLICY_SPACE} row `{constant}` records {derived}",
                rust_type = mapping.rust_type,
                mapped = mapping.count,
                path = mapping.question,
                constant = question.constant,
                derived = question.answers
            ));
        }
    }
    for question in derived {
        if !seen_questions.contains(&question.path) {
            violations.push(format!(
                "{POLICY_SPACE} records `{}`, but docs/public-api.toml maps it to no typed enum",
                question.path
            ));
        }
    }
    violations
}

/// Compare one module source with its exact allowlist in both directions.
fn check_allowed_items(allowed: &AllowedModule, source: &str) -> Vec<String> {
    let declarations = match declarations_of(source, "src/lib.rs") {
        Ok(found) => found,
        Err(error) => return vec![format!("invalid Rust module: {error}")],
    };
    let actual: BTreeSet<String> = declarations
        .into_iter()
        .filter(|declaration| {
            declaration.visibility == Visibility::Public && declaration.owner.is_none()
        })
        .map(|declaration| declaration.name)
        .collect();
    let mut violations = Vec::new();
    for missing in allowed.items.difference(&actual) {
        violations.push(format!(
            "docs/public-api.toml allows `{path}::{missing}`, but that item is not exported",
            path = allowed.path
        ));
    }
    for extra in actual.difference(&allowed.items) {
        violations.push(format!(
            "`{path}::{extra}` is exported but absent from docs/public-api.toml",
            path = allowed.path
        ));
    }
    violations
}

/// Hold both public Rust crates to the root and style-module names frozen for 0.1.0.
fn check_zero_one_zero_allowlist(
    root: &Path,
    sources: &mut source::Sources,
    violations: &mut Vec<String>,
) -> io::Result<()> {
    let modules = allowed_modules(root)?;
    for module in &modules {
        violations.extend(check_allowed_items(module, sources.module(&module.path)?));
    }
    violations.extend(operations::check(root, sources, &modules)?);
    println!(
        "api: docs/public-api.toml freezes {items} item name(s) across {modules} public module(s).",
        items = modules
            .iter()
            .map(|module| module.items.len())
            .sum::<usize>(),
        modules = modules.len()
    );
    Ok(())
}

fn check_sealed_traits(
    root: &Path,
    sources: &mut source::Sources,
    violations: &mut Vec<String>,
) -> io::Result<()> {
    let contract = fs::read_to_string(root.join("docs/public-api.toml"))?;
    let sealed = top_level_list(&contract, "sealed");
    if sealed.is_empty() {
        violations.push("docs/public-api.toml lists no sealed traits".to_owned());
        return Ok(());
    }
    for path in sealed {
        let Some((module, name)) = path.rsplit_once("::") else {
            violations.push(format!("`{path}` is not a trait path"));
            continue;
        };
        let file = crate::syntax::parse_file(sources.module(module)?).map_err(io::Error::other)?;
        let Some(item) = file.items.iter().find_map(|item| {
            let syn::Item::Trait(item) = item else {
                return None;
            };
            (item.ident == name).then_some(item)
        }) else {
            violations.push(format!("docs/public-api.toml seals missing trait `{path}`"));
            continue;
        };
        if !matches!(item.vis, syn::Visibility::Public(_)) {
            violations.push(format!(
                "docs/public-api.toml seals non-public trait `{path}`"
            ));
        } else if !has_private_supertrait(item, &file.items) {
            violations.push(format!("`{path}` has no private supertrait"));
        }
    }
    Ok(())
}

fn has_private_supertrait(item: &syn::ItemTrait, siblings: &[syn::Item]) -> bool {
    item.supertraits.iter().any(|bound| {
        let syn::TypeParamBound::Trait(bound) = bound else {
            return false;
        };
        let Some(first) = bound.path.segments.first() else {
            return false;
        };
        if bound.path.segments.len() == 1 {
            return siblings.iter().any(|sibling| {
                matches!(sibling, syn::Item::Trait(candidate)
                    if candidate.ident == first.ident
                        && !matches!(candidate.vis, syn::Visibility::Public(_)))
            });
        }
        siblings.iter().any(|sibling| {
            matches!(sibling, syn::Item::Mod(candidate)
                if candidate.ident == first.ident
                    && !matches!(candidate.vis, syn::Visibility::Public(_)))
        })
    })
}

fn top_level_list(text: &str, wanted: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut open = false;
    for raw in text.lines() {
        let line = without_comment(raw).trim();
        if line.starts_with("[[") {
            break;
        }
        if open {
            values.extend(quoted(line).into_iter().map(str::to_owned));
            open = !outside_strings(line).contains(']');
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != wanted {
            continue;
        }
        values.extend(quoted(value).into_iter().map(str::to_owned));
        let bare = outside_strings(value);
        open = bare.contains('[') && !bare.contains(']');
    }
    values
}

/// One `[[table]]` entry of `docs/api-frozen.toml`.
///
/// A value is kept as the string literals it contains, in order, which is what four of the five tables this gate reads are made of.
/// The fifth, `[[closed_choices]]`, states a `count` that holds no string literal, so a bare integer is kept beside the strings —
/// without it the one table whose whole content is a number would read as empty and the check over it would pass over nothing.
#[derive(Debug, Default)]
struct Entry {
    /// The table name, without its brackets.
    table: String,
    /// The keys of this entry, each with the strings its value holds.
    values: BTreeMap<String, Vec<String>>,
    /// The keys of this entry whose value is a bare integer.
    counts: BTreeMap<String, usize>,
}

impl Entry {
    /// The strings a key holds, or an empty slice when it has none.
    fn list(&self, key: &str) -> &[String] {
        self.values.get(key).map_or(&[], Vec::as_slice)
    }

    /// The single string a key holds.
    fn single(&self, key: &str) -> Option<&str> {
        self.list(key).first().map(String::as_str)
    }

    /// The integer a key holds, when its value is a bare number.
    fn count(&self, key: &str) -> Option<usize> {
        self.counts.get(key).copied()
    }
}

/// A type named by the control file, split into the crate that declares it and its name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct TypePath {
    /// The crate's name as a Rust path segment: `jlreq_spec`.
    crate_path: String,
    /// The type's own name: `Provenance`.
    name: String,
}

impl TypePath {
    /// Split `jlreq_spec::Provenance`.
    fn parse(text: &str) -> Option<Self> {
        let (crate_path, name) = text.split_once("::")?;
        (!crate_path.is_empty() && !name.is_empty() && !name.contains("::")).then(|| Self {
            crate_path: crate_path.to_owned(),
            name: name.to_owned(),
        })
    }
}

impl std::fmt::Display for TypePath {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { crate_path, name } = self;
        write!(formatter, "{crate_path}::{name}")
    }
}

/// `docs/api-frozen.toml`, in the four tables this gate reads.
#[derive(Debug)]
struct Control {
    /// Each open output type and the total accessors that project it.
    frozen: Vec<(TypePath, Vec<String>)>,
    /// Each type allowed to be exhaustive, with the sentence that closes it.
    exempt: Vec<(TypePath, String)>,
    /// Each shape that may never appear, over the crates it is forbidden in.
    forbidden: Vec<Forbidden>,
    /// Each policy question whose answer set may never grow, with the size it is fixed at.
    closed_choices: Vec<ClosedChoices>,
}

/// One `[[closed_choices]]` entry: a question path and the number of answers it may permit.
#[derive(Debug)]
struct ClosedChoices {
    /// The stable dotted path, as `spec/derived/questions.tsv` writes it.
    question: String,
    /// How many answers the specification closes the set at.
    count: usize,
}

/// One `[[forbidden]]` entry: a name guard or a signature guard, over named crates.
#[derive(Debug)]
struct Forbidden {
    /// The crates the guard covers, by package name.
    crates: Vec<String>,
    /// Item identifiers that may not be declared publicly there.
    item_names: Vec<String>,
    /// A whole signature that may not appear there, as `(type, type) -> type`.
    signature: Option<String>,
}

impl Control {
    /// Read and validate `docs/api-frozen.toml`.
    ///
    /// A missing file, an unreadable entry, or a table with no entries at all is an error rather than a pass: an empty `[[forbidden]]` table would switch a guard off in silence, which is the one failure mode a control may not have.
    fn read(root: &Path) -> io::Result<Self> {
        let path = root.join("docs").join("api-frozen.toml");
        let text = fs::read_to_string(&path)?;
        let entries = entries_of(&text);
        let control = Self {
            frozen: frozen_entries(&entries)?,
            exempt: exempt_entries(&entries)?,
            forbidden: forbidden_entries(&entries)?,
            closed_choices: closed_choice_entries(&entries)?,
        };
        for (table, count) in [
            ("frozen", control.frozen.len()),
            ("exempt", control.exempt.len()),
            ("forbidden", control.forbidden.len()),
            ("closed_choices", control.closed_choices.len()),
        ] {
            if count == 0 {
                return Err(malformed(format!(
                    "docs/api-frozen.toml has no `[[{table}]]` entries; this gate reads that \
                     table and an empty one would disable a check in silence"
                )));
            }
        }
        Ok(control)
    }

    /// Every crate the control file names must be a workspace member.
    ///
    /// An entry naming a crate that is not one is an error rather than a no-op, so the file cannot rot into a guard over nothing.
    fn resolve_against(&self, surface: &Surface) -> io::Result<()> {
        for path in self.frozen.iter().map(|(each, _)| each) {
            surface
                .by_path(&path.crate_path)
                .ok_or_else(|| unknown(path))?;
        }
        for path in self.exempt.iter().map(|(each, _)| each) {
            surface
                .by_path(&path.crate_path)
                .ok_or_else(|| unknown(path))?;
        }
        for entry in &self.forbidden {
            for name in &entry.crates {
                if surface.by_name(name).is_none() {
                    return Err(malformed(format!(
                        "docs/api-frozen.toml forbids a shape in `{name}`, which is not a \
                         workspace member"
                    )));
                }
            }
        }
        Ok(())
    }

    /// The sentence closing a type, when the file exempts it from being open.
    fn exemption(&self, path: &TypePath) -> Option<&str> {
        self.exempt
            .iter()
            .find(|(each, _)| each == path)
            .map(|(_, why)| why.as_str())
    }

    /// The names of the exempt types, whose answer sets the specification closes.
    fn closed_type_names(&self) -> BTreeSet<&str> {
        self.exempt
            .iter()
            .map(|(path, _)| path.name.as_str())
            .collect()
    }
}

/// The error for a control file that cannot be read as one.
fn malformed(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// The error for a control entry naming a crate this workspace does not have.
fn unknown(path: &TypePath) -> io::Error {
    malformed(format!(
        "docs/api-frozen.toml names `{path}`, whose crate is not a workspace member"
    ))
}

/// The `[[frozen]]` entries: an open type and the projections that must stay total.
fn frozen_entries(entries: &[Entry]) -> io::Result<Vec<(TypePath, Vec<String>)>> {
    let mut frozen = Vec::new();
    for entry in entries.iter().filter(|entry| entry.table == "frozen") {
        let path = named_type(entry, "frozen")?;
        let projections = entry.list("projections");
        if projections.is_empty() {
            return Err(malformed(format!(
                "the `[[frozen]]` entry for `{path}` names no projections; an open type \
                 without one is what ADR 0012 forbids"
            )));
        }
        frozen.push((path, projections.to_vec()));
    }
    Ok(frozen)
}

/// The `[[exempt]]` entries: a closed type and the sentence that closes it.
fn exempt_entries(entries: &[Entry]) -> io::Result<Vec<(TypePath, String)>> {
    let mut exempt = Vec::new();
    for entry in entries.iter().filter(|entry| entry.table == "exempt") {
        let path = named_type(entry, "exempt")?;
        let why = entry.single("why").ok_or_else(|| {
            malformed(format!(
                "the `[[exempt]]` entry for `{path}` states no reason; an exemption without \
                 the sentence that closes the set is an opinion"
            ))
        })?;
        exempt.push((path, why.to_owned()));
    }
    Ok(exempt)
}

/// The `[[forbidden]]` entries: a name guard or a signature guard.
fn forbidden_entries(entries: &[Entry]) -> io::Result<Vec<Forbidden>> {
    let mut forbidden = Vec::new();
    for entry in entries.iter().filter(|entry| entry.table == "forbidden") {
        let crates = entry.list("crates").to_vec();
        let item_names = entry.list("item_names").to_vec();
        let signature = entry.single("signature").map(str::to_owned);
        if crates.is_empty() || (item_names.is_empty() && signature.is_none()) {
            return Err(malformed(
                "a `[[forbidden]]` entry names no crates, or neither `item_names` nor a \
                 `signature`; it would forbid nothing"
                    .to_owned(),
            ));
        }
        forbidden.push(Forbidden {
            crates,
            item_names,
            signature,
        });
    }
    Ok(forbidden)
}

/// The `[[closed_choices]]` entries: a question path and the size its answer set is fixed at.
///
/// The comment in the control file calls a count that may never grow a control only if it is written down before the data that could grow it, which is exactly the position this table was in until the policy space was derived.
/// It is read now, so the sentence is true.
fn closed_choice_entries(entries: &[Entry]) -> io::Result<Vec<ClosedChoices>> {
    let mut closed = Vec::new();
    for entry in entries
        .iter()
        .filter(|entry| entry.table == "closed_choices")
    {
        let question = entry.single("question").ok_or_else(|| {
            malformed(
                "a `[[closed_choices]]` entry names no `question`; a closed set belongs to \
                 one place JLReq permits more than one answer"
                    .to_owned(),
            )
        })?;
        let count = entry.count("count").ok_or_else(|| {
            malformed(format!(
                "the `[[closed_choices]]` entry for `{question}` states no `count`; the \
                 whole content of the entry is the number the set may never exceed"
            ))
        })?;
        if entry.single("why").is_none() {
            return Err(malformed(format!(
                "the `[[closed_choices]]` entry for `{question}` states no reason; a closed \
                 set without the sentence that closes it is an opinion"
            )));
        }
        closed.push(ClosedChoices {
            question: question.to_owned(),
            count,
        });
    }
    Ok(closed)
}

/// The `type` key of an entry, as a crate and a name.
fn named_type(entry: &Entry, table: &str) -> io::Result<TypePath> {
    let text = entry
        .single("type")
        .ok_or_else(|| malformed(format!("a `[[{table}]]` entry has no `type` key")))?;
    TypePath::parse(text).ok_or_else(|| {
        malformed(format!(
            "the `[[{table}]]` entry `{text}` is not a `crate_path::Type`"
        ))
    })
}

/// Read a TOML document as a list of array-table entries.
///
/// Hand-rolled for the reason the module states, and it understands exactly the shape this repository writes: `[[table]]` headers, `key = "value"` and `key = [...]` on one line or several.
/// Bracket counting is done after the string literals are removed, so a bracket inside a quoted sentence does not open an array.
fn entries_of(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut open: Option<String> = None;

    for raw in text.lines() {
        let line = without_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = array_table(line) {
            entries.push(Entry {
                table: name.to_owned(),
                values: BTreeMap::new(),
                counts: BTreeMap::new(),
            });
            open = None;
            continue;
        }
        let Some(entry) = entries.last_mut() else {
            continue;
        };
        if let Some(key) = open.clone() {
            entry
                .values
                .entry(key)
                .or_default()
                .extend(quoted(line).into_iter().map(str::to_owned));
            if outside_strings(line).contains(']') {
                open = None;
            }
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim().to_owned();
            entry
                .values
                .entry(key.clone())
                .or_default()
                .extend(quoted(value).into_iter().map(str::to_owned));
            let bare = outside_strings(value);
            match bare.trim().parse::<usize>() {
                Ok(number) => {
                    entry.counts.insert(key, number);
                },
                Err(_) if bare.contains('[') && !bare.contains(']') => open = Some(key),
                Err(_) => {},
            }
        }
    }
    entries
}

/// The name inside a `[[table]]` header, if the line is one.
fn array_table(line: &str) -> Option<&str> {
    line.strip_prefix("[[")
        .and_then(|rest| rest.strip_suffix("]]"))
        .map(str::trim)
}

/// Everything before the first `#` that is not inside a string.
fn without_comment(line: &str) -> &str {
    let mut inside = false;
    for (index, character) in line.char_indices() {
        match character {
            '"' => inside = !inside,
            '#' if !inside => return line.get(..index).unwrap_or(line),
            _ => {},
        }
    }
    line
}

/// The string literals on a line, in order, without their quotes.
fn quoted(line: &str) -> Vec<&str> {
    let mut values = Vec::new();
    let mut rest = line;
    while let Some((_, after)) = rest.split_once('"') {
        let Some((value, remainder)) = after.split_once('"') else {
            break;
        };
        values.push(value);
        rest = remainder;
    }
    values
}

/// The line with every quoted string removed, so its brackets can be counted.
fn outside_strings(line: &str) -> String {
    let mut bare = String::new();
    let mut inside = false;
    for character in line.chars() {
        match character {
            '"' => inside = !inside,
            _ if !inside => bare.push(character),
            _ => {},
        }
    }
    bare
}

/// Whether ADR 0012's promise covers a crate, which its own manifest decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Publication {
    /// The crate is published, so its surface is an adopter's.
    Published,
    /// The crate states `publish = false`, so it has no adopters to keep.
    Internal,
}

/// One workspace member and everything it declares.
#[derive(Debug)]
struct Member {
    /// The package name its own manifest declares: `jlreq-unit`.
    name: String,
    /// That name as a Rust path segment: `jlreq_unit`.
    path: String,
    /// Whether the crate is published.
    publication: Publication,
    /// How many source files were read, which the report states.
    files: usize,
    /// Every item the crate declares.
    declarations: Vec<Declaration>,
}

impl Member {
    /// The public types this crate declares.
    fn public_types(&self) -> impl Iterator<Item = &Declaration> {
        self.declarations
            .iter()
            .filter(|each| each.visibility == Visibility::Public && each.kind.is_type())
    }

    /// The declaration of a type this crate declares, public or not.
    fn declared_type(&self, name: &str) -> Option<&Declaration> {
        self.declarations
            .iter()
            .find(|each| each.kind.is_type() && each.name == name)
    }

    /// The public associated items of one type.
    fn associated(&self, type_name: &str) -> impl Iterator<Item = &Declaration> {
        self.declarations.iter().filter(move |each| {
            each.visibility == Visibility::Public
                && each.owner.as_ref().is_some_and(|owner| {
                    owner.association == Association::Inherent && owner.type_name == type_name
                })
        })
    }

    /// The public functions this crate declares, free and associated alike.
    fn public_functions(&self) -> impl Iterator<Item = &Declaration> {
        self.declarations
            .iter()
            .filter(|each| each.kind == Kind::Function && each.visibility == Visibility::Public)
    }
}

/// Every workspace member, read once.
#[derive(Debug)]
struct Surface {
    /// The members, in the order the workspace manifest lists them.
    members: Vec<Member>,
}

impl Surface {
    /// Read every workspace member's sources.
    fn read(root: &Path) -> io::Result<Self> {
        let manifest = fs::read_to_string(root.join("Cargo.toml"))?;
        let listed = workspace_members(&manifest);
        if listed.is_empty() {
            return Err(malformed(
                "Cargo.toml declares no workspace members".to_owned(),
            ));
        }
        let mut members = Vec::new();
        for directory in listed {
            members.push(read_member(&root.join(&directory), &directory)?);
        }
        Ok(Self { members })
    }

    /// Published members in the jlreq release line.
    fn published(&self) -> impl Iterator<Item = &Member> {
        self.members
            .iter()
            .filter(|member| member.publication == Publication::Published || member.name == "jlreq")
    }

    /// A member by its Rust path segment.
    fn by_path(&self, path: &str) -> Option<&Member> {
        self.members.iter().find(|member| member.path == path)
    }

    /// A member by its package name.
    fn by_name(&self, name: &str) -> Option<&Member> {
        self.members.iter().find(|member| member.name == name)
    }

    /// Every type name appearing in an input position anywhere in the workspace.
    ///
    /// The receiver is excluded at parse time and `Self` is resolved to the type it is written in, so a method taking `rhs: Self` puts its own type in an input position,
    /// which it does.
    /// Names are matched without their crate, because a parameter is written with the name and two crates are free to declare the same one; that can only add an obligation, never drop one.
    fn input_positions(&self) -> BTreeSet<&str> {
        let mut names = BTreeSet::new();
        for member in &self.members {
            for declaration in member.public_functions() {
                for parameter in &declaration.signature.parameters {
                    names.extend(
                        parameter
                            .iter()
                            .filter(|token| is_name(token))
                            .map(String::as_str),
                    );
                }
            }
        }
        names
    }
}

/// Read one member: its manifest, then every source file under `src`.
fn read_member(directory: &Path, listed: &str) -> io::Result<Member> {
    let manifest = fs::read_to_string(directory.join("Cargo.toml"))?;
    let name = package_name(&manifest)
        .ok_or_else(|| malformed(format!("{listed}/Cargo.toml declares no package name")))?
        .to_owned();
    let publication = if publishes(&manifest) {
        Publication::Published
    } else {
        Publication::Internal
    };
    let sources = shared::rust_sources(&directory.join("src"))?;
    let mut declarations = Vec::new();
    for source in &sources {
        let file = shared::repository_path(source, directory)?;
        let text = fs::read_to_string(source)?;
        declarations.extend(declarations_of(&text, &file)?);
    }
    Ok(Member {
        path: name.replace('-', "_"),
        name,
        publication,
        files: sources.len(),
        declarations,
    })
}

/// Read the member paths out of the workspace manifest.
///
/// The same one-form scan `shared` performs for the layout core, repeated here because this gate needs every member and not only the core ones, and because a gate module owns its own reading rather than widening what another gate shares.
fn workspace_members(manifest: &str) -> Vec<String> {
    let mut members = Vec::new();
    let mut inside_workspace = false;
    let mut inside_members = false;

    for line in manifest.lines() {
        let line = without_comment(line).trim();
        if line.is_empty() {
            continue;
        }
        if inside_members {
            members.extend(quoted(line).into_iter().map(str::to_owned));
            inside_members = !line.contains(']');
            continue;
        }
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            inside_workspace = header.trim() == "workspace";
            continue;
        }
        if !inside_workspace {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "members" {
            members.extend(quoted(value).into_iter().map(str::to_owned));
            inside_members = !value.contains(']');
        }
    }
    members
}

/// The package name a crate manifest declares.
fn package_name(manifest: &str) -> Option<&str> {
    package_value(manifest, "name").and_then(|value| quoted(value).first().copied())
}

/// Whether a crate manifest leaves itself publishable.
fn publishes(manifest: &str) -> bool {
    package_value(manifest, "publish").is_none_or(|value| value.trim() != "false")
}

/// The raw value of one key of the `[package]` table.
fn package_value<'m>(manifest: &'m str, key: &str) -> Option<&'m str> {
    let mut inside_package = false;
    for line in manifest.lines() {
        let line = without_comment(line).trim();
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            inside_package = header.trim() == "package";
            continue;
        }
        if !inside_package {
            continue;
        }
        let Some((found, value)) = line.split_once('=') else {
            continue;
        };
        if found.trim() == key {
            return Some(value);
        }
    }
    None
}

/// What kind of item a declaration is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `struct`.
    Struct,
    /// `enum`.
    Enum,
    /// `union`.
    Union,
    /// `trait`.
    Trait,
    /// `type`.
    Alias,
    /// `const`.
    Constant,
    /// `static`.
    Static,
    /// `mod`.
    Module,
    /// `fn`.
    Function,
    /// A name a `pub use` publishes, which is how this workspace exports its items.
    Reexport,
}

impl Kind {
    /// Whether this kind declares a type, which is what `#[non_exhaustive]` governs.
    const fn is_type(self) -> bool {
        matches!(self, Self::Struct | Self::Enum | Self::Union)
    }
}

/// Whether an item is written `pub`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Visibility {
    /// Declared `pub`, with no restriction.
    Public,
    /// Private, or restricted to a scope: `pub(crate)`, `pub(super)`, `pub(in ..)`.
    Restricted,
}

/// Whether a type carries `#[non_exhaustive]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Openness {
    /// No `#[non_exhaustive]`: the caller may match it exhaustively and build it.
    Exhaustive,
    /// `#[non_exhaustive]`: jlreq may still add detail here.
    Open,
}

/// Whether `#[non_exhaustive]` leaves a caller any way to name a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Construction {
    /// A value can still be named from outside: any exhaustive type, and an open enum whose variants are not themselves open.
    Nameable,
    /// Nothing outside the crate can name a value, so an entry point is required.
    Sealed,
}

/// Whether an item is gated to test builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gating {
    /// Compiled always.
    Always,
    /// `#[cfg(test)]`: not part of any surface.
    TestOnly,
}

/// How an associated item reaches its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Association {
    /// An inherent `impl Type`.
    Inherent,
    /// An `impl Trait for Type`, which is the trait's surface rather than the type's.
    Trait,
}

/// Whether a function takes a receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Receiver {
    /// An associated function: no `self`.
    Absent,
    /// A method.
    Present,
}

/// The type an associated item belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Owner {
    /// The type's name, without its generic arguments.
    type_name: String,
    /// Whether the item is inherent to it.
    association: Association,
}

/// A function's parameter and result types, with `Self` resolved.
///
/// A constant or a static carries its declared type in `result` and nothing in `parameters`, because the question asked of both is the same one: what type does this item hand the caller.
#[derive(Debug, Clone)]
struct Signature {
    /// Whether a receiver was written.
    receiver: Receiver,
    /// One entry per parameter other than the receiver, as its type's tokens.
    parameters: Vec<Vec<String>>,
    /// The result type's tokens; empty when there is none.
    result: Vec<String>,
}

impl Signature {
    const fn empty() -> Self {
        Self {
            receiver: Receiver::Absent,
            parameters: Vec::new(),
            result: Vec::new(),
        }
    }
}

/// Where a declaration is written.
#[derive(Debug, Clone)]
struct Origin {
    /// The file, relative to the crate directory, with forward slashes.
    file: String,
    /// The line it starts on, counting from one.
    line: usize,
}

/// One item a source file declares.
#[derive(Debug, Clone)]
struct Declaration {
    /// What kind of item it is.
    kind: Kind,
    /// Its identifier.
    name: String,
    /// Whether it is written `pub`.
    visibility: Visibility,
    /// Whether it carries `#[non_exhaustive]`.
    openness: Openness,
    /// Whether a caller outside the crate can name a value of it.
    construction: Construction,
    /// The type it is associated with, when it is an associated item.
    owner: Option<Owner>,
    /// Its types.
    signature: Signature,
    /// Where it is written.
    origin: Origin,
}

impl Declaration {
    /// `jlreq-unit/src/axis.rs:98`, the way a reader finds it.
    fn at(&self, member: &Member) -> String {
        let Origin { file, line } = &self.origin;
        let name = &member.name;
        format!("{name}/{file}:{line}")
    }
}

/// Read every declaration of one source file.
fn declarations_of(source: &str, file: &str) -> io::Result<Vec<Declaration>> {
    let tokens = tokenize(&crate::syntax::code_skeleton(source)?);
    let mut cursor = Cursor::new(&tokens);
    let scope = Scope {
        owner: None,
        default_visibility: Visibility::Restricted,
        file: file.to_owned(),
    };
    let mut found = Found::default();
    parse_block(&mut cursor, &scope, &mut found);
    Ok(found.declarations)
}

/// What one file's parse produces: its declarations, and the macros it defines.
#[derive(Debug, Default)]
struct Found {
    /// Every declaration read so far, including macro expansions.
    declarations: Vec<Declaration>,
    /// The `macro_rules!` surfaces defined so far, in definition order.
    macros: Vec<MacroRules>,
}

/// A `macro_rules!` definition whose expansion declares items.
#[derive(Debug)]
struct MacroRules {
    /// The macro's name.
    name: String,
    /// Its metavariables, in the order the rule's pattern binds them.
    parameters: Vec<String>,
    /// The declarations its expansion makes, still written in metavariables.
    declarations: Vec<Declaration>,
}

/// What a block's items are associated with.
#[derive(Debug, Clone)]
struct Scope {
    /// The type an associated item belongs to.
    owner: Option<Owner>,
    /// The visibility an item takes when it states none: a trait's items are as public as the trait, and everything else is private until it says otherwise.
    default_visibility: Visibility,
    /// The file being read.
    file: String,
}

/// One token: an identifier, a metavariable, a number, or punctuation.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    /// The token's text.
    text: String,
    /// The line it starts on, counting from one.
    line: usize,
}

/// Split cleaned source into tokens.
///
/// `::`, `->` and `=>` are single tokens because the parse reads them as one thing;
/// everything else that is not a name is one character, which keeps bracket counting honest.
fn tokenize(cleaned: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    for (line, source) in (1..).zip(cleaned.split('\n')) {
        let mut chars = source.chars().peekable();
        while let Some(first) = chars.next() {
            if first.is_whitespace() {
                continue;
            }
            let mut text = String::from(first);
            if first == '$' || is_name_start(first) {
                while let Some(c) = chars.next_if(|c| c.is_alphanumeric() || *c == '_') {
                    text.push(c);
                }
            } else if let Some(second) =
                chars.next_if(|&c| matches!((first, c), (':', ':') | ('-' | '=', '>')))
            {
                text.push(second);
            }
            tokens.push(Token { text, line });
        }
    }
    tokens
}

/// Whether a character can start a name.
fn is_name_start(character: char) -> bool {
    character.is_alphabetic() || character == '_'
}

/// Whether a token is a name rather than punctuation.
fn is_name(token: &str) -> bool {
    token.chars().next().is_some_and(is_name_start)
}

/// Whether a token can name a declared item.
///
/// A `macro_rules!` expansion writes the name it declares as a metavariable — `impl $type` — and the invocation binds it.
/// Reading `$type` as a name here is what lets the expansion be instantiated later; a token that is still a metavariable when a check runs would mean an invocation was never matched to its definition, and no check accepts one.
fn is_item_name(token: &str) -> bool {
    is_name(token) || token.starts_with('$')
}

/// A position in a token stream that only moves forward.
#[derive(Debug, Clone, Copy)]
struct Cursor<'t> {
    /// The tokens not yet read.
    rest: &'t [Token],
}

impl<'t> Cursor<'t> {
    /// Start at the first token.
    const fn new(tokens: &'t [Token]) -> Self {
        Self { rest: tokens }
    }

    /// The next token, unread.
    const fn peek(self) -> Option<&'t Token> {
        self.rest.first()
    }

    /// The token after the next one, unread.
    fn peek_second(self) -> Option<&'t Token> {
        self.rest.get(1)
    }

    /// Whether the next token has this text.
    fn at(self, text: &str) -> bool {
        self.peek().is_some_and(|token| token.text == text)
    }

    /// Read the next token.
    fn take(&mut self) -> Option<&'t Token> {
        let (head, tail) = self.rest.split_first()?;
        self.rest = tail;
        Some(head)
    }

    /// Read the next token when it has this text, and report whether it did.
    fn eat(&mut self, text: &str) -> bool {
        let found = self.at(text);
        if found {
            self.take();
        }
        found
    }

    /// Read a name, if one is next.
    fn take_name(&mut self) -> Option<String> {
        let name = self
            .peek()
            .filter(|token| is_item_name(&token.text))?
            .text
            .clone();
        self.take();
        Some(name)
    }

    /// Read a balanced group starting at the opening delimiter, returning what is inside it.
    /// Nothing is read when the opening delimiter is not next.
    fn take_group(&mut self, open: &str, close: &str) -> Vec<Token> {
        let mut inside = Vec::new();
        if !self.eat(open) {
            return inside;
        }
        let mut nested = Vec::new();
        while let Some(token) = self.take() {
            if token.text == open {
                nested.push(token);
            } else if token.text == close && nested.pop().is_none() {
                break;
            }
            inside.push(token.clone());
        }
        inside
    }

    /// Read up to, but not including, the next token with one of these texts that is not nested inside a delimiter.
    ///
    /// The nesting matters: the result type of `const fn identifiers() -> [RuleId; RULES.len()]` contains a semicolon, and a scan that stopped at it would read the rest of the file as the inside of an array and lose every declaration after it — which is exactly what an earlier draft of this gate did, silently, while reporting that it had examined the crate.
    fn take_until(&mut self, stops: &[&str]) -> Vec<Token> {
        let mut taken = Vec::new();
        let mut nested = Vec::new();
        while let Some(token) = self.peek() {
            let text = token.text.as_str();
            if nested.is_empty() && stops.contains(&text) {
                break;
            }
            match text {
                "(" | "[" | "{" | "<" => nested.push(token),
                ")" | "]" | "}" | ">" => {
                    nested.pop();
                },
                _ => {},
            }
            taken.push(token.clone());
            self.take();
        }
        taken
    }

    /// Skip a balanced brace group, or one token when no group is next.
    fn skip_body(&mut self) {
        if self.at("{") {
            self.take_group("{", "}");
        } else {
            self.take();
        }
    }

    /// Skip to the end of a statement, ignoring semicolons inside nested groups.
    fn skip_statement(&mut self) {
        let mut nested = Vec::new();
        while let Some(token) = self.take() {
            match token.text.as_str() {
                "{" | "(" | "[" => nested.push(token),
                "}" | ")" | "]" => {
                    nested.pop();
                },
                ";" if nested.is_empty() => break,
                _ => {},
            }
        }
    }
}

/// The attributes written on the item about to be read.
#[derive(Debug)]
struct Attributes {
    /// Whether `#[non_exhaustive]` is among them.
    openness: Openness,
    /// Whether `#[cfg(test)]` is among them.
    gating: Gating,
}

impl Attributes {
    const fn none() -> Self {
        Self {
            openness: Openness::Exhaustive,
            gating: Gating::Always,
        }
    }
}

/// Read every item of one block, stopping after the closing brace or at the last token.
fn parse_block(cursor: &mut Cursor<'_>, scope: &Scope, found: &mut Found) {
    let mut attributes = Attributes::none();
    while let Some(token) = cursor.peek() {
        match token.text.as_str() {
            "}" => {
                cursor.take();
                return;
            },
            "#" => {
                read_attribute(cursor, &mut attributes);
                continue;
            },
            ";" => {
                cursor.take();
                attributes = Attributes::none();
                continue;
            },
            _ => {},
        }
        let visibility = read_visibility(cursor, scope.default_visibility);
        parse_item(cursor, &attributes, (visibility, scope), found);
        attributes = Attributes::none();
    }
}

/// Read one `#[..]` attribute and record the two that matter.
fn read_attribute(cursor: &mut Cursor<'_>, attributes: &mut Attributes) {
    cursor.eat("#");
    cursor.eat("!");
    let inside = cursor.take_group("[", "]");
    let texts: Vec<&str> = inside.iter().map(|token| token.text.as_str()).collect();
    if texts.first() == Some(&"non_exhaustive") {
        attributes.openness = Openness::Open;
    }
    if texts.first() == Some(&"cfg") && texts.contains(&"test") {
        attributes.gating = Gating::TestOnly;
    }
}

/// Read the visibility an item states, falling back to its block's.
fn read_visibility(cursor: &mut Cursor<'_>, default: Visibility) -> Visibility {
    if !cursor.eat("pub") {
        return default;
    }
    if cursor.at("(") {
        cursor.take_group("(", ")");
        return Visibility::Restricted;
    }
    Visibility::Public
}

/// Read one item, whatever kind it is.
/// Always consumes at least one token.
fn parse_item(
    cursor: &mut Cursor<'_>,
    attributes: &Attributes,
    context: (Visibility, &Scope),
    found: &mut Found,
) {
    let (visibility, scope) = context;
    let Some(token) = cursor.peek() else {
        return;
    };
    let line = token.line;
    match token.text.as_str() {
        "const" if cursor.peek_second().is_some_and(|next| next.text == "fn") => {
            cursor.take();
            parse_item(cursor, attributes, context, found);
        },
        "unsafe" | "async" | "extern" | "default" => {
            cursor.take();
            parse_item(cursor, attributes, context, found);
        },
        "use" => parse_use(cursor, ItemSite::new(visibility, scope, line), found),
        "mod" => parse_module(
            cursor,
            attributes,
            ItemSite::new(visibility, scope, line),
            found,
        ),
        "struct" | "union" => parse_struct(
            cursor,
            attributes,
            ItemSite::new(visibility, scope, line),
            found,
        ),
        "enum" => parse_enum(
            cursor,
            attributes,
            ItemSite::new(visibility, scope, line),
            found,
        ),
        "trait" => parse_trait(cursor, ItemSite::new(visibility, scope, line), found),
        "impl" => parse_impl(cursor, scope, found),
        "fn" => parse_function(cursor, ItemSite::new(visibility, scope, line), found),
        "const" | "static" => parse_constant(cursor, ItemSite::new(visibility, scope, line), found),
        "type" => parse_alias(cursor, ItemSite::new(visibility, scope, line), found),
        "macro_rules" => parse_macro_rules(cursor, scope, found),
        _ if cursor.peek_second().is_some_and(|next| next.text == "!") => {
            parse_invocation(cursor, scope, line, found);
        },
        _ => {
            cursor.take();
        },
    }
}

#[derive(Clone, Copy)]
struct ItemSite<'a> {
    visibility: Visibility,
    scope: &'a Scope,
    line: usize,
}

impl<'a> ItemSite<'a> {
    const fn new(visibility: Visibility, scope: &'a Scope, line: usize) -> Self {
        Self {
            visibility,
            scope,
            line,
        }
    }
}

/// Build one declaration in the current scope.
fn declare(kind: Kind, name: String, site: ItemSite<'_>) -> Declaration {
    let ItemSite {
        visibility,
        scope,
        line,
    } = site;
    Declaration {
        kind,
        name,
        visibility,
        openness: Openness::Exhaustive,
        construction: Construction::Nameable,
        owner: scope.owner.clone(),
        signature: Signature::empty(),
        origin: Origin {
            file: scope.file.clone(),
            line,
        },
    }
}

/// Read a `use` item, recording what a `pub use` publishes.
fn parse_use(cursor: &mut Cursor<'_>, site: ItemSite<'_>, found: &mut Found) {
    cursor.take();
    let path = cursor.take_until(&[";"]);
    cursor.eat(";");
    if site.visibility != Visibility::Public {
        return;
    }
    for name in reexported_names(&path) {
        found.declarations.push(declare(Kind::Reexport, name, site));
    }
}

/// The names a `use` path publishes: each leaf, and each `as` alias.
fn reexported_names(path: &[Token]) -> Vec<String> {
    let texts: Vec<&str> = path.iter().map(|token| token.text.as_str()).collect();
    let mut names = Vec::new();
    let mut renaming = false;
    let mut remaining = texts.iter().copied().peekable();
    while let Some(text) = remaining.next() {
        if text == "as" {
            names.pop();
            renaming = true;
            continue;
        }
        if !is_name(text) {
            continue;
        }
        if renaming {
            names.push(text.to_owned());
            renaming = false;
            continue;
        }
        let followed_by_path = remaining.peek() == Some(&"::");
        let structural = matches!(text, "crate" | "self" | "super");
        if !followed_by_path && !structural {
            names.push(text.to_owned());
        }
    }
    names
}

/// Read a `mod` item, and its body when it has one that is not test-only.
fn parse_module(
    cursor: &mut Cursor<'_>,
    attributes: &Attributes,
    site: ItemSite<'_>,
    found: &mut Found,
) {
    cursor.take();
    let Some(name) = cursor.take_name() else {
        return;
    };
    found.declarations.push(declare(Kind::Module, name, site));
    if cursor.eat(";") {
        return;
    }
    if attributes.gating == Gating::TestOnly {
        cursor.skip_body();
        return;
    }
    if cursor.eat("{") {
        let inner = Scope {
            owner: None,
            default_visibility: Visibility::Restricted,
            file: site.scope.file.clone(),
        };
        parse_block(cursor, &inner, found);
    }
}

/// Read a `struct` or `union` item.
fn parse_struct(
    cursor: &mut Cursor<'_>,
    attributes: &Attributes,
    site: ItemSite<'_>,
    found: &mut Found,
) {
    let kind = if cursor.at("union") {
        Kind::Union
    } else {
        Kind::Struct
    };
    cursor.take();
    let Some(name) = cursor.take_name() else {
        return;
    };
    let mut declaration = declare(kind, name, site);
    declaration.openness = attributes.openness;
    declaration.construction = match attributes.openness {
        Openness::Open => Construction::Sealed,
        Openness::Exhaustive => Construction::Nameable,
    };
    found.declarations.push(declaration);
    skip_type_header(cursor);
    if cursor.at("(") {
        cursor.take_group("(", ")");
    }
    if cursor.at("{") {
        cursor.take_group("{", "}");
    }
    cursor.eat(";");
}

/// Read an `enum` item, including whether its variants are themselves sealed.
fn parse_enum(
    cursor: &mut Cursor<'_>,
    attributes: &Attributes,
    site: ItemSite<'_>,
    found: &mut Found,
) {
    cursor.take();
    let Some(name) = cursor.take_name() else {
        return;
    };
    let mut declaration = declare(Kind::Enum, name, site);
    declaration.openness = attributes.openness;
    skip_type_header(cursor);
    let body = cursor.take_group("{", "}");
    declaration.construction = match (attributes.openness, variants_are_sealed(&body)) {
        (Openness::Open, true) => Construction::Sealed,
        _ => Construction::Nameable,
    };
    found.declarations.push(declaration);
}

/// Whether an enum body has variants and every one carries `#[non_exhaustive]`.
///
/// That is the only shape in which `#[non_exhaustive]` leaves a caller no way to name a value of an enum; on any other, naming a variant still works and the constructor requirement would be a demand the language does not make.
fn variants_are_sealed(body: &[Token]) -> bool {
    let mut cursor = Cursor::new(body);
    let mut has_variants = false;
    let mut attributes = Attributes::none();
    while let Some(token) = cursor.peek() {
        if token.text == "#" {
            read_attribute(&mut cursor, &mut attributes);
            continue;
        }
        if is_name(&token.text) {
            if attributes.openness != Openness::Open {
                return false;
            }
            has_variants = true;
            attributes = Attributes::none();
            cursor.take();
            skip_variant_body(&mut cursor);
            continue;
        }
        cursor.take();
    }
    has_variants
}

/// Skip one variant's fields, discriminant and separator.
fn skip_variant_body(cursor: &mut Cursor<'_>) {
    if cursor.at("(") {
        cursor.take_group("(", ")");
    } else if cursor.at("{") {
        cursor.take_group("{", "}");
    }
    if cursor.at("=") {
        cursor.take_until(&[","]);
    }
    cursor.eat(",");
}

/// Skip a type's generic parameters and where clause, up to its body.
fn skip_type_header(cursor: &mut Cursor<'_>) {
    if cursor.at("<") {
        cursor.take_group("<", ">");
    }
    if cursor.at("where") {
        cursor.take_until(&["{", ";", "("]);
    }
}

/// Read a `trait` item; its members are as public as the trait itself.
fn parse_trait(cursor: &mut Cursor<'_>, site: ItemSite<'_>, found: &mut Found) {
    cursor.take();
    let Some(name) = cursor.take_name() else {
        return;
    };
    found.declarations.push(declare(Kind::Trait, name, site));
    cursor.take_until(&["{", ";"]);
    if cursor.eat("{") {
        let inner = Scope {
            owner: None,
            default_visibility: site.visibility,
            file: site.scope.file.clone(),
        };
        parse_block(cursor, &inner, found);
    } else {
        cursor.eat(";");
    }
}

/// Read an `impl` block and everything associated with it.
fn parse_impl(cursor: &mut Cursor<'_>, scope: &Scope, found: &mut Found) {
    cursor.take();
    if cursor.at("<") {
        cursor.take_group("<", ">");
    }
    let head = cursor.take_until(&["{", "where"]);
    if cursor.at("where") {
        cursor.take_until(&["{"]);
    }
    let owner = impl_owner(&head);
    if !cursor.eat("{") {
        return;
    }
    let inner = Scope {
        owner,
        default_visibility: Visibility::Restricted,
        file: scope.file.clone(),
    };
    parse_block(cursor, &inner, found);
}

/// The type an `impl` head names, and whether the block is inherent.
fn impl_owner(head: &[Token]) -> Option<Owner> {
    let texts: Vec<&str> = head.iter().map(|token| token.text.as_str()).collect();
    let (association, target) = match texts.iter().position(|text| *text == "for") {
        Some(position) => (Association::Trait, texts.get(position.checked_add(1)?..)?),
        None => (Association::Inherent, texts.as_slice()),
    };
    let before_generics = match target.iter().position(|text| *text == "<") {
        Some(position) => target.get(..position).unwrap_or_default(),
        None => target,
    };
    before_generics
        .iter()
        .rev()
        .find(|text| is_item_name(text))
        .map(|name| Owner {
            type_name: (*name).to_owned(),
            association,
        })
}

/// Read a `fn` item, keeping its parameter and result types.
fn parse_function(cursor: &mut Cursor<'_>, site: ItemSite<'_>, found: &mut Found) {
    cursor.take();
    let Some(name) = cursor.take_name() else {
        return;
    };
    if cursor.at("<") {
        cursor.take_group("<", ">");
    }
    let parameters = cursor.take_group("(", ")");
    let result = if cursor.eat("->") {
        cursor.take_until(&["{", ";", "where"])
    } else {
        Vec::new()
    };
    if cursor.at("where") {
        cursor.take_until(&["{", ";"]);
    }
    if cursor.at("{") {
        cursor.take_group("{", "}");
    } else {
        cursor.eat(";");
    }
    let mut declaration = declare(Kind::Function, name, site);
    declaration.signature = signature_of(&parameters, &result, site.scope.owner.as_ref());
    found.declarations.push(declaration);
}

/// Read a `const` or `static` item, keeping its declared type.
fn parse_constant(cursor: &mut Cursor<'_>, site: ItemSite<'_>, found: &mut Found) {
    let kind = if cursor.at("static") {
        Kind::Static
    } else {
        Kind::Constant
    };
    cursor.take();
    cursor.eat("mut");
    let Some(name) = cursor.take_name() else {
        return;
    };
    let declared = if cursor.eat(":") {
        cursor.take_until(&["=", ";"])
    } else {
        Vec::new()
    };
    cursor.skip_statement();
    let mut declaration = declare(kind, name, site);
    declaration.signature.result = resolve(&declared, site.scope.owner.as_ref());
    found.declarations.push(declaration);
}

/// Read a `type` alias.
fn parse_alias(cursor: &mut Cursor<'_>, site: ItemSite<'_>, found: &mut Found) {
    cursor.take();
    let Some(name) = cursor.take_name() else {
        return;
    };
    cursor.skip_statement();
    found.declarations.push(declare(Kind::Alias, name, site));
}

/// Split a parameter list and a result into a signature, resolving `Self`.
fn signature_of(parameters: &[Token], result: &[Token], owner: Option<&Owner>) -> Signature {
    let mut signature = Signature::empty();
    signature.result = resolve(result, owner);
    for parameter in split_top_level(parameters, ",") {
        match parameter_type(&parameter) {
            Some(declared) => signature.parameters.push(resolve(&declared, owner)),
            None => signature.receiver = Receiver::Present,
        }
    }
    signature
}

/// One parameter's declared type, or nothing when it is the receiver.
fn parameter_type(parameter: &[Token]) -> Option<Vec<Token>> {
    let position = split_top_level(parameter, ":").first()?.len();
    let (pattern, rest) = parameter.split_at(position);
    if pattern.iter().any(|token| token.text == "self") {
        return None;
    }
    let declared: Vec<Token> = rest.iter().skip(1).cloned().collect();
    (!declared.is_empty()).then_some(declared)
}

/// Replace `Self` with the type the item is written in.
fn resolve(tokens: &[Token], owner: Option<&Owner>) -> Vec<String> {
    tokens
        .iter()
        .map(|token| match owner {
            Some(owner) if token.text == "Self" => owner.type_name.clone(),
            _ => token.text.clone(),
        })
        .collect()
}

/// Split tokens on a separator that is not nested inside a delimiter.
fn split_top_level(tokens: &[Token], separator: &str) -> Vec<Vec<Token>> {
    let mut parts = vec![Vec::new()];
    let mut nested = Vec::new();
    for token in tokens {
        match token.text.as_str() {
            "(" | "[" | "{" | "<" => nested.push(token),
            ")" | "]" | "}" | ">" => {
                nested.pop();
            },
            text if text == separator && nested.is_empty() => {
                parts.push(Vec::new());
                continue;
            },
            _ => {},
        }
        if let Some(last) = parts.last_mut() {
            last.push(token.clone());
        }
    }
    parts.retain(|part| !part.is_empty());
    parts
}

/// Read a `macro_rules!` definition, keeping the items its expansion declares.
///
/// `jlreq-unit` generates the axis channel and the closed arithmetic this way rather than writing six copies, so a gate that could not see through the expansion would report `InlineExtent::new` missing while it is right there.
/// Each rule's pattern gives the metavariables in order; each invocation binds them positionally.
fn parse_macro_rules(cursor: &mut Cursor<'_>, scope: &Scope, found: &mut Found) {
    cursor.take();
    cursor.eat("!");
    let Some(name) = cursor.take_name() else {
        return;
    };
    let body = cursor.take_group("{", "}");
    let mut rules = Cursor::new(&body);
    let mut parameters = Vec::new();
    let mut declarations = Vec::new();
    while !rules.rest.is_empty() {
        let pattern = rules.take_group("(", ")");
        parameters = metavariables(&pattern);
        if !rules.eat("=>") {
            rules.take();
            continue;
        }
        let expansion = rules.take_group("{", "}");
        let mut inner = Cursor::new(&expansion);
        let mut expanded = Found::default();
        parse_block(&mut inner, scope, &mut expanded);
        declarations = expanded.declarations;
        rules.eat(";");
    }
    found.macros.push(MacroRules {
        name,
        parameters,
        declarations,
    });
}

/// The metavariables a rule's pattern binds, in order and without repetition.
fn metavariables(pattern: &[Token]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for token in pattern {
        if token.text.starts_with('$') && !names.contains(&token.text) {
            names.push(token.text.clone());
        }
    }
    names
}

/// Read a macro invocation at item position, instantiating what the macro declares.
fn parse_invocation(cursor: &mut Cursor<'_>, scope: &Scope, line: usize, found: &mut Found) {
    let Some(name) = cursor.take_name() else {
        return;
    };
    cursor.eat("!");
    let arguments = if cursor.at("[") {
        cursor.take_group("[", "]")
    } else if cursor.at("{") {
        cursor.take_group("{", "}")
    } else {
        cursor.take_group("(", ")")
    };
    cursor.eat(";");

    let Some(definition) = found.macros.iter().find(|each| each.name == name) else {
        return;
    };
    let bindings = bind(&definition.parameters, &arguments);
    let instantiated: Vec<Declaration> = definition
        .declarations
        .iter()
        .map(|declaration| instantiate(declaration, &bindings, scope, line))
        .collect();
    found.declarations.extend(instantiated);
}

/// Bind a macro's metavariables to the first token of each positional argument.
fn bind(parameters: &[String], arguments: &[Token]) -> BTreeMap<String, String> {
    let mut bindings = BTreeMap::new();
    for (parameter, argument) in parameters.iter().zip(split_top_level(arguments, ",")) {
        if let Some(first) = argument.first() {
            bindings.insert(parameter.clone(), first.text.clone());
        }
    }
    bindings
}

/// Rewrite one expanded declaration with the invocation's bindings.
fn instantiate(
    declaration: &Declaration,
    bindings: &BTreeMap<String, String>,
    scope: &Scope,
    line: usize,
) -> Declaration {
    let substitute = |text: &String| bindings.get(text).cloned().unwrap_or_else(|| text.clone());
    Declaration {
        kind: declaration.kind,
        name: substitute(&declaration.name),
        visibility: declaration.visibility,
        openness: declaration.openness,
        construction: declaration.construction,
        owner: declaration.owner.as_ref().map(|owner| Owner {
            type_name: substitute(&owner.type_name),
            association: owner.association,
        }),
        signature: Signature {
            receiver: declaration.signature.receiver,
            parameters: declaration
                .signature
                .parameters
                .iter()
                .map(|parameter| parameter.iter().map(substitute).collect())
                .collect(),
            result: declaration
                .signature
                .result
                .iter()
                .map(substitute)
                .collect(),
        },
        origin: Origin {
            file: scope.file.clone(),
            line,
        },
    }
}

/// Nothing in the published surface is a name this gate failed to read.
///
/// A declaration whose name is still a `macro_rules!` metavariable is an expansion no invocation bound, which means the gate is blind to whatever that macro declares.
/// Blind and passing is the one outcome a control may not have, so it is reported here rather than skipped.
fn check_readability(surface: &Surface, violations: &mut Vec<String>) {
    for member in surface.published() {
        for declaration in &member.declarations {
            if !declaration.name.starts_with('$') {
                continue;
            }
            let at = declaration.at(member);
            let name = &declaration.name;
            violations.push(format!(
                "{at}: an expansion declares `{name}`, which no invocation bound; this gate \
                 cannot read what that macro publishes and will not report success over it"
            ));
        }
    }
}

/// Every public type is open unless the frozen file records what closes it.
fn check_exhaustiveness(control: &Control, surface: &Surface, violations: &mut Vec<String>) {
    for member in surface.published() {
        for declaration in member.public_types() {
            let path = TypePath {
                crate_path: member.path.clone(),
                name: declaration.name.clone(),
            };
            let at = declaration.at(member);
            match (declaration.openness, control.exemption(&path)) {
                (Openness::Exhaustive, None) => violations.push(format!(
                    "{at}: `{path}` is public and exhaustive; add `#[non_exhaustive]`, or an \
                     `[[exempt]]` entry naming the sentence that closes it (ADR 0012)"
                )),
                (Openness::Open, Some(_)) => violations.push(format!(
                    "{at}: `{path}` is `#[non_exhaustive]`, so its `[[exempt]]` entry in \
                     docs/api-frozen.toml permits a decision the code has reversed; remove the \
                     entry or the attribute"
                )),
                _ => {},
            }
        }
    }
}

/// Every frozen projection still exists and still answers with a set that cannot grow.
fn check_projections(control: &Control, surface: &Surface, violations: &mut Vec<String>) {
    let closed = control.closed_type_names();
    for (path, projections) in &control.frozen {
        let Some(member) = surface.by_path(&path.crate_path) else {
            continue;
        };
        let Some(declaration) = member.declared_type(&path.name) else {
            continue;
        };
        let at = declaration.at(member);
        for projection in projections {
            let found = member
                .associated(&path.name)
                .find(|each| each.kind == Kind::Function && &each.name == projection);
            let Some(function) = found else {
                violations.push(format!(
                    "{at}: `{path}` has no public inherent `{projection}`; the frozen \
                     projection is what keeps a new variant detail rather than an outcome \
                     (ADR 0012)"
                ));
                continue;
            };
            if function.signature.receiver == Receiver::Absent {
                violations.push(format!(
                    "{at}: `{path}::{projection}` takes no receiver, so it projects nothing"
                ));
            }
            if !answers_a_closed_set(&function.signature.result, &closed) {
                let result = function.signature.result.concat();
                violations.push(format!(
                    "{at}: `{path}::{projection}` answers with `{result}`, whose set is not \
                     frozen; a projection answers `bool` or a type `[[exempt]]` closes"
                ));
            }
        }
    }
}

/// Whether a result's answer set is closed forever.
fn answers_a_closed_set(result: &[String], closed: &BTreeSet<&str>) -> bool {
    match result {
        [single] => single == "bool" || closed.contains(single.as_str()),
        _ => false,
    }
}

/// Every sealed type an adopter must pass in can still be obtained.
fn check_construction(surface: &Surface, violations: &mut Vec<String>) {
    let inputs = surface.input_positions();
    for member in surface.published() {
        let obtainable = obtainable_types(member);
        for declaration in member.public_types() {
            if declaration.construction != Construction::Sealed
                || !inputs.contains(declaration.name.as_str())
                || obtainable.contains(declaration.name.as_str())
            {
                continue;
            }
            let at = declaration.at(member);
            let path = &member.path;
            let name = &declaration.name;
            violations.push(format!(
                "{at}: `{path}::{name}` is sealed by `#[non_exhaustive]` and appears in an \
                 input position, but nothing a caller can reach hands one over; give it a named \
                 constructor (ADR 0012)"
            ));
        }
    }
}

/// The crate's own types a caller outside it can get hold of, starting from nothing.
///
/// A public item hands a type over when its result names it.
/// The caller can reach that item when it needs no receiver, or when the receiver's type is itself obtainable — so the set is the fixed point of that step, which terminates because it only grows and the crate declares finitely many types.
/// Every named constructor is in it by construction; a consuming builder alone is not, because reaching it already requires the value.
fn obtainable_types(member: &Member) -> BTreeSet<&str> {
    let declared: BTreeSet<&str> = member
        .declarations
        .iter()
        .filter(|each| each.kind.is_type())
        .map(|each| each.name.as_str())
        .collect();
    let producers: Vec<(Option<&str>, Vec<&str>)> = member
        .declarations
        .iter()
        .filter(|each| each.visibility == Visibility::Public)
        .filter(|each| matches!(each.kind, Kind::Function | Kind::Constant | Kind::Static))
        .map(|each| (already_held(each), handed_over(each, &declared)))
        .filter(|(_, produced)| !produced.is_empty())
        .collect();

    let mut obtained: BTreeSet<&str> = BTreeSet::new();
    loop {
        let mut grew = false;
        for (required, produced) in &producers {
            if required.is_some_and(|type_name| !obtained.contains(type_name)) {
                continue;
            }
            for name in produced {
                grew |= obtained.insert(name);
            }
        }
        if !grew {
            break;
        }
    }
    obtained
}

/// The type a caller must already hold to reach an item: its receiver's.
fn already_held(declaration: &Declaration) -> Option<&str> {
    if declaration.signature.receiver == Receiver::Absent {
        return None;
    }
    declaration
        .owner
        .as_ref()
        .map(|owner| owner.type_name.as_str())
}

/// The crate's own types an item's result hands the caller.
fn handed_over<'m>(declaration: &'m Declaration, declared: &BTreeSet<&'m str>) -> Vec<&'m str> {
    declaration
        .signature
        .result
        .iter()
        .map(String::as_str)
        .filter(|name| declared.contains(name))
        .collect()
}

/// Whether a result is `target`, `Option<target>`, or `Result<target, _>`.
///
/// The target is compared after `Self` has been resolved, so `-> Self` and `-> InlineExtent` are the same answer written two ways.
fn results_in(result: &[String], target: &str) -> bool {
    let inner = match result {
        [single] => return single == target,
        [wrapper, open, rest @ ..] if open == "<" && wrapper == "Option" => {
            match rest.split_last() {
                Some((last, body)) if last == ">" => body.to_vec(),
                _ => return false,
            }
        },
        [wrapper, open, rest @ ..] if open == "<" && wrapper == "Result" => {
            split_first_argument(rest)
        },
        _ => return false,
    };
    matches!(inner.as_slice(), [single] if single == target)
}

/// The first type argument of a generic list, up to the first top-level comma.
fn split_first_argument(tokens: &[String]) -> Vec<String> {
    let mut argument = Vec::new();
    let mut nested = Vec::new();
    for token in tokens {
        match token.as_str() {
            "<" | "(" | "[" => nested.push(token),
            ">" | ")" | "]" if !nested.is_empty() => {
                nested.pop();
            },
            ">" | ")" | "]" | "," if nested.is_empty() => break,
            _ => {},
        }
        argument.push(token.clone());
    }
    argument
}

/// No forbidden identifier is declared publicly in the crates the guard covers.
fn check_forbidden_names(control: &Control, surface: &Surface, violations: &mut Vec<String>) {
    for entry in &control.forbidden {
        if entry.item_names.is_empty() {
            continue;
        }
        for member in entry.crates.iter().filter_map(|name| surface.by_name(name)) {
            for declaration in &member.declarations {
                if declaration.visibility != Visibility::Public
                    || !entry.item_names.contains(&declaration.name)
                {
                    continue;
                }
                let at = declaration.at(member);
                let name = &declaration.name;
                violations.push(format!(
                    "{at}: `{name}` is a declared public item name the frozen file forbids in \
                     this crate; the library never asks how wide a character is (ADR 0002)"
                ));
            }
        }
    }
}

/// No forbidden signature is declared publicly in the crates the guard covers.
fn check_forbidden_signatures(control: &Control, surface: &Surface, violations: &mut Vec<String>) {
    for entry in &control.forbidden {
        let Some(text) = entry.signature.as_deref() else {
            continue;
        };
        let Some((parameters, result)) = parse_signature_spec(text) else {
            continue;
        };
        for member in entry.crates.iter().filter_map(|name| surface.by_name(name)) {
            for declaration in &member.declarations {
                if declaration.kind != Kind::Function
                    || declaration.visibility != Visibility::Public
                    || !matches_spec(&declaration.signature, &parameters, &result)
                {
                    continue;
                }
                let at = declaration.at(member);
                let name = &declaration.name;
                violations.push(format!(
                    "{at}: `{name}` has the shape `{text}`, which the frozen file forbids; a \
                     class is a function of an occurrence and not of a code point (ADR 0008)"
                ));
            }
        }
    }
}

/// Read a `(type, type) -> type` shape out of the control file.
fn parse_signature_spec(text: &str) -> Option<(Vec<String>, String)> {
    let (parameters, result) = text.split_once("->")?;
    let inside = parameters.trim().strip_prefix('(')?.strip_suffix(')')?;
    let parameter_types = inside
        .split(',')
        .map(|each| {
            tokenize(each)
                .iter()
                .map(|token| token.text.clone())
                .collect()
        })
        .filter(|each: &String| !each.is_empty())
        .collect();
    Some((parameter_types, result.split_whitespace().collect()))
}

/// Whether a signature is the forbidden shape.
///
/// The parameter list must match exactly, so a function taking more than the code point is not caught — it is asking a different question.
/// The result matches `Class` and the two wrappers around one class, because an adopter reaching for the function ADR 0008 forbids reaches for all three; a function answering with a *set* of classes is the honest shape and is deliberately not matched.
fn matches_spec(signature: &Signature, parameters: &[String], result: &str) -> bool {
    let declared: Vec<String> = signature
        .parameters
        .iter()
        .map(|parameter| parameter.concat())
        .collect();
    declared == parameters && results_in(&signature.result, result)
}

/// Print what was examined, and what the frozen file lists that does not exist yet.
///
/// The absent half is the point: it makes this gate a milestone view of the frozen API while the milestones are still arriving, and it is stated as reporting rather than as passing, because a listed type nobody has written is not a type that conforms.
fn report(control: &Control, surface: &Surface) -> io::Result<()> {
    let published: Vec<&Member> = surface.published().collect();
    let files: usize = published.iter().map(|member| member.files).sum();
    let types: usize = published
        .iter()
        .map(|member| member.public_types().count())
        .sum();
    let functions: usize = published
        .iter()
        .map(|member| member.public_functions().count())
        .sum();
    let crates = published.len();
    let listed = control
        .frozen
        .len()
        .checked_add(control.exempt.len())
        .ok_or_else(|| io::Error::other("public type count overflow"))?;
    println!(
        "api: read docs/api-frozen.toml: {frozen} frozen projections, {exempt} exempt types, \
         {forbidden} forbidden shapes.",
        frozen = control.frozen.len(),
        exempt = control.exempt.len(),
        forbidden = control.forbidden.len()
    );
    println!(
        "api: examined {crates} published crates, {files} source files, {types} public types, \
         {functions} public functions."
    );

    let absent = absent_types(control, surface);
    let present = listed
        .checked_sub(absent.len())
        .ok_or_else(|| io::Error::other("more absent types than listed types"))?;
    println!(
        "api: {present} of {listed} listed types exist and were checked; {count} arrive with a \
         later milestone and are reported, not failed on:",
        count = absent.len()
    );
    for line in &absent {
        println!("api:   {line}");
    }
    println!(
        "api: every sealed public input remains obtainable from an entry point a caller can reach."
    );
    Ok(())
}

/// The derived policy space those constants are generated from.
const POLICY_SPACE: &str = "spec/derived/questions.tsv";

/// Hold the derived policy space equal to the dedicated typed enums 0.1.0 publishes.
///
/// `docs/public-api.toml` maps every derived question path to one public enum and its closed choice count.
/// The subtraction runs in both directions, so an unmapped specification row,
/// an invented public setting, or a changed answer count is a failure.
///
/// The `[[closed_choices]]` table is checked here too, because it is a claim about the same data: a question whose answer set the specification closes may not be derived with more answers than the specification closes it at.
/// `docs/api-frozen.toml` says a count that may never grow is only a control if it is written down before the data that could grow it,
/// which is what makes reading it now — rather than when the emitter lands — the point.
///
/// Neither file being absent is treated as a pass: the census says which side was missing and what could therefore not be subtracted.
fn check_policy_space(
    root: &Path,
    sources: &mut source::Sources,
    violations: &mut Vec<String>,
) -> io::Result<()> {
    let mappings = style_choice_mappings(root)?;
    let modules = allowed_modules(root)?;
    let style_items = modules
        .iter()
        .find(|module| module.path == "jlreq_core::style")
        .map(|module| &module.items)
        .ok_or_else(|| {
            malformed("docs/public-api.toml has no `jlreq_core::style` module".to_owned())
        })?;
    let derived = derived_questions(root)?.ok_or_else(|| {
        malformed(format!(
            "{POLICY_SPACE} does not exist, so the typed Style mapping cannot be checked"
        ))
    })?;
    violations.extend(check_style_choice_mappings(
        &mappings,
        &derived,
        style_items,
    ));
    violations.extend(check_published_answer_names(
        sources.module(STYLE_MODULE)?,
        &derived,
    ));
    println!(
        "api: docs/public-api.toml maps {mappings} typed Style choice(s) onto {rows} generated JLReq question(s), and `Style::answers` and `StyleBuilder::answer` publish every answer's own name.",
        mappings = mappings.len(),
        rows = derived.len()
    );
    Ok(())
}

/// One row of the derived policy space, in the two columns this gate reads.
#[derive(Debug)]
struct DerivedQuestion {
    /// The stable dotted path a conformance case file names it by.
    path: String,
    /// The `Question` constant the spine publishes for it.
    constant: String,
    /// How many answers it permits.
    answers: usize,
    /// Every answer's published name, in the order the inventory records them.
    permits: Vec<String>,
}

/// Where the published names of every policy answer are written in Rust.
const STYLE_MODULE: &str = "jlreq_core::style";

/// Hold `Style::answers` and `StyleBuilder::answer` to the generated inventory.
///
/// The two are a published round trip — a style written down in the specification's own vocabulary and read back — and a round trip is only as good as the names on both ends.
/// A third copy of those names already exists in `jlreq-conformance`'s protocol reader, and this repository has been bitten once by a reading that lived in one implementation and nowhere else, so the names are held to `spec/derived/questions.tsv` rather than to each other.
fn check_published_answer_names(source: &str, derived: &[DerivedQuestion]) -> Vec<String> {
    let mut violations = Vec::new();
    let writer = published_answers(source, "pub const fn answers(&self)", Direction::Writes);
    let reader = published_answers(source, "pub fn answer(mut self,", Direction::Reads);
    for (label, table) in [
        ("Style::answers", &writer),
        ("StyleBuilder::answer", &reader),
    ] {
        if table.is_empty() {
            violations.push(format!(
                "{STYLE_MODULE}: `{label}` publishes no question names; this check cannot \
                 state that they agree with {POLICY_SPACE}"
            ));
            continue;
        }
        for question in derived {
            let Some(answers) = table.get(&question.path) else {
                violations.push(format!(
                    "{STYLE_MODULE}: `{label}` names no answer for `{path}`, which \
                     {POLICY_SPACE} records",
                    path = question.path
                ));
                continue;
            };
            if answers != &question.permits {
                violations.push(format!(
                    "{STYLE_MODULE}: `{label}` answers `{path}` with {answers:?}; \
                     {POLICY_SPACE} records {permits:?}",
                    path = question.path,
                    permits = question.permits
                ));
            }
        }
        for path in table.keys() {
            if !derived.iter().any(|question| &question.path == path) {
                violations.push(format!(
                    "{STYLE_MODULE}: `{label}` names `{path}`, which {POLICY_SPACE} does not \
                     record"
                ));
            }
        }
    }
    if !writer.is_empty() && !reader.is_empty() && writer != reader {
        violations.push(format!(
            "{STYLE_MODULE}: `Style::answers` and `StyleBuilder::answer` are not inverses \
             over the same names"
        ));
    }
    violations
}

/// Which of the two directions a published answer table is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    /// `Style::answers`: the answer is the value of a match arm, `Variant => "name"`.
    Writes,
    /// `StyleBuilder::answer`: the answer is the pattern of one, `"name" => Variant`.
    Reads,
}

/// Expand source-bound Style answer helpers for the writer and reader gate projections.
#[must_use]
pub fn expand_style_answer_helpers(source: &str) -> [String; 2] {
    [
        answers::expand(source, Direction::Writes),
        answers::expand(source, Direction::Reads),
    ]
}

/// Read one of the two published answer tables out of the module that writes it.
///
/// Textual on purpose: `xtask` depends on none of the crates it checks and so cannot link the one that writes this table, so the table is read the way every other check in this file reads a declaration — and deliberately without assuming where `rustfmt` puts a line break, because a check a reformatting can switch off is not a check.
///
/// A question is a quoted name holding a `.`, which no answer name does.
/// An answer is the quoted half of a match arm, on whichever side of `=>` this direction puts it.
fn published_answers(
    original: &str,
    signature: &str,
    direction: Direction,
) -> BTreeMap<String, Vec<String>> {
    let expanded = answers::expand(original, direction);
    let source = expanded.as_str();
    let mut table = BTreeMap::new();
    let Some(at) = source.find(signature) else {
        return table;
    };
    let body = source.get(at..).unwrap_or_default();
    let end = body.find("\n    }").unwrap_or(body.len());
    let body = body.get(..end).unwrap_or_default();
    let mut current: Option<String> = None;
    for line in body.lines() {
        let trimmed = line.trim();
        let arrow = trimmed.find("=>");
        if let Some(name) = first_quoted(trimmed)
            && name.contains('.')
            && (arrow.is_none() || direction == Direction::Reads)
        {
            current = Some(name.clone());
            table.entry(name).or_default();
            continue;
        }
        let Some(arrow) = arrow else {
            continue;
        };
        let half = match direction {
            Direction::Writes => trimmed.get(arrow..),
            Direction::Reads => trimmed.get(..arrow),
        };
        let Some(name) = half.and_then(first_quoted) else {
            continue;
        };
        if let Some(question) = current.as_ref()
            && let Some(found) = table.get_mut(question)
        {
            found.push(name);
        }
    }
    table
}

/// The first double-quoted string on a line, if it has one.
fn first_quoted(line: &str) -> Option<String> {
    let mut pieces = line.split('"');
    pieces.next()?;
    pieces.next().map(str::to_owned)
}

/// Every `[[closed_choices]]` claim, held against the answer set that was derived.
fn check_closed_choices(control: &Control, derived: &[DerivedQuestion]) -> Vec<String> {
    let mut found = Vec::new();
    for closed in &control.closed_choices {
        let Some(question) = derived
            .iter()
            .find(|question| question.path == closed.question)
        else {
            found.push(format!(
                "docs/api-frozen.toml closes the answer set of `{question}`, which \
                 {POLICY_SPACE} does not record; a control over a question that does not \
                 exist guards nothing",
                question = closed.question
            ));
            continue;
        };
        if question.answers != closed.count {
            found.push(format!(
                "docs/api-frozen.toml closes `{path}` at {count} answer(s) and {POLICY_SPACE} \
                 permits {answers}; the count was written down before the data so that this \
                 could not happen quietly",
                path = closed.question,
                count = closed.count,
                answers = question.answers
            ));
        }
    }
    found
}

/// The policy space `xtask derive` wrote, in the three columns this gate reads.
///
/// Read as a table rather than through `jlreq-spec`, because this program depends on none of the crates it checks; `generate --check` is what holds the file and the emitted Rust in step.
fn derived_questions(root: &Path) -> io::Result<Option<Vec<DerivedQuestion>>> {
    let path = root.join(POLICY_SPACE);
    if !fs::metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
        return Ok(None);
    }
    let text = fs::read_to_string(&path)?;
    let mut rows = text
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'));
    let Some(header) = rows.next() else {
        return Ok(Some(Vec::new()));
    };
    let column = |name: &str| header.split('\t').position(|each| each.trim() == name);
    let (Some(path_at), Some(constant_at), Some(permits_at)) =
        (column("question"), column("constant"), column("permits"))
    else {
        return Err(malformed(format!(
            "{POLICY_SPACE} has no `question`, `constant` or `permits` column; \
             docs/design/generation.md names all three"
        )));
    };
    let mut found = Vec::new();
    for row in rows {
        let fields: Vec<&str> = row.split('\t').collect();
        let (Some(question), Some(constant), Some(permits)) = (
            fields.get(path_at),
            fields.get(constant_at),
            fields.get(permits_at),
        ) else {
            return Err(malformed(format!(
                "{POLICY_SPACE} states a row short of a column"
            )));
        };
        found.push(DerivedQuestion {
            path: (*question).to_owned(),
            constant: (*constant).to_owned(),
            answers: permits.split_whitespace().count(),
            permits: permits.split_whitespace().map(str::to_owned).collect(),
        });
    }
    Ok(Some(found))
}

/// The listed types that do not exist yet, with what waits on each.
fn absent_types(control: &Control, surface: &Surface) -> Vec<String> {
    let mut absent = Vec::new();
    for (path, projections) in &control.frozen {
        if declared(surface, path) {
            continue;
        }
        let wanted = projections.join(", ");
        absent.push(format!("{path} — frozen projections {wanted}"));
    }
    for (path, _) in &control.exempt {
        if declared(surface, path) {
            continue;
        }
        absent.push(format!("{path} — exempt from being open"));
    }
    absent
}

/// Whether a listed type is declared in the crate that is supposed to declare it.
fn declared(surface: &Surface, path: &TypePath) -> bool {
    surface
        .by_path(&path.crate_path)
        .and_then(|member| member.declared_type(&path.name))
        .is_some()
}

#[cfg(test)]
mod tests {
    use super::{
        AllowedModule, ClosedChoices, Construction, Control, DerivedQuestion, Forbidden, Kind,
        Openness, Receiver, StyleChoiceMapping, Surface, TypePath, Visibility,
        answers_a_closed_set, check_allowed_items, check_closed_choices, check_construction,
        check_exhaustiveness, check_forbidden_names, check_forbidden_signatures, check_projections,
        check_published_answer_names, check_readability, check_style_choice_mappings,
        declarations_of, entries_of, obtainable_types, parse_signature_spec, reexported_names,
        results_in, tokenize,
    };
    use crate::syntax::fixture_code as code_only;
    use std::collections::BTreeSet;

    fn redirected_fixture(
        label: &str,
        root_override: bool,
    ) -> std::io::Result<crate::write::Scratch> {
        let manifest = if root_override {
            "[package]\nname='jlreq'\nversion='0.1.0'\nedition='2024'\n[lib]\npath='src/actual.rs'\n"
        } else {
            "[package]\nname='jlreq'\nversion='0.1.0'\nedition='2024'\n"
        };
        let library = if root_override {
            "pub struct Existing;\n"
        } else {
            "#[path=\"actual.rs\"] pub mod trace;\n"
        };
        let catalogue = if root_override {
            "[[module]]\npath = \"jlreq\"\nitems = [\"Existing\"]\n"
        } else {
            "[[module]]\npath = \"jlreq\"\nitems = [\"trace\"]\n[[module]]\npath = \"jlreq::trace\"\nitems = [\"Existing\"]\n"
        };
        crate::write::Scratch::new(
            label,
            &[
                (
                    "Cargo.toml",
                    "[workspace]\nmembers=['crates/jlreq','crates/jlreq-core']\nresolver='3'\n",
                ),
                ("crates/jlreq/Cargo.toml", manifest),
                (
                    "crates/jlreq-core/Cargo.toml",
                    "[package]\nname='jlreq-core'\nversion='0.1.0'\nedition='2024'\n",
                ),
                ("crates/jlreq-core/src/lib.rs", "pub struct Core;\n"),
                ("crates/jlreq/src/lib.rs", library),
                ("crates/jlreq/src/trace.rs", "pub struct Existing;\n"),
                (
                    "crates/jlreq/src/actual.rs",
                    "pub struct Existing;\npub const UNCATALOGED: bool = true;\n",
                ),
                ("docs/public-api.toml", catalogue),
            ],
        )
    }

    fn check_redirected_fixture(label: &str, root_override: bool) -> std::io::Result<()> {
        let fixture = redirected_fixture(label, root_override)?;
        let output = crate::process::cargo(
            fixture.path(),
            &["check", "--workspace", "--offline"].map(std::ffi::OsStr::new),
            &[],
        )?;
        if !output.succeeded() {
            return Err(std::io::Error::other(output.stderr_text()?.to_owned()));
        }
        let mut violations = Vec::new();
        let mut sources = super::source::Sources::read(fixture.path())?;
        super::check_zero_one_zero_allowlist(fixture.path(), &mut sources, &mut violations)?;
        if !violations
            .iter()
            .any(|message| message.contains("UNCATALOGED"))
        {
            return Err(std::io::Error::other(format!(
                "missing actual API refusal: {violations:?}"
            )));
        }
        crate::write::file(
            &fixture.path().join("crates/jlreq/src/actual.rs"),
            b"pub struct Existing;\n",
        )?;
        let (names, item) = if root_override {
            ("jlreq::Existing", "jlreq::Existing")
        } else {
            (
                "jlreq::trace jlreq::trace::Existing",
                "jlreq::trace::Existing",
            )
        };
        crate::write::file(
            &fixture.path().join("docs/design/public-operations.tsv"),
            format!("{names}\t-\tjlreq/contract#marker\n").as_bytes(),
        )?;
        crate::write::file(
            &fixture.path().join("crates/jlreq/tests/contract.rs"),
            format!("#[test] fn marker() {{ assert_eq!(std::mem::size_of::<{item}>(), 0); }}")
                .as_bytes(),
        )?;
        let mut restored_sources = super::source::Sources::read(fixture.path())?;
        let mut restored_violations = Vec::new();
        super::check_zero_one_zero_allowlist(
            fixture.path(),
            &mut restored_sources,
            &mut restored_violations,
        )?;
        if !restored_violations.is_empty() {
            return Err(std::io::Error::other(format!(
                "restored API rejected: {restored_violations:?}"
            )));
        }
        Ok(())
    }

    fn fixture_violations(root: &std::path::Path) -> std::io::Result<Vec<String>> {
        let checked = crate::process::cargo(
            root,
            &["check", "--workspace", "--offline"].map(std::ffi::OsStr::new),
            &[],
        )?;
        if !checked.succeeded() {
            return Err(std::io::Error::other(checked.stderr_text()?.to_owned()));
        }
        let mut sources = super::source::Sources::read(root)?;
        let mut violations = Vec::new();
        super::check_zero_one_zero_allowlist(root, &mut sources, &mut violations)?;
        Ok(violations)
    }

    #[test]
    fn a_frozen_name_cannot_hide_an_untested_operation_or_variant() -> std::io::Result<()> {
        let fixture = redirected_fixture("api-members", true)?;
        let root = fixture.path();
        crate::write::file(
            &root.join("crates/jlreq/src/actual.rs"),
            concat!(
                "#![deny(dead_code)]\n",
                "pub enum Existing { Nearest, Both }\n",
                "impl Existing {\n",
                "    pub fn units(&self) -> u8 { self.local() }\n",
                "    fn local(&self) -> u8 { 0 }\n",
                "}\n",
            )
            .as_bytes(),
        )?;
        let violations = fixture_violations(root)?;
        for member in [
            "jlreq::Existing::units",
            "jlreq::Existing::Nearest",
            "jlreq::Existing::Both",
        ] {
            if !violations.iter().any(|problem| problem.contains(member)) {
                return Err(std::io::Error::other(format!(
                    "missing {member}: {violations:?}"
                )));
            }
        }
        if violations.iter().any(|problem| problem.contains("::local")) {
            return Err(std::io::Error::other("private member counted as public"));
        }
        Ok(())
    }

    #[test]
    fn aliases_and_core_exports_carry_the_operations_of_their_target() -> std::io::Result<()> {
        let fixture = redirected_fixture("api-aliases", true)?;
        let root = fixture.path();
        crate::write::file(
            &root.join("crates/jlreq-core/src/lib.rs"),
            b"pub enum Choice { Start, End }\n",
        )?;
        crate::write::file(
            &root.join("crates/jlreq/Cargo.toml"),
            b"[package]\nname='jlreq'\nversion='0.1.0'\nedition='2024'\n[lib]\npath='src/actual.rs'\n[dependencies]\njlreq-core={path='../jlreq-core'}\n",
        )?;
        crate::write::file(
            &root.join("crates/jlreq/src/actual.rs"),
            b"mod detail;\npub use jlreq_core::{Choice};\npub type Existing = detail::Value;\n",
        )?;
        crate::write::file(
            &root.join("crates/jlreq/src/detail.rs"),
            b"pub struct Value; impl Value { pub fn get(self) -> u8 { 1 } }\n",
        )?;
        crate::write::file(
            &root.join("docs/public-api.toml"),
            b"[[module]]\npath = \"jlreq\"\nitems = [\"Existing\", \"Choice\"]\n",
        )?;
        let violations = fixture_violations(root)?;
        for member in [
            "jlreq::Existing::get",
            "jlreq::Choice::Start",
            "jlreq::Choice::End",
        ] {
            if !violations.iter().any(|problem| problem.contains(member)) {
                return Err(std::io::Error::other(format!(
                    "missing {member}: {violations:?}"
                )));
            }
        }
        Ok(())
    }

    #[test]
    fn another_type_cannot_supply_a_public_constructor() -> std::io::Result<()> {
        let fixture = redirected_fixture("api-constructor", true)?;
        let root = fixture.path();
        crate::write::file(
            &root.join("crates/jlreq/src/actual.rs"),
            b"pub struct Existing; impl Existing { pub fn new() -> Self { Self } pub fn units(self) -> u8 { 7 } }\n",
        )?;
        crate::write::file(
            &root.join("docs/design/public-operations.tsv"),
            b"jlreq::Existing\tnew units\tjlreq/contract#width\n",
        )?;
        let contract = root.join("crates/jlreq/tests/contract.rs");
        let other =
            "struct Other; impl Other { fn new() -> Self { Self } fn units(self) -> u8 { 7 } }";
        for (call, missing) in [
            ("Other::new().units()", "new"),
            ("Other::units(Other::new())", "units"),
            ("Other.units()", "units"),
        ] {
            let test = format!("{other} #[test] fn width() {{ assert_eq!({call}, 7); }}");
            crate::write::file(&contract, test.as_bytes())?;
            let problems = fixture_violations(root)?;
            let expected = format!("jlreq::Existing::{missing}");
            if !problems.iter().any(|problem| problem.contains(&expected)) {
                return Err(std::io::Error::other(format!("{call} covered {expected}")));
            }
        }
        crate::write::file(
            &contract,
            b"#[test] fn width() { assert_eq!(jlreq::Existing::new().units(), 7); }",
        )?;
        let problems = fixture_violations(root)?;
        if !problems.is_empty() {
            return Err(std::io::Error::other(format!(
                "valid constructor rejected {problems:?}"
            )));
        }
        Ok(())
    }

    fn reject_unobserved_units(root: &std::path::Path, body: &str) -> std::io::Result<()> {
        let path = root.join("crates/jlreq/tests/contract.rs");
        crate::write::file(&path, body.as_bytes())?;
        let rejected = fixture_violations(root)?;
        if !rejected
            .iter()
            .any(|problem| problem.contains("jlreq::Existing::units"))
        {
            return Err(std::io::Error::other(format!(
                "inactive check passed: {body}"
            )));
        }
        Ok(())
    }

    fn reject_unrelated_bindings(root: &std::path::Path) -> std::io::Result<()> {
        let other = "struct Other; impl Other { fn units(self) -> u8 { 7 } }";
        for bindings in [
            "let x = Other;",
            "let x = jlreq::Existing; let x = Other;",
            "let x: Other = Other; { let x = jlreq::Existing; }",
            "let x = Other; { let x = jlreq::Existing; }",
        ] {
            let body =
                format!("{other} #[test] fn width() {{ {bindings} assert_eq!(x.units(), 7); }}");
            reject_unobserved_units(root, &body)?;
        }
        Ok(())
    }

    #[test]
    fn a_member_list_without_a_live_check_cannot_cover_an_operation() -> std::io::Result<()> {
        let fixture = redirected_fixture("api-witness", true)?;
        let root = fixture.path();
        crate::write::file(
            &root.join("crates/jlreq/src/actual.rs"),
            b"pub struct Existing; impl Existing { pub fn units(self) -> u8 { 7 } }\n",
        )?;
        let index = root.join("docs/design/public-operations.tsv");
        crate::write::file(&index, b"jlreq::Existing\tunits\n")?;
        let missing = fixture_violations(root)?;
        if !missing
            .iter()
            .any(|problem| problem.contains("jlreq::Existing::units"))
        {
            return Err(std::io::Error::other(format!(
                "unbound member passed: {missing:?}"
            )));
        }

        crate::write::file(&index, b"jlreq::Existing\tunits\tjlreq/contract#width\n")?;
        let path = root.join("crates/jlreq/tests/contract.rs");
        reject_unrelated_bindings(root)?;
        for body in [
            "#[test] fn removed() { assert_eq!(jlreq::Existing.units(), 7); }",
            "#[test] #[ignore] fn width() { assert_eq!(jlreq::Existing.units(), 7); }",
            "#[cfg(any())] #[test] fn width() { assert_eq!(jlreq::Existing.units(), 7); }",
            "fn width() { assert_eq!(jlreq::Existing.units(), 7); }",
            "#[test] fn width() { assert_eq!(\"jlreq::Existing.units()\", \"unrelated\"); }",
            "#[test] fn width() { let _ = jlreq::Existing.units(); }",
            "#[test] fn width() { let _ = jlreq::Existing.units(); assert!(true); }",
            "#[test] fn width() { let x = 1; { let x = jlreq::Existing.units(); } assert_eq!(x, 1); }",
            "#[test] fn width() { let x = 1; { let x: u8 = jlreq::Existing.units(); } assert_eq!(x, 1); }",
            "#[test] fn width() { let x = 1; { let (x, _) = (jlreq::Existing.units(), 2); } assert_eq!(x, 1); }",
            "#[test] fn width() { let x = 1; { let x = jlreq::Existing; x.units(); } assert_eq!(x, 1); }",
            "#[test] fn width() { let x = jlreq::Existing.units(); assert_eq!(x, x); }",
            "#[test] fn width() { let x = jlreq::Existing.units(); assert_eq!((x), x); }",
            "#[test] fn width() { let x = jlreq::Existing.units(); assert!(x == x); }",
            "#[test] fn width() { let x = jlreq::Existing.units(); assert!(x <= x); }",
            "#[test] fn width() { jlreq::Existing.units(); let x = 1; assert_eq!(x, 1); }",
            "#[test] fn width() { let _x = jlreq::Existing; _x.units(); let y = 1; assert_eq!(y, 1); }",
            "#[test] fn width() { let x = jlreq::Existing.units(); drop(x); let y = 1; assert_eq!(y, 1); }",
            "#[test] fn width() { let x = jlreq::Existing.units(); core::mem::drop(x); let y = 1; assert_eq!(y, 1); }",
            "#[test] fn width() { assert!(true || jlreq::Existing.units() == 7); }",
            "#[test] fn width() { assert!(!(false && jlreq::Existing.units() == 7)); }",
            "#[test] fn width() { let x = 1; if (false && jlreq::Existing.units() == 7) || !true { assert!(false); } assert_eq!(x, 1); }",
            "#[test] fn width() { let x = jlreq::Existing.units(); assert!((x == 7) || true); }",
            "#[test] fn width() { let x = 1; assert!((x == 1) && (true || jlreq::Existing.units() == 7)); }",
            "#[test] fn width() { let unused: u8 = jlreq::Existing.units(); let x = 1; assert_eq!(x, 1); }",
            "#[test] fn width() { let (unused, _) = (jlreq::Existing.units(), 1); let x = 1; assert_eq!(x, 1); }",
            "#[test] fn width() { let (unused, x) = (jlreq::Existing.units(), 1); assert_eq!(x, 1); }",
            "#[test] fn width() { let (_unused, (x, _)) = (0, (1, jlreq::Existing.units())); assert_eq!(x, 1); }",
            "#[test] fn width() { let discarded = jlreq::Existing.units(); let x = 1; assert_eq!(x, 1); }",
            "#[test] fn width() { let value = jlreq::Existing.units(); let unused = value; let x = 1; assert_eq!(x, 1); }",
            "#[test] fn width() { let value = jlreq::Existing.units(); let value = 1; assert_eq!(value, 1); }",
            "fn measure() -> u8 { jlreq::Existing.units() } #[test] fn width() { let unused = measure(); let x = 1; assert_eq!(x, 1); }",
            r#"#[test] fn width() { let x = 1; assert_eq!(x, 1, "{}", jlreq::Existing.units()); }"#,
            r#"#[test] fn width() { let x = 1; assert!(x > 0, "{}", jlreq::Existing.units()); }"#,
            "#[test] fn width() { let x = 1; #[cfg(any())] assert_eq!(jlreq::Existing.units(), 7); assert_eq!(x, 1); }",
            "#[test] fn width() { let x = 1; if false { assert_eq!(jlreq::Existing.units(), 7); } assert_eq!(x, 1); }",
            "#[test] fn width() { let x = 1; if !(false || true) { assert_eq!(jlreq::Existing.units(), 7); } assert_eq!(x, 1); }",
        ] {
            reject_unobserved_units(root, body)?;
        }
        crate::write::file(
            &path,
            b"fn measure() -> u8 { let x = jlreq::Existing; x.units() } #[test] fn width() { let value: u8 = measure(); let (width, value) = (value, 1); assert_eq!(width, 7); assert_eq!(value, 1); }",
        )?;
        let accepted = fixture_violations(root)?;
        if !accepted.is_empty() {
            return Err(std::io::Error::other(format!(
                "live check rejected: {accepted:?}"
            )));
        }
        Ok(())
    }

    #[test]
    fn public_functions_constants_and_markers_need_their_own_checks() -> std::io::Result<()> {
        let fixture = redirected_fixture("api-free-items", true)?;
        let root = fixture.path();
        crate::write::file(
            &root.join("crates/jlreq/src/actual.rs"),
            b"pub struct Existing; pub const EM: u8 = 8; pub fn width() -> u8 { EM }\n",
        )?;
        crate::write::file(
            &root.join("docs/public-api.toml"),
            b"[[module]]\npath = \"jlreq\"\nitems = [\"Existing\", \"EM\", \"width\"]\n",
        )?;
        let problems = fixture_violations(root)?;
        for item in ["jlreq::Existing", "jlreq::EM", "jlreq::width"] {
            if !problems.iter().any(|problem| problem.contains(item)) {
                return Err(std::io::Error::other(format!(
                    "untested {item} passed: {problems:?}"
                )));
            }
        }
        crate::write::file(
            &root.join("docs/design/public-operations.tsv"),
            b"jlreq::Existing jlreq::EM jlreq::width\t-\tjlreq/contract#grid\n",
        )?;
        crate::write::file(
            &root.join("crates/jlreq/tests/contract.rs"),
            b"#[test] fn grid() { assert_eq!(std::mem::size_of::<jlreq::Existing>(), 0); assert_eq!(jlreq::width(), 8); assert_eq!(jlreq::EM, 8); }",
        )?;
        let restored = fixture_violations(root)?;
        if !restored.is_empty() {
            return Err(std::io::Error::other(format!(
                "valid grid rejected: {restored:?}"
            )));
        }
        Ok(())
    }

    #[test]
    fn cargo_library_entrypoint_cannot_leave_a_passing_decoy() -> std::io::Result<()> {
        check_redirected_fixture("api-root-decoy", true)
    }

    #[test]
    fn native_module_path_cannot_leave_a_passing_decoy() -> std::io::Result<()> {
        check_redirected_fixture("api-module-decoy", false)
    }

    fn redirected_contract_fixture() -> std::io::Result<crate::write::Scratch> {
        let fixture = redirected_fixture("api-contract-decoy", false)?;
        let style = concat!(
            "pub enum KinsokuLevel { Loose, Strict }\n",
            "pub struct Style { kinsoku_level: KinsokuLevel }\n",
            "pub struct E;\nimpl Style {\n",
            "pub const fn answers(&self) -> [(&'static str, &'static str); 1] {\n",
            "[(\"kinsoku.level\", match self.kinsoku_level {\n",
            "KinsokuLevel::Loose => \"loose\",\n",
            "KinsokuLevel::Strict => \"strict\",\n",
            "})]\n}\n",
            "pub fn answer(mut self, question: &str, answer: &str) -> Result<Self, E> {\n",
            "match question {\n\"kinsoku.level\" => {\n",
            "self.kinsoku_level = match answer {\n",
            "\"loose\" => KinsokuLevel::Loose,\n",
            "\"strict\" => KinsokuLevel::Strict,\n",
            "_ => return Err(E),\n};\n},\n_ => return Err(E),\n}\nOk(self)\n}\n}\n",
        );
        for (path, contents) in [
            (
                "crates/jlreq-core/src/lib.rs",
                "#[path=\"real_axis.rs\"] pub mod axis; #[path=\"real_style.rs\"] pub mod style;",
            ),
            (
                "crates/jlreq-core/src/axis.rs",
                "mod private { pub trait Sealed {} } pub trait Axis: private::Sealed {}",
            ),
            ("crates/jlreq-core/src/real_axis.rs", "pub trait Axis {}"),
            ("crates/jlreq-core/src/style.rs", style),
            (
                "docs/public-api.toml",
                "sealed = [\"jlreq_core::axis::Axis\"]\n[[module]]\npath=\"jlreq_core::style\"\nitems=[\"KinsokuLevel\",\"Style\"]\n[[style_choice]]\nquestion=\"kinsoku.level\"\ntype=\"KinsokuLevel\"\ncount=2\n",
            ),
            (
                "spec/derived/questions.tsv",
                concat!(
                    "question\tconstant\tpermits\n",
                    "kinsoku.level\t",
                    "KINSOKU_LEVEL\tloose strict\n",
                ),
            ),
        ] {
            crate::write::file(&fixture.path().join(path), contents.as_bytes())?;
        }
        crate::write::file(
            &fixture.path().join("crates/jlreq-core/src/real_style.rs"),
            style.replace("\"strict\"", "\"renamed\"").as_bytes(),
        )?;
        Ok(fixture)
    }

    #[test]
    fn sealed_traits_and_style_answers_read_the_same_actual_modules() -> std::io::Result<()> {
        let fixture = redirected_contract_fixture()?;
        let output = crate::process::cargo(
            fixture.path(),
            &["check", "--workspace", "--offline"].map(std::ffi::OsStr::new),
            &[],
        )?;
        if !output.succeeded() {
            return Err(std::io::Error::other(output.stderr_text()?.to_owned()));
        }
        let mut sources = super::source::Sources::read(fixture.path())?;
        let mut violations = Vec::new();
        super::check_sealed_traits(fixture.path(), &mut sources, &mut violations)?;
        super::check_policy_space(fixture.path(), &mut sources, &mut violations)?;
        for diagnostic in ["Axis` has no private supertrait", "renamed"] {
            if !violations
                .iter()
                .any(|message| message.contains(diagnostic))
            {
                return Err(std::io::Error::other(format!(
                    "missing {diagnostic}: {violations:?}"
                )));
            }
        }
        for name in ["axis", "style"] {
            let contents = std::fs::read(
                fixture
                    .path()
                    .join(format!("crates/jlreq-core/src/{name}.rs")),
            )?;
            crate::write::file(
                &fixture
                    .path()
                    .join(format!("crates/jlreq-core/src/real_{name}.rs")),
                &contents,
            )?;
        }
        let mut restored_sources = super::source::Sources::read(fixture.path())?;
        let mut restored_violations = Vec::new();
        super::check_sealed_traits(
            fixture.path(),
            &mut restored_sources,
            &mut restored_violations,
        )?;
        super::check_policy_space(
            fixture.path(),
            &mut restored_sources,
            &mut restored_violations,
        )?;
        if !restored_violations.is_empty() {
            return Err(std::io::Error::other(format!(
                "restored contracts rejected: {restored_violations:?}"
            )));
        }
        Ok(())
    }

    /// Read one fixture source as if it were a crate's only file.
    fn read(source: &str) -> Vec<super::Declaration> {
        declarations_of(source, "src/lib.rs").expect("the fixture lexes")
    }

    #[test]
    fn zero_one_zero_allowlist_is_exact_in_both_directions() {
        let allowed = AllowedModule {
            path: "jlreq".to_owned(),
            items: ["Style".to_owned(), "compose".to_owned()]
                .into_iter()
                .collect(),
        };
        assert_eq!(
            check_allowed_items(&allowed, "pub struct Style; pub fn compose() {}"),
            Vec::<String>::new()
        );

        let violations = check_allowed_items(
            &allowed,
            "pub struct Style; pub struct RuleId; pub fn hidden_detail() {}",
        );
        assert_eq!(violations.len(), 3, "found {violations:?}");
        assert!(violations.iter().any(|line| line.contains("compose")));
        assert!(violations.iter().any(|line| line.contains("RuleId")));
        assert!(violations.iter().any(|line| line.contains("hidden_detail")));
    }

    #[test]
    fn typed_style_mapping_replaces_the_public_question_vocabulary() {
        let mappings = vec![StyleChoiceMapping {
            question: "kinsoku.level".to_owned(),
            rust_type: "KinsokuLevel".to_owned(),
            count: 4,
        }];
        let recorded = vec![DerivedQuestion {
            path: "kinsoku.level".to_owned(),
            constant: "KINSOKU_LEVEL".to_owned(),
            answers: 4,
            permits: ["very-loose", "loose", "strict", "very-strict"]
                .map(str::to_owned)
                .to_vec(),
        }];
        let style_items = std::iter::once("KinsokuLevel".to_owned()).collect();
        assert_eq!(
            check_style_choice_mappings(&mappings, &recorded, &style_items),
            Vec::<String>::new()
        );

        let grown = vec![DerivedQuestion {
            path: "kinsoku.level".to_owned(),
            constant: "KINSOKU_LEVEL".to_owned(),
            answers: 5,
            permits: ["very-loose", "loose", "strict", "very-strict", "loosest"]
                .map(str::to_owned)
                .to_vec(),
        }];
        let violations = check_style_choice_mappings(&mappings, &grown, &style_items);
        assert_eq!(violations.len(), 1, "found {violations:?}");
        assert!(violations[0].contains("KinsokuLevel"));
    }

    #[test]
    fn the_published_answer_names_are_read_from_both_directions_and_compared() {
        let derived = vec![DerivedQuestion {
            path: "kinsoku.level".to_owned(),
            constant: "KINSOKU_LEVEL".to_owned(),
            answers: 2,
            permits: ["loose", "strict"].map(str::to_owned).to_vec(),
        }];
        let sound = concat!(
            "    pub const fn answers(&self) -> [(&'static str, &'static str); 1] {\n",
            "        [\n",
            "            (\"kinsoku.level\", match self.kinsoku_level {\n",
            "                KinsokuLevel::Loose => \"loose\",\n",
            "                KinsokuLevel::Strict => \"strict\",\n",
            "            }),\n",
            "        ]\n",
            "    }\n",
            "    pub fn answer(mut self, question: &str, answer: &str) -> Result<Self, E> {\n",
            "        match question {\n",
            "            \"kinsoku.level\" => {\n",
            "                self.style.kinsoku_level = match answer {\n",
            "                    \"loose\" => KinsokuLevel::Loose,\n",
            "                    \"strict\" => KinsokuLevel::Strict,\n",
            "                    _ => return Err(E),\n",
            "                };\n",
            "            },\n",
            "            _ => return Err(E),\n",
            "        }\n",
            "        Ok(self)\n",
            "    }\n",
        );
        assert!(
            check_published_answer_names(sound, &derived).is_empty(),
            "{:?}",
            check_published_answer_names(sound, &derived)
        );

        {
            let drifted = sound.replace("=> \"strict\",", "=> \"stricter\",");
            let violations = check_published_answer_names(&drifted, &derived);
            assert_eq!(violations.len(), 2, "found {violations:?}");
            assert!(violations.iter().any(|line| line.contains("stricter")));
            assert!(violations.iter().any(|line| line.contains("inverses")));
        }

        {
            let renamed = sound.replace("kinsoku.level", "kinsoku.levels");
            let violations = check_published_answer_names(&renamed, &derived);
            assert_eq!(violations.len(), 4, "found {violations:?}");
        }

        {
            let violations = check_published_answer_names("", &derived);
            assert_eq!(violations.len(), 2, "found {violations:?}");
            assert!(violations.iter().all(|line| line.contains("publishes no")));
        }
    }

    /// One member holding exactly this fixture, published under this crate name.
    fn member(name: &str, source: &str) -> super::Member {
        super::Member {
            path: name.replace('-', "_"),
            name: name.to_owned(),
            publication: super::Publication::Published,
            files: 1,
            declarations: read(source),
        }
    }

    /// One explicitly non-publishable fixture member.
    fn internal_member(name: &str, source: &str) -> super::Member {
        let mut member = member(name, source);
        member.publication = super::Publication::Internal;
        member
    }

    /// A surface of one fixture crate.
    fn surface(name: &str, source: &str) -> Surface {
        Surface {
            members: vec![member(name, source)],
        }
    }

    /// A compact historical fixture for the parser checks below.
    /// The retired control file is intentionally not part of the repository or the production gate.
    fn control() -> Control {
        Control {
            frozen: vec![(
                TypePath::parse("jlreq_spec::Provenance").expect("fixture type path"),
                vec!["is_specified".to_owned()],
            )],
            exempt: vec![(
                TypePath::parse("jlreq_unit::Direction").expect("fixture type path"),
                "the fixture closes the two directions".to_owned(),
            )],
            forbidden: vec![
                Forbidden {
                    crates: vec!["jlreq-line".to_owned()],
                    item_names: vec!["measure".to_owned()],
                    signature: None,
                },
                Forbidden {
                    crates: vec!["jlreq-class".to_owned()],
                    item_names: Vec::new(),
                    signature: Some("(char) -> Class".to_owned()),
                },
            ],
            closed_choices: vec![ClosedChoices {
                question: "kinsoku.level".to_owned(),
                count: 4,
            }],
        }
    }

    #[test]
    fn the_gate_takes_no_arguments() {
        super::run(&["--check".to_owned()]).unwrap_err();
    }

    #[test]
    fn the_jlreq_release_surface_is_checked_for_compatibility() {
        let surface = Surface {
            members: vec![
                internal_member("jlreq", "pub struct PublicApi;\n"),
                internal_member("jlreq-unit", "pub struct LegacyApi;\n"),
            ],
        };
        let checked: Vec<_> = surface
            .published()
            .map(|member| member.name.as_str())
            .collect();
        assert_eq!(
            checked,
            ["jlreq"],
            "publish=false keeps the release blocked, not the API gate blind"
        );
    }

    #[test]
    fn literal_prefixes_are_not_identifiers_and_code_keeps_its_byte_offsets() {
        let source =
            "b'x' br#\"/*\"# c\"a\" cr#\"//\"# \"日本語\"\n/** 文 */ pub fn visible<'a>() {}";
        let code = code_only(source);
        assert_eq!(code.split_whitespace().next(), Some("pub"));
        assert_eq!(code.find("visible"), source.find("visible"));
        assert_eq!(code.lines().count(), source.lines().count());
        assert!(code.contains("visible<'a>"));
    }

    #[test]
    fn prose_and_strings_are_not_code() {
        let source = "//! A doc comment naming pub struct Sneaky and a font.\n\
                      /* nested /* block */ comment with pub enum Hidden */\n\
                      const NAME: &str = \"pub struct InString\";\n";
        let cleaned = code_only(source);
        assert!(!cleaned.contains("Sneaky"), "{cleaned}");
        assert!(!cleaned.contains("Hidden"), "{cleaned}");
        assert!(!cleaned.contains("InString"), "{cleaned}");
        assert_eq!(
            cleaned.lines().count(),
            source.lines().count(),
            "a finding must still name its own line"
        );
    }

    #[test]
    fn a_lifetime_is_not_a_character_literal() {
        let cleaned = code_only("pub struct Runs<'a> { slots: &'a [char] }\nlet quote = '\"';\n");
        assert!(cleaned.contains("Runs<'a>"), "{cleaned}");
        assert!(cleaned.contains("&'a [char]"), "{cleaned}");
        let declarations = read("pub struct Runs<'a> { c: char }\npub struct After;\n");
        assert_eq!(declarations.len(), 2, "the quote did not swallow the file");
    }

    #[test]
    fn a_raw_string_ends_at_its_own_hashes() {
        let cleaned = code_only("let text = r#\"a \" quote\"#;\npub enum Seen { One }\n");
        assert!(cleaned.contains("pub enum Seen"), "{cleaned}");
    }

    #[test]
    fn a_public_type_is_read_with_its_attribute() {
        let declarations = read(
            "#[derive(Debug)]\n#[non_exhaustive]\npub struct Item { start: u32 }\n\
             pub enum Side { Start, End }\npub(crate) struct Private;\n",
        );
        let item = declarations
            .iter()
            .find(|each| each.name == "Item")
            .expect("Item is declared");
        assert_eq!(item.kind, Kind::Struct);
        assert_eq!(item.openness, Openness::Open);
        assert_eq!(item.construction, Construction::Sealed);
        let side = declarations
            .iter()
            .find(|each| each.name == "Side")
            .expect("Side is declared");
        assert_eq!(side.openness, Openness::Exhaustive);
        let private = declarations
            .iter()
            .find(|each| each.name == "Private")
            .expect("Private is declared");
        assert_eq!(private.visibility, Visibility::Restricted);
    }

    #[test]
    fn an_open_enum_still_lets_a_caller_name_a_variant() {
        let declarations = read(
            "#[non_exhaustive]\npub enum Frame { Solid, FullEm }\n\
             #[non_exhaustive]\npub enum Sealed { #[non_exhaustive] One, #[non_exhaustive] Two }\n",
        );
        let frame = declarations
            .iter()
            .find(|each| each.name == "Frame")
            .expect("Frame is declared");
        assert_eq!(
            frame.construction,
            Construction::Nameable,
            "`#[non_exhaustive]` on an enum does not hide its variants"
        );
        let sealed = declarations
            .iter()
            .find(|each| each.name == "Sealed")
            .expect("Sealed is declared");
        assert_eq!(sealed.construction, Construction::Sealed);
    }

    #[test]
    fn a_signature_keeps_its_parameters_and_resolves_self() {
        let declarations = read(
            "pub struct Cursor;\nimpl Cursor {\n  pub const fn new() -> Self { Self }\n\
             pub fn advance(self, by: InlineExtent, and: &mut Carry) -> Self { self }\n}\n",
        );
        let new = declarations
            .iter()
            .find(|each| each.name == "new")
            .expect("new is declared");
        assert_eq!(new.signature.receiver, Receiver::Absent);
        assert_eq!(new.signature.result, ["Cursor"], "Self is resolved");
        let advance = declarations
            .iter()
            .find(|each| each.name == "advance")
            .expect("advance is declared");
        assert_eq!(advance.signature.receiver, Receiver::Present);
        assert_eq!(
            advance.signature.parameters.len(),
            2,
            "the receiver is not a parameter"
        );
    }

    #[test]
    fn a_macro_generated_constructor_is_seen_where_it_is_written() {
        let source = "macro_rules! axis_scalar {\n  ($type:ident, $what:literal) => {\n\
                      impl $type {\n  pub const ZERO: Self = Self(0);\n\
                      pub const fn new(units: i32) -> Option<Self> { None }\n  }\n  };\n}\n\
                      #[non_exhaustive]\npub struct InlineExtent(i32);\n\
                      axis_scalar!(InlineExtent, \"extent along the inline axis\");\n";
        let holder = member("jlreq-unit", source);
        assert!(
            obtainable_types(&holder).contains("InlineExtent"),
            "the expansion declares `InlineExtent::new`"
        );
    }

    #[test]
    fn an_expansion_no_invocation_bound_is_reported_rather_than_skipped() {
        let source = "macro_rules! declare {\n  ($name:ident) => {\n\
                      #[non_exhaustive]\n  pub struct $name(i32);\n  };\n}\n\
                      declare!();\n";
        let mut violations = Vec::new();
        check_readability(&surface("jlreq-unit", source), &mut violations);
        assert_eq!(
            violations.len(),
            1,
            "a surface the gate cannot read is not a surface it passes: {violations:?}"
        );

        let mut bound = Vec::new();
        check_readability(
            &surface(
                "jlreq-unit",
                "macro_rules! declare {\n  ($name:ident) => {\n\
                 #[non_exhaustive]\n  pub struct $name(i32);\n  };\n}\ndeclare!(Advance);\n",
            ),
            &mut bound,
        );
        assert!(bound.is_empty(), "{bound:?}");
    }

    #[test]
    fn a_reexport_publishes_the_names_it_names() {
        let declarations = read(
            "pub use crate::axis::{Direction, Side};\npub use crate::length::Em as Fraction;\n\
             use crate::hidden::NotPublished;\n",
        );
        let names: Vec<&str> = declarations
            .iter()
            .filter(|each| each.kind == Kind::Reexport)
            .map(|each| each.name.as_str())
            .collect();
        assert_eq!(names, ["Direction", "Side", "Fraction"]);
        assert_eq!(
            reexported_names(&tokenize("crate :: a :: b")),
            ["b"],
            "only the leaf is published"
        );
    }

    #[test]
    fn a_test_module_is_not_a_surface() {
        let declarations = read("#[cfg(test)]\nmod tests {\n  pub struct Fixture;\n}\n");
        assert!(
            !declarations.iter().any(|each| each.name == "Fixture"),
            "a test fixture is not published"
        );
    }

    #[test]
    fn an_exhaustive_public_type_is_a_violation_unless_it_is_exempt() {
        let mut violations = Vec::new();
        check_exhaustiveness(
            &control(),
            &surface("jlreq-unit", "pub struct Leaked { pub bytes: u32 }\n"),
            &mut violations,
        );
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(
            violations[0].contains("jlreq_unit::Leaked"),
            "{violations:?}"
        );

        let mut permitted = Vec::new();
        check_exhaustiveness(
            &control(),
            &surface(
                "jlreq-unit",
                "pub enum Direction { Horizontal, Vertical }\n",
            ),
            &mut permitted,
        );
        assert!(permitted.is_empty(), "{permitted:?}");
    }

    #[test]
    fn an_exemption_the_code_has_reversed_is_a_violation() {
        let mut violations = Vec::new();
        check_exhaustiveness(
            &control(),
            &surface(
                "jlreq-unit",
                "#[non_exhaustive]\npub enum Direction { Horizontal, Vertical }\n",
            ),
            &mut violations,
        );
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(violations[0].contains("remove the"), "{violations:?}");
    }

    #[test]
    fn a_missing_or_growing_projection_is_a_violation() {
        let mut missing = Vec::new();
        check_projections(
            &control(),
            &surface("jlreq-spec", "#[non_exhaustive]\npub struct Provenance;\n"),
            &mut missing,
        );
        assert_eq!(missing.len(), 1, "{missing:?}");
        assert!(missing[0].contains("is_specified"), "{missing:?}");

        let mut growing = Vec::new();
        check_projections(
            &control(),
            &surface(
                "jlreq-spec",
                "#[non_exhaustive]\npub struct Provenance;\nimpl Provenance {\n\
                 pub const fn is_specified(self) -> Reason { Reason::Stated }\n}\n",
            ),
            &mut growing,
        );
        assert_eq!(growing.len(), 1, "{growing:?}");
        assert!(growing[0].contains("not frozen"), "{growing:?}");

        let mut held = Vec::new();
        check_projections(
            &control(),
            &surface(
                "jlreq-spec",
                "#[non_exhaustive]\npub struct Provenance;\nimpl Provenance {\n\
                 pub const fn is_specified(self) -> bool { true }\n}\n",
            ),
            &mut held,
        );
        assert!(held.is_empty(), "{held:?}");
    }

    #[test]
    fn a_projection_on_a_type_that_does_not_exist_yet_is_reported_not_failed_on() {
        let mut violations = Vec::new();
        check_projections(&control(), &surface("jlreq-line", ""), &mut violations);
        assert!(
            violations.is_empty(),
            "`jlreq_line::Fit` arrives at M1; its absence is a milestone, not a breach"
        );
    }

    #[test]
    fn a_sealed_input_nobody_can_build_is_a_violation() {
        let mut violations = Vec::new();
        check_construction(
            &surface(
                "jlreq-unit",
                "#[non_exhaustive]\npub struct Demand { start: u32 }\n\
                 pub fn compose(demand: Demand) -> u32 { 0 }\n",
            ),
            &mut violations,
        );
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(violations[0].contains("hands one over"), "{violations:?}");
    }

    #[test]
    fn every_shape_the_design_obtains_a_value_by_satisfies_the_check() {
        for entry in [
            "impl Demand { pub const fn new(start: u32) -> Self { Self { start } } }",
            "impl Demand { pub fn parse(text: &str) -> Option<Self> { None } }",
            "impl Demand { pub fn build(text: &str) -> Result<Self, Error> { Err(Error) } }",
            "impl Demand { pub const ALL: &'static [Self] = &[]; }",
            "pub struct Book;\nimpl Book { pub const ONE: Self = Book; \
             pub fn demands(self) -> &'static [Demand] { &[] } }",
        ] {
            let source = format!(
                "#[non_exhaustive]\npub struct Demand {{ start: u32 }}\n\
                 pub fn compose(demand: Demand) -> u32 {{ 0 }}\n{entry}\n"
            );
            let mut violations = Vec::new();
            check_construction(&surface("jlreq-unit", &source), &mut violations);
            assert!(violations.is_empty(), "{entry}: {violations:?}");
        }
    }

    #[test]
    fn a_builder_method_alone_is_not_a_way_in() {
        let source = "#[non_exhaustive]\npub struct Demand { start: u32 }\n\
                      pub fn compose(demand: Demand) -> u32 { 0 }\n\
                      impl Demand { pub const fn with_start(mut self, start: u32) -> Self { self } }\n";
        let mut violations = Vec::new();
        check_construction(&surface("jlreq-unit", source), &mut violations);
        assert_eq!(
            violations.len(),
            1,
            "reaching a builder already requires the value: {violations:?}"
        );
    }

    #[test]
    fn a_producer_a_caller_cannot_reach_is_not_a_way_in() {
        let source = "#[non_exhaustive]\npub struct Demand { start: u32 }\n\
                      pub fn compose(demand: Demand) -> u32 { 0 }\n\
                      #[non_exhaustive]\npub struct Sealed { held: u32 }\n\
                      impl Sealed { pub fn demand(self) -> Demand { todo } }\n";
        let mut violations = Vec::new();
        check_construction(&surface("jlreq-unit", source), &mut violations);
        assert_eq!(
            violations.len(),
            1,
            "nothing hands over the `Sealed` the producer needs: {violations:?}"
        );
    }

    #[test]
    fn a_sealed_type_no_caller_passes_in_needs_no_way_in() {
        let mut violations = Vec::new();
        check_construction(
            &surface(
                "jlreq-unit",
                "#[non_exhaustive]\npub struct Distribution { next: usize }\n\
                 pub fn distribute() -> Distribution { Distribution { next: 0 } }\n",
            ),
            &mut violations,
        );
        assert!(
            violations.is_empty(),
            "an output nobody hands back in is not an input: {violations:?}"
        );
    }

    #[test]
    fn a_forbidden_name_is_caught_only_where_it_is_declared() {
        let mut declared = Vec::new();
        check_forbidden_names(
            &control(),
            &surface("jlreq-line", "pub fn measure(text: &str) -> u32 { 0 }\n"),
            &mut declared,
        );
        assert_eq!(declared.len(), 1, "{declared:?}");

        let mut parameter = Vec::new();
        check_forbidden_names(
            &control(),
            &surface(
                "jlreq-line",
                "//! Composing to a measure. See the font note.\n\
                 pub fn compose(text: &str, measure: u32, width: u32) -> u32 { 0 }\n",
            ),
            &mut parameter,
        );
        assert!(
            parameter.is_empty(),
            "a parameter name and prose are not declarations: {parameter:?}"
        );

        let mut elsewhere = Vec::new();
        check_forbidden_names(
            &control(),
            &surface("jlreq-unit", "pub fn measure() -> u32 { 0 }\n"),
            &mut elsewhere,
        );
        assert!(
            elsewhere.is_empty(),
            "the guard covers the crates the file names: {elsewhere:?}"
        );
    }

    #[test]
    fn a_reexported_forbidden_name_is_still_declared_publicly() {
        let mut violations = Vec::new();
        check_forbidden_names(
            &control(),
            &surface("jlreq-line", "pub use crate::inner::measure;\n"),
            &mut violations,
        );
        assert_eq!(
            violations.len(),
            1,
            "a re-export is how this workspace publishes an item: {violations:?}"
        );
    }

    #[test]
    fn the_total_classification_function_is_caught_in_three_shapes() {
        for result in ["Class", "Option<Class>", "Result<Class, Error>"] {
            let source = format!("pub fn classify(point: char) -> {result} {{ todo }}\n");
            let mut violations = Vec::new();
            check_forbidden_signatures(
                &control(),
                &surface("jlreq-class", &source),
                &mut violations,
            );
            assert_eq!(violations.len(), 1, "{result}: {violations:?}");
        }
    }

    #[test]
    fn an_honest_classification_signature_is_not_the_forbidden_one() {
        for source in [
            "pub fn classify(text: Text<'_>, at: ItemIndex) -> Classified { todo }\n",
            "pub fn candidates(point: char) -> &'static [Class] { &[] }\n",
            "pub fn classify(point: char, frame: Frame) -> Class { todo }\n",
        ] {
            let mut violations = Vec::new();
            check_forbidden_signatures(
                &control(),
                &surface("jlreq-class", source),
                &mut violations,
            );
            assert!(violations.is_empty(), "{source}: {violations:?}");
        }
    }

    #[test]
    fn the_control_file_is_read_as_entries() {
        let entries = entries_of(
            "[[frozen]]\ntype = \"a::B\"\nprojections = [\n  \"is_one\",\n  \"is_two\",\n]\n\
             [[exempt]]\ntype = \"a::C\"\nwhy = \"the specification closes it\"\n",
        );
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].list("projections"), ["is_one", "is_two"]);
        assert_eq!(entries[1].single("type"), Some("a::C"));
    }

    #[test]
    fn a_bracket_inside_a_sentence_does_not_open_an_array() {
        let entries =
            entries_of("[[forbidden]]\nwhy = \"a [bracketed] aside\"\ncrates = [\"jlreq\"]\n");
        assert_eq!(entries[0].list("crates"), ["jlreq"]);
        assert_eq!(entries[0].list("why"), ["a [bracketed] aside"]);
    }

    #[test]
    fn a_control_file_missing_a_table_cannot_be_read() {
        assert!(TypePath::parse("jlreq_spec::Provenance").is_some());
        assert!(TypePath::parse("Provenance").is_none());
        super::frozen_entries(&entries_of("[[frozen]]\ntype = \"a::B\"\n")).unwrap_err();
        super::exempt_entries(&entries_of("[[exempt]]\ntype = \"a::B\"\n")).unwrap_err();
        super::forbidden_entries(&entries_of("[[forbidden]]\nitem_names = [\"font\"]\n"))
            .unwrap_err();
    }

    #[test]
    fn a_result_is_recognized_through_one_wrapper_only() {
        let owned = |texts: &[&str]| -> Vec<String> {
            texts.iter().map(|each| (*each).to_owned()).collect()
        };
        assert!(results_in(&owned(&["Class"]), "Class"));
        assert!(results_in(&owned(&["Option", "<", "Class", ">"]), "Class"));
        assert!(results_in(
            &owned(&["Result", "<", "Class", ",", "E", ">"]),
            "Class"
        ));
        assert!(!results_in(&owned(&["&", "[", "Class", "]"]), "Class"));
        assert!(!results_in(&owned(&["Option", "<", "Other", ">"]), "Class"));
    }

    #[test]
    fn a_closed_answer_is_a_boolean_or_a_type_the_specification_closes() {
        let closed: BTreeSet<&str> = std::iter::once("Class").collect();
        assert!(answers_a_closed_set(&["bool".to_owned()], &closed));
        assert!(answers_a_closed_set(&["Class".to_owned()], &closed));
        assert!(!answers_a_closed_set(&["Reason".to_owned()], &closed));
        assert!(!answers_a_closed_set(
            &[
                "Option".to_owned(),
                "<".to_owned(),
                "bool".to_owned(),
                ">".to_owned()
            ],
            &closed
        ));
    }

    #[test]
    fn a_signature_shape_is_read_from_the_control_file() {
        let (parameters, result) =
            parse_signature_spec("(char) -> Class").expect("the shipped shape parses");
        assert_eq!(parameters, ["char"]);
        assert_eq!(result, "Class");
        assert!(parse_signature_spec("nonsense").is_none());
    }

    #[test]
    fn a_closed_answer_set_that_grew_is_refused() {
        let derived = |answers: usize| {
            vec![DerivedQuestion {
                path: "kinsoku.level".to_owned(),
                constant: "KINSOKU_LEVEL".to_owned(),
                answers,
                permits: (0..answers).map(|at| format!("answer-{at}")).collect(),
            }]
        };
        let control = Control {
            frozen: Vec::new(),
            exempt: Vec::new(),
            forbidden: Vec::new(),
            closed_choices: vec![ClosedChoices {
                question: "kinsoku.level".to_owned(),
                count: 4,
            }],
        };
        assert_eq!(
            check_closed_choices(&control, &derived(4)),
            Vec::<String>::new()
        );
        let grown = check_closed_choices(&control, &derived(5));
        assert_eq!(grown.len(), 1, "{grown:?}");
        assert!(grown[0].contains("closes `kinsoku.level` at 4 answer(s)"));
        let absent = check_closed_choices(&control, &[]);
        assert_eq!(absent.len(), 1, "{absent:?}");
        assert!(absent[0].contains("a control over a question that does not exist"));
    }

    #[test]
    fn the_repository_itself_holds_every_check() {
        let violations = super::run(&[]).expect("the 0.1.0 API gate runs");
        assert!(violations.is_empty(), "{violations:#?}");
    }
}
