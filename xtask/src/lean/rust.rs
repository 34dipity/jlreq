// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Rust half of an entry: the function a theorem is about, and the test that holds that function to the model's vectors.
//!
//! A vector test is a file named `lean_vectors.rs`, declared by the module beside it as `#[cfg(test)] #[cfg(jlreq_lean_vectors)] mod lean_vectors;` and in no other way.
//! Lean and mutation recipes set the condition; packaged crates do not because they carry no `proofs/` directory.
//! The test reads each vectors file with `include_str!` of a literal path, which the gate resolves from the test's own directory, so the file it names is the file it compiles in.

use std::collections::BTreeSet;

use syn::visit::{self, Visit};
use syn::{Attribute, ImplItemFn, Item, ItemFn, ItemMod, Macro, Meta, TraitItemFn};

use crate::syntax;

/// The file name a vector test is written in.
pub(super) const TEST_FILE: &str = "lean_vectors.rs";

/// The module that file makes.
const TEST_MODULE: &str = "lean_vectors";

/// The condition only `just lean` sets.
const CFG: &str = "jlreq_lean_vectors";

/// The source directories of the packages `just lean` runs vector tests in, which are the only places one is run.
pub(super) const PACKAGES: [&str; 2] = ["crates/jlreq-core/src/", "crates/jlreq/src/"];

/// Function names outside test and proof modules.
pub(super) fn functions(source: &str) -> syn::Result<BTreeSet<String>> {
    let file = syntax::parse_file(source)?;
    let mut found = Functions::default();
    if !verification(&file.attrs) {
        found.visit_file(&file);
    }
    Ok(found.names)
}

fn verification(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("test") || matches!(condition(attr).as_str(), "test" | "kani" | CFG)
    })
}

/// The names of the functions a walk has passed.
#[derive(Debug, Default)]
struct Functions {
    /// Each name once.
    names: BTreeSet<String>,
}

impl<'ast> Visit<'ast> for Functions {
    fn visit_item_mod(&mut self, module: &'ast ItemMod) {
        if !verification(&module.attrs) {
            visit::visit_item_mod(self, module);
        }
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        if !verification(&item.attrs) {
            visit::visit_item_impl(self, item);
        }
    }

    fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
        if !verification(&item.attrs) {
            visit::visit_item_trait(self, item);
        }
    }

    fn visit_item_fn(&mut self, function: &'ast ItemFn) {
        if verification(&function.attrs) {
            return;
        }
        self.names.insert(function.sig.ident.to_string());
        visit::visit_item_fn(self, function);
    }

    fn visit_impl_item_fn(&mut self, function: &'ast ImplItemFn) {
        if verification(&function.attrs) {
            return;
        }
        self.names.insert(function.sig.ident.to_string());
        visit::visit_impl_item_fn(self, function);
    }

    fn visit_trait_item_fn(&mut self, function: &'ast TraitItemFn) {
        if verification(&function.attrs) {
            return;
        }
        self.names.insert(function.sig.ident.to_string());
        visit::visit_trait_item_fn(self, function);
    }
}

/// The files that may declare the module file at `path`, in the order rustc looks for them, or `None` when `path` is not inside a package's `src/`.
pub(super) fn parents(path: &str) -> Option<Vec<String>> {
    let (package, inside) = path.split_once("/src/")?;
    Some(match inside.rsplit_once('/') {
        None => vec![
            format!("{package}/src/lib.rs"),
            format!("{package}/src/main.rs"),
        ],
        Some((directory, _)) => vec![
            format!("{package}/src/{directory}.rs"),
            format!("{package}/src/{directory}/mod.rs"),
        ],
    })
}

/// A finding when `source`, the file at `parent`, does not declare the vector test beside it the one way it may be declared.
pub(super) fn declaration_finding(parent: &str, source: &str) -> Option<String> {
    let file = match syntax::parse_file(source) {
        Ok(file) => file,
        Err(error) => return Some(format!("{parent}: does not parse: {error}")),
    };
    let declarations: Vec<&ItemMod> = file
        .items
        .iter()
        .filter_map(|item| {
            if let Item::Mod(declared) = item {
                (declared.ident == TEST_MODULE).then_some(declared)
            } else {
                None
            }
        })
        .collect();
    match declarations.as_slice() {
        [declaration] if is_test_declaration(declaration) => None,
        [] => Some(format!(
            "{parent}: declares no `mod {TEST_MODULE};`, so the vector test beside it is compiled by nothing"
        )),
        _ => Some(format!(
            "{parent}: declares `{TEST_MODULE}` otherwise than once as `#[cfg(test)] #[cfg({CFG})] mod {TEST_MODULE};`, the one declaration that runs it under `just lean` and nowhere else"
        )),
    }
}

/// Whether a module item is `#[cfg(test)] #[cfg(jlreq_lean_vectors)] mod lean_vectors;`, documentation aside.
fn is_test_declaration(declaration: &ItemMod) -> bool {
    let conditions: Vec<String> = declaration
        .attrs
        .iter()
        .filter(|attribute| !attribute.path().is_ident("doc"))
        .map(condition)
        .collect();
    declaration.content.is_none()
        && matches!(declaration.vis, syn::Visibility::Inherited)
        && conditions == ["test", CFG]
}

/// What a `#[cfg(…)]` attribute's parentheses hold, or an empty string for any other attribute.
fn condition(attribute: &Attribute) -> String {
    match &attribute.meta {
        Meta::List(list) if attribute.path().is_ident("cfg") => list.tokens.to_string(),
        Meta::List(_) | Meta::Path(_) | Meta::NameValue(_) => String::new(),
    }
}

/// What one vector test compiles in and runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct VectorTest {
    /// The repository path of every file it reads with `include_str!`, resolved from its own directory.
    pub(super) reads: Vec<String>,
    /// Every `include_str!` it makes that the gate cannot resolve to a file of the repository, each with why.
    pub(super) unresolved: Vec<String>,
    /// How many `#[test]` functions it holds at its top.
    pub(super) tests: usize,
}

/// Read the vector test at `path`: the files it includes and the tests it runs.
///
/// # Errors
///
/// When `source` does not parse.
pub(super) fn vector_test(path: &str, source: &str) -> syn::Result<VectorTest> {
    let file = syntax::parse_file(source)?;
    let mut includes = Includes::default();
    includes.visit_file(&file);
    let directory = path.rsplit_once('/').map_or("", |(directory, _)| directory);
    let mut reads = Vec::new();
    for included in &includes.paths {
        match resolved(directory, included) {
            Some(read) => reads.push(read),
            None => includes
                .unresolved
                .push(format!("`{included}` climbs above the repository")),
        }
    }
    let tests = file
        .items
        .iter()
        .filter(|item| {
            if let Item::Fn(function) = item {
                function
                    .attrs
                    .iter()
                    .any(|attribute| attribute.path().is_ident("test"))
            } else {
                false
            }
        })
        .count();
    Ok(VectorTest {
        reads,
        unresolved: includes.unresolved,
        tests,
    })
}

/// The literal paths of every `include_str!` a walk has passed, and every one whose file is not one literal.
#[derive(Debug, Default)]
struct Includes {
    /// Each path as written, in source order.
    paths: Vec<String>,
    /// Each `include_str!` whose tokens are not one string literal, with why.
    unresolved: Vec<String>,
}

impl<'ast> Visit<'ast> for Includes {
    fn visit_macro(&mut self, called: &'ast Macro) {
        let named = called
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "include_str");
        if named {
            match called.parse_body::<syn::LitStr>() {
                Ok(literal) => self.paths.push(literal.value()),
                Err(error) => self.unresolved.push(format!(
                    "`include_str!({})` names its file by no one string literal: {error}",
                    called.tokens
                )),
            }
        }
        visit::visit_macro(self, called);
    }
}

/// The repository path `included` names when it is read from `directory`, or `None` when it climbs above the repository.
fn resolved(directory: &str, included: &str) -> Option<String> {
    let mut components: Vec<&str> = directory
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    for part in included.split('/') {
        match part {
            "" | "." => {},
            ".." => {
                components.pop()?;
            },
            named => components.push(named),
        }
    }
    Some(components.join("/"))
}

#[cfg(test)]
mod tests {
    use super::{declaration_finding, functions, parents, resolved, vector_test};

    #[test]
    fn every_kind_of_function_is_found_by_its_name() {
        let names = functions(
            "fn free() {}\nstruct S;\nimpl S { fn method(&self) {} }\ntrait T { fn required(); fn provided() {} }\nmod inner { pub(super) fn nested() { fn local() {} } }\nconst NOT: fn() = free;\n",
        )
        .expect("the source parses");
        assert_eq!(
            names.into_iter().collect::<Vec<_>>(),
            ["free", "local", "method", "nested", "provided", "required"]
        );
        assert!(
            functions("fn (").is_err(),
            "what does not parse is an error"
        );
    }

    #[test]
    fn a_module_file_is_declared_by_the_file_above_it() {
        assert_eq!(
            parents("crates/a/src/pipeline/ruby/lean_vectors.rs"),
            Some(vec![
                "crates/a/src/pipeline/ruby.rs".to_owned(),
                "crates/a/src/pipeline/ruby/mod.rs".to_owned(),
            ])
        );
        assert_eq!(
            parents("crates/a/src/lean_vectors.rs"),
            Some(vec![
                "crates/a/src/lib.rs".to_owned(),
                "crates/a/src/main.rs".to_owned(),
            ])
        );
        assert_eq!(parents("proofs/lean_vectors.rs"), None);
    }

    #[test]
    fn a_vector_test_is_declared_under_both_conditions_as_two_attributes() {
        let accepted = "use a::b;\n/// Doc.\n#[cfg(test)]\n#[cfg(jlreq_lean_vectors)]\nmod lean_vectors;\nfn f() {}\n";
        assert_eq!(declaration_finding("p.rs", accepted), None);
        for (source, expected) in [
            ("fn f() {}\n", "declares no `mod lean_vectors;`"),
            (
                "#[cfg(all(test, jlreq_lean_vectors))]\nmod lean_vectors;\n",
                "otherwise than once",
            ),
            (
                "#[cfg(jlreq_lean_vectors)]\n#[cfg(test)]\nmod lean_vectors;\n",
                "otherwise than once",
            ),
            (
                "#[cfg(test)]\n#[cfg(jlreq_lean_vectors)]\npub mod lean_vectors;\n",
                "otherwise than once",
            ),
            (
                "#[cfg(test)]\n#[cfg(jlreq_lean_vectors)]\nmod lean_vectors {}\n",
                "otherwise than once",
            ),
            (
                "#[cfg(test)]\n#[cfg(jlreq_lean_vectors)]\n#[path = \"x.rs\"]\nmod lean_vectors;\n",
                "otherwise than once",
            ),
            (
                "#[cfg(test)]\n#[cfg(jlreq_lean_vectors)]\nmod lean_vectors;\n#[cfg(test)]\n#[cfg(jlreq_lean_vectors)]\nmod lean_vectors;\n",
                "otherwise than once",
            ),
            ("mod (", "does not parse"),
        ] {
            let finding = declaration_finding("p.rs", source).unwrap_or_default();
            assert!(finding.contains(expected), "{source}: {finding}");
        }
    }

    #[test]
    fn a_vector_test_reads_the_files_it_includes_from_its_own_directory() {
        let source = "const A: &str = include_str!(\"../../../../proofs/lean/vectors/a.tsv\");\nconst B: &str = core::include_str!(\"./b.tsv\");\n#[test]\nfn one() { let c = include_bytes!(\"c.bin\"); }\n#[test]\nfn two() {}\nfn helper() {}\n";
        let read = vector_test("crates/x/src/m/lean_vectors.rs", source).expect("the test reads");
        assert_eq!(
            read.reads,
            ["proofs/lean/vectors/a.tsv", "crates/x/src/m/b.tsv"]
        );
        assert_eq!(read.tests, 2);
        assert!(read.unresolved.is_empty(), "{:?}", read.unresolved);
        let unresolved = vector_test(
            "a.rs",
            "const A: &str = include_str!(\"../x\");\nconst B: &str = include_str!(concat!(\"x\", \"y\"));\n",
        )
        .expect("the test reads");
        assert!(unresolved.reads.is_empty(), "{unresolved:?}");
        assert_eq!(unresolved.unresolved.len(), 2, "{unresolved:?}");
        for expected in [
            "`../x` climbs above the repository",
            "names its file by no one string literal",
        ] {
            assert!(
                unresolved
                    .unresolved
                    .iter()
                    .any(|why| why.contains(expected)),
                "{expected}: {unresolved:?}"
            );
        }
        assert!(
            vector_test("a.rs", "fn (").is_err(),
            "what does not parse is an error"
        );
        assert_eq!(resolved("", "a/./b"), Some("a/b".to_owned()));
    }
}
