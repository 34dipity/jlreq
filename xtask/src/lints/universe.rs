// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files the `lints` gate reads: every Rust file the repository holds, and each one a Cargo target compiles.
//!
//! The set is closed rather than chosen.
//! It is every path git lists that ends in `.rs`, wherever it is, except the fixtures under `xtask/tests/lints/`, which exist to be refused.
//! A symbolic link anywhere git lists one is refused rather than followed, because a name that points elsewhere, a directory's above all, can hide a file from the set or bring one in from outside it.
//!
//! Every file in the set must also be one some Cargo target compiles.
//! A file nothing compiles is Rust no build checks and no test runs, so a finding in it or its absence means nothing, and it is the one place a refused shape could be kept out of every other gate's sight.
//! What is compiled is found the way rustc finds it: from each package's target roots, as its manifest declares them and as Cargo discovers them, through every `mod` declaration and its `#[path]`, and through every `include!` of a literal path.
//! A file the walk cannot reach is reported, so a redirect this reader does not understand fails the gate rather than passing it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use syn::visit::Visit;

use super::Source;
use crate::process;
use crate::shared;

/// The directory of fixtures, which the gate does not read as the repository's own code.
pub(super) const FIXTURES: &str = "xtask/tests/lints/";

/// What the gate read, and what it found wrong with the set itself.
#[derive(Debug, Default)]
pub(super) struct Universe {
    /// Every Rust file that parsed, in path order.
    pub(super) sources: Vec<Source>,
    /// A symbolic link, a file that does not parse, and a file no target compiles, one line each.
    pub(super) violations: Vec<String>,
}

/// Read every Rust file of the repository at `root`.
///
/// # Errors
///
/// Git could not list the repository, or a file it lists could not be read.
pub(super) fn read(root: &Path) -> io::Result<Universe> {
    let tracked = process::tracked_paths(root, &[])?;
    let mut universe = Universe::default();
    let mut rust = BTreeSet::new();
    for path in &tracked {
        let metadata = match fs::symlink_metadata(root.join(path)) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if metadata.file_type().is_symlink() {
            universe.violations.push(format!(
                "{path}: is a symbolic link; the gate reads the tree git lists and follows no name \
                 that can hide Rust from it or bring Rust in from outside it"
            ));
            continue;
        }
        let rust_file = Path::new(path)
            .extension()
            .is_some_and(|extension| extension == "rs");
        if !rust_file || path.starts_with(FIXTURES) {
            continue;
        }
        rust.insert(path.clone());
        let text = fs::read_to_string(root.join(path))?;
        match Source::parse(path, text) {
            Ok(source) => universe.sources.push(source),
            Err(error) => universe.violations.push(format!(
                "{path}:{line}: does not parse as a Rust file, so no rule can read it: {error}",
                line = error.span().start().line
            )),
        }
    }
    let mut roots = BTreeSet::new();
    for manifest in tracked
        .iter()
        .filter(|path| *path == "Cargo.toml" || path.ends_with("/Cargo.toml"))
    {
        let text = fs::read_to_string(root.join(manifest))?;
        let directory = manifest
            .strip_suffix("Cargo.toml")
            .unwrap_or_default()
            .trim_end_matches('/');
        roots.extend(target_roots(directory, &text, &rust));
    }
    let parsed: BTreeMap<&str, &syn::File> = universe
        .sources
        .iter()
        .map(|source| (source.path.as_str(), &source.syntax))
        .collect();
    let compiled = compiled(&roots, &parsed, &rust);
    universe.violations.extend(
        rust.iter()
            .filter(|path| !compiled.contains(*path))
            .map(|path| {
                format!(
                    "{path}: no Cargo target compiles it: no target root reaches it through `mod`, \
                     `#[path]` or `include!`; declare it as a module, move it under {FIXTURES} as a \
                     fixture, or delete it"
                )
            }),
    );
    Ok(universe)
}

/// The target roots of the package whose manifest is `manifest`, in `directory`, among the Rust files `rust`.
///
/// A manifest with no `[package]` table is a virtual workspace and declares none.
/// Each explicit `path` of a `[lib]`, `[[bin]]`, `[[example]]`, `[[test]]` or `[[bench]]` table is a root, and so is each file Cargo discovers: `src/lib.rs`, `src/main.rs`, `build.rs`, and each `name.rs` or `name/main.rs` directly under `src/bin`, `examples`, `tests` and `benches`, unless the manifest turns that discovery off.
fn target_roots(directory: &str, manifest: &str, rust: &BTreeSet<String>) -> BTreeSet<String> {
    let mut package = false;
    let mut table = "";
    let mut explicit = BTreeSet::new();
    let mut off = BTreeSet::new();
    let mut build = Some(String::from("build.rs"));
    for raw in manifest.lines() {
        let line = shared::before_comment(raw).trim();
        if line.starts_with('[') {
            table = line;
            package |= line == "[package]";
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match table {
            "[lib]" | "[[bin]]" | "[[example]]" | "[[test]]" | "[[bench]]" if key == "path" => {
                if let Some(path) = shared::basic_string(value) {
                    explicit.insert(normalize(&join(directory, path)));
                }
            },
            "[package]" if key == "build" => {
                build = shared::basic_string(value).map(str::to_owned);
            },
            "[package]" if key.starts_with("auto") && value == "false" => {
                off.insert(key.to_owned());
            },
            _ => {},
        }
    }
    if !package {
        return BTreeSet::new();
    }
    let mut roots = explicit;
    let discovery = [
        ("autolib", "src/lib.rs", None),
        ("autobins", "src/main.rs", Some("src/bin")),
        ("autoexamples", "", Some("examples")),
        ("autotests", "", Some("tests")),
        ("autobenches", "", Some("benches")),
    ];
    for (switch, file, targets) in discovery {
        if off.contains(switch) {
            continue;
        }
        if !file.is_empty() {
            roots.insert(join(directory, file));
        }
        if let Some(targets) = targets {
            let prefix = format!("{}/", join(directory, targets));
            roots.extend(
                rust.iter()
                    .filter(|path| discovered(path, &prefix))
                    .cloned(),
            );
        }
    }
    if let Some(build) = build {
        roots.insert(normalize(&join(directory, &build)));
    }
    roots.retain(|root| rust.contains(root));
    roots
}

/// Whether `path` is a target Cargo discovers directly under the directory `prefix` ends with: `name.rs` or `name/main.rs`.
fn discovered(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix)
        .is_some_and(|rest| match rest.split_once('/') {
            None => true,
            Some((_, file)) => file == "main.rs",
        })
}

/// One file the walk has still to read, and the file whose place in the module tree resolves what it declares.
///
/// The two differ only for a file spliced in with `include!`, whose items are read as if they were written in the file that includes it.
#[derive(Debug)]
struct Pending {
    /// The file whose items are read.
    file: String,
    /// The file its `mod` declarations are resolved from.
    context: String,
    /// Whether that file declares its children beside itself: a crate root, a `mod.rs`, or a file reached through `#[path]`.
    beside: bool,
}

/// Every file of `rust` the target `roots` reach, reading the parsed files `parsed`.
fn compiled(
    roots: &BTreeSet<String>,
    parsed: &BTreeMap<&str, &syn::File>,
    rust: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut reached = BTreeSet::new();
    let mut pending: Vec<Pending> = roots
        .iter()
        .map(|root| Pending {
            file: root.clone(),
            context: root.clone(),
            beside: true,
        })
        .collect();
    while let Some(next) = pending.pop() {
        if !reached.insert(next.file.clone()) {
            continue;
        }
        let Some(syntax) = parsed.get(next.file.as_str()) else {
            continue;
        };
        let mut declared = Vec::new();
        declarations(&syntax.items, &mut Vec::new(), &mut declared);
        for declaration in &declared {
            if let Some((child, beside)) = resolve(&next.context, next.beside, declaration, rust) {
                pending.push(Pending {
                    context: child.clone(),
                    file: child,
                    beside,
                });
            }
        }
        let mut includes = Includes::default();
        includes.visit_file(syntax);
        for target in includes.targets {
            pending.push(Pending {
                file: normalize(&join(parent(&next.file), &target)),
                context: next.context.clone(),
                beside: next.beside,
            });
        }
    }
    reached
}

/// A `mod name;` item: the inline modules around it, its name, and its `#[path]`.
#[derive(Debug, PartialEq, Eq)]
struct Declaration {
    /// The directory each enclosing inline module makes, outermost first.
    enclosing: Vec<String>,
    /// The module's name, without a raw identifier's `r#`.
    name: String,
    /// Its `#[path]`, when it has one.
    path: Option<String>,
}

/// Every `mod name;` among `items`, descending into inline modules.
fn declarations(items: &[syn::Item], enclosing: &mut Vec<String>, found: &mut Vec<Declaration>) {
    for item in items {
        let syn::Item::Mod(module) = item else {
            continue;
        };
        let name = module.ident.to_string();
        let name = name.strip_prefix("r#").unwrap_or(&name).to_owned();
        let path = path_attribute(&module.attrs);
        match &module.content {
            None => found.push(Declaration {
                enclosing: enclosing.clone(),
                name,
                path,
            }),
            Some((_, inner)) => {
                enclosing.push(path.unwrap_or(name));
                declarations(inner, enclosing, found);
                enclosing.pop();
            },
        }
    }
}

/// The value of the first `#[path = "..."]` among `attributes`.
fn path_attribute(attributes: &[syn::Attribute]) -> Option<String> {
    attributes.iter().find_map(|attribute| {
        let syn::Meta::NameValue(pair) = &attribute.meta else {
            return None;
        };
        let syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(value),
            ..
        }) = &pair.value
        else {
            return None;
        };
        pair.path.is_ident("path").then(|| value.value())
    })
}

/// The file `declaration` names when it is written in `context`, and whether that file declares its own children beside itself.
///
/// A file that declares its children beside itself resolves them in its own directory, and any other file in the directory its own name makes.
/// A `#[path]` no inline module encloses is relative to the declaring file's directory, and one inside an inline module to the directory the enclosing modules make.
/// Without a `#[path]`, `name.rs` is tried before `name/mod.rs`.
/// rustc reads a file reached through `#[path]` as if it were a `mod.rs`, so its children are its siblings.
fn resolve(
    context: &str,
    beside: bool,
    declaration: &Declaration,
    rust: &BTreeSet<String>,
) -> Option<(String, bool)> {
    let directory = parent(context);
    let mut base = if beside {
        directory.to_owned()
    } else {
        context.strip_suffix(".rs").unwrap_or(context).to_owned()
    };
    for each in &declaration.enclosing {
        base = join(&base, each);
    }
    let name = &declaration.name;
    let candidates = match &declaration.path {
        Some(path) if declaration.enclosing.is_empty() => vec![(join(directory, path), true)],
        Some(path) => vec![(join(&base, path), true)],
        None => vec![
            (join(&base, &format!("{name}.rs")), false),
            (join(&base, &format!("{name}/mod.rs")), true),
        ],
    };
    candidates
        .into_iter()
        .map(|(candidate, is_beside)| (normalize(&candidate), is_beside))
        .find(|(candidate, _)| rust.contains(candidate))
}

/// Every literal path a file splices in with `include!`.
#[derive(Debug, Default)]
struct Includes {
    /// The paths, as written, relative to the including file's directory.
    targets: Vec<String>,
}

impl Visit<'_> for Includes {
    fn visit_macro(&mut self, invocation: &syn::Macro) {
        let named = invocation
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "include");
        if named {
            match invocation.parse_body::<syn::LitStr>() {
                Ok(target) => self.targets.push(target.value()),
                Err(_) => syn::visit::visit_macro(self, invocation),
            }
        } else {
            syn::visit::visit_macro(self, invocation);
        }
    }
}

/// The directory part of a repository path, empty for a file at the root.
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(directory, _)| directory)
}

/// `path` under `directory`, where an empty directory is the root.
fn join(directory: &str, path: &str) -> String {
    if directory.is_empty() {
        path.to_owned()
    } else {
        format!("{directory}/{path}")
    }
}

/// A repository path with its empty, `.` and `..` components folded away.
fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {},
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            },
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{compiled, discovered, normalize, read, target_roots};
    use crate::process;
    use crate::syntax::parse_file;
    use crate::write::Scratch;

    /// The files `roots` reach among `files`, each a path and its source.
    fn reach(roots: &[&str], files: &[(&str, &str)]) -> BTreeSet<String> {
        let parsed: Vec<(String, syn::File)> = files
            .iter()
            .map(|(path, text)| ((*path).to_owned(), parse_file(text).expect("parses")))
            .collect();
        let map: BTreeMap<&str, &syn::File> = parsed
            .iter()
            .map(|(path, file)| (path.as_str(), file))
            .collect();
        let rust: BTreeSet<String> = files.iter().map(|(path, _)| (*path).to_owned()).collect();
        let roots: BTreeSet<String> = roots.iter().map(|root| (*root).to_owned()).collect();
        compiled(&roots, &map, &rust)
    }

    fn set(paths: &[&str]) -> BTreeSet<String> {
        paths.iter().map(|path| (*path).to_owned()).collect()
    }

    #[test]
    fn a_crate_root_declares_its_children_beside_itself_and_a_module_below_its_own_name() {
        let reached = reach(
            &["c/src/lib.rs"],
            &[
                ("c/src/lib.rs", "mod a; mod b;"),
                ("c/src/a.rs", "mod inner;"),
                ("c/src/a/inner.rs", ""),
                ("c/src/b/mod.rs", "mod leaf;"),
                ("c/src/b/leaf.rs", ""),
                ("c/src/stray.rs", ""),
            ],
        );
        assert_eq!(
            reached,
            set(&[
                "c/src/a.rs",
                "c/src/a/inner.rs",
                "c/src/b/leaf.rs",
                "c/src/b/mod.rs",
                "c/src/lib.rs",
            ])
        );
    }

    #[test]
    fn a_path_attribute_and_an_inline_module_move_where_a_child_is_found() {
        let reached = reach(
            &["t/tests/lock.rs"],
            &[
                (
                    "t/tests/lock.rs",
                    "#[path = \"common/lock.rs\"] mod lock;\nmod r#inline { mod deep; #[path = \"x.rs\"] mod renamed; }\n#[path = \"elsewhere\"] mod moved { mod here; }",
                ),
                ("t/tests/common/lock.rs", "mod sibling;"),
                ("t/tests/common/sibling.rs", ""),
                ("t/tests/inline/deep.rs", ""),
                ("t/tests/inline/x.rs", ""),
                ("t/tests/elsewhere/here.rs", ""),
            ],
        );
        assert_eq!(reached.len(), 6, "{reached:?}");
    }

    #[test]
    fn an_included_file_is_compiled_and_resolves_its_modules_where_it_is_included() {
        let reached = reach(
            &["p/src/main.rs"],
            &[
                ("p/src/main.rs", "fn main() {}\ninclude!(\"part/body.rs\");"),
                (
                    "p/src/part/body.rs",
                    "mod helper; fn f() { let _ = include!(\"../value.rs\"); }",
                ),
                ("p/src/helper.rs", ""),
                ("p/src/value.rs", ""),
                ("p/src/include_str.rs", ""),
            ],
        );
        assert_eq!(
            reached,
            set(&[
                "p/src/helper.rs",
                "p/src/main.rs",
                "p/src/part/body.rs",
                "p/src/value.rs",
            ])
        );
    }

    #[test]
    fn a_declaration_that_resolves_to_nothing_reaches_nothing() {
        let reached = reach(
            &["c/src/lib.rs", "c/src/missing.rs"],
            &[(
                "c/src/lib.rs",
                "mod absent; #[path = \"../../outside.rs\"] mod far;",
            )],
        );
        assert_eq!(reached, set(&["c/src/lib.rs", "c/src/missing.rs"]));
    }

    #[test]
    fn a_manifest_names_its_targets_and_cargo_discovers_the_rest() {
        let rust = set(&[
            "k/src/lib.rs",
            "k/src/main.rs",
            "k/src/bin/tool.rs",
            "k/src/bin/big/main.rs",
            "k/src/bin/big/part.rs",
            "k/examples/demo.rs",
            "k/tests/it.rs",
            "k/tests/common/mod.rs",
            "k/benches/speed.rs",
            "k/build.rs",
            "k/src/runner.rs",
            "k/targets/fuzz.rs",
        ]);
        let manifest = "[package]\nname = \"k\" # a comment\n\n[[bin]]\nname = \"runner\"\npath = \"src/runner.rs\"\n\n[[bin]]\npath = \"targets/fuzz.rs\"\n";
        let roots = target_roots("k", manifest, &rust);
        assert_eq!(
            roots,
            set(&[
                "k/benches/speed.rs",
                "k/build.rs",
                "k/examples/demo.rs",
                "k/src/bin/big/main.rs",
                "k/src/bin/tool.rs",
                "k/src/lib.rs",
                "k/src/main.rs",
                "k/src/runner.rs",
                "k/targets/fuzz.rs",
                "k/tests/it.rs",
            ])
        );
    }

    #[test]
    fn a_manifest_can_turn_discovery_off_and_a_virtual_one_declares_nothing() {
        let rust = set(&["src/lib.rs", "tests/it.rs", "build.rs", "gen/build.rs"]);
        let manifest = "[package]\nautotests = false\nbuild = \"gen/build.rs\"\n";
        assert_eq!(
            target_roots("", manifest, &rust),
            set(&["gen/build.rs", "src/lib.rs"])
        );
        let no_build = "[package]\nautolib = false\nbuild = false\n";
        assert_eq!(target_roots("", no_build, &rust), set(&["tests/it.rs"]));
        assert!(target_roots("", "[workspace]\nmembers = [\"a\"]\n", &rust).is_empty());
    }

    #[test]
    fn discovery_reaches_one_level_and_a_directory_only_through_its_main() {
        assert!(discovered("k/tests/it.rs", "k/tests/"));
        assert!(discovered("k/tests/big/main.rs", "k/tests/"));
        assert!(!discovered("k/tests/common/lock.rs", "k/tests/"));
        assert!(!discovered("k/src/lib.rs", "k/tests/"));
    }

    #[test]
    fn a_path_is_normalized_without_climbing_above_where_it_starts() {
        assert_eq!(normalize("a/./b/../c.rs"), "a/c.rs");
        assert_eq!(normalize("a//b.rs"), "a/b.rs");
        assert_eq!(normalize("../../x.rs"), "../../x.rs");
        assert_eq!(normalize("a/../../x.rs"), "../x.rs");
    }

    /// A scratch repository holding `files`, with git initialized so that its files are listed.
    fn repository(label: &str, files: &[(&str, &str)]) -> Scratch {
        let scratch = Scratch::new(label, files).expect("a scratch directory");
        let initialized = process::git(scratch.path(), &["init", "--quiet"]).expect("git runs");
        assert!(
            initialized.succeeded(),
            "{}",
            initialized.stderr_text().expect("git writes UTF-8")
        );
        scratch
    }

    #[test]
    fn the_universe_is_every_listed_rust_file_and_each_is_compiled_and_parses() {
        let scratch = repository(
            "lints-universe",
            &[
                ("Cargo.toml", "[workspace]\nmembers = [\"k\"]\n"),
                ("k/Cargo.toml", "[package]\nname = \"k\"\n"),
                ("k/src/lib.rs", "mod good; mod broken;"),
                ("k/src/good.rs", "pub fn f() {}"),
                ("k/src/broken.rs", "fn (\n"),
                ("k/src/stray.rs", "fn g() {}"),
                ("docs/sketch.rs", "fn h() {}"),
                ("xtask/tests/lints/k/refused.rs", "#[allow(x)] fn f() {}"),
                ("notes.txt", "not rust"),
            ],
        );
        let universe = read(scratch.path()).expect("the universe is read");
        let paths: Vec<&str> = universe
            .sources
            .iter()
            .map(|source| source.path.as_str())
            .collect();
        assert_eq!(
            paths,
            [
                "docs/sketch.rs",
                "k/src/good.rs",
                "k/src/lib.rs",
                "k/src/stray.rs"
            ]
        );
        let violations = universe.violations.join("\n");
        assert!(
            violations.contains("k/src/broken.rs:1: does not parse"),
            "{violations}"
        );
        assert!(
            violations.contains("k/src/stray.rs: no Cargo target compiles it"),
            "{violations}"
        );
        assert!(
            violations.contains("docs/sketch.rs: no Cargo target compiles it"),
            "{violations}"
        );
        assert_eq!(universe.violations.len(), 3, "{violations}");
    }

    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_is_refused_and_a_listed_file_that_is_gone_is_passed_over() {
        let scratch = repository(
            "lints-symlink",
            &[
                ("k/Cargo.toml", "[package]\nname = \"k\"\n"),
                ("k/src/lib.rs", "mod gone;"),
                ("k/src/gone.rs", ""),
            ],
        );
        std::os::unix::fs::symlink("lib.rs", scratch.path().join("k/src/link.rs")).expect("a link");
        std::os::unix::fs::symlink("../../elsewhere", scratch.path().join("k/src/linked"))
            .expect("a link to a directory");
        let added = process::git(scratch.path(), &["add", "k"]).expect("git runs");
        assert!(
            added.succeeded(),
            "{}",
            added.stderr_text().expect("git writes UTF-8")
        );
        crate::write::remove_file(&scratch.path().join("k/src/gone.rs")).expect("removed");
        let universe = read(scratch.path()).expect("the universe is read");
        assert_eq!(universe.violations.len(), 2, "{:?}", universe.violations);
        assert!(universe.violations[0].starts_with("k/src/link.rs: is a symbolic link"));
        assert!(universe.violations[1].starts_with("k/src/linked: is a symbolic link"));
        assert_eq!(universe.sources.len(), 1);
    }
}
