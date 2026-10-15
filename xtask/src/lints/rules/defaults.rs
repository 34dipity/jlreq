// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Defaults and imports: a value or a name that arrives without this file choosing it.
//!
//! This family owns `derived-enum-default`, `default-derive-alias`, `unit-domain-conversion`, `semantic-default`, `foreign-remainder` and `glob-import`, and enforces all six.
//!
//! Every rule reads a file twice.
//! The first reading collects what the file calls things: every import it writes, in a `use` or an `extern crate` item and in one written in a macro's tokens, every item it declares, and every type alias.
//! From those it learns each name `Default`, `From`, `TryFrom`, `Into` and `TryInto` go by in the file, each alias of `()` it declares, and the crate each imported or aliased name is rooted at.
//! The second reading finds the shapes, in the syntax tree and in a macro's tokens, where `syn` sees only tokens and a shape is found by reading them as rustc will once the macro expands.
//! A file's names are one scope: an import or a declaration anywhere in it counts everywhere in it.
//!
//! `glob-import` refuses every `*` in a `use` tree whose last segment is not `prelude`: in a `use` item anywhere, and in a `use` written inside a macro's tokens.
//! It also refuses a rename to `prelude` of anything not already named so, in a `use` or an `extern crate`, because `use crate::shapes as prelude;` followed by `use prelude::*;` would pass a glob of any module as a prelude's.
//! A segment written as a raw identifier is read without its `r#`, as rustc reads it.
//!
//! `derived-enum-default` refuses an enum that derives `Default` or marks a variant `#[default]`, a derive or a marker a `cfg_attr` applies included, and reports it once, at the enum's name.
//! `default-derive-alias` refuses a rename of `Default`, or of a rename of it, to any name but `Default` and `_`.
//! `unit-domain-conversion` refuses an implementation of `From<()>` or `TryFrom<()>`, one of `Into` or `TryInto` for `()`, and a type alias of `()`, which would let another file write either under a name no rule reads as `()`.
//! An associated type that is `()` is not an alias, and is not refused.
//! `semantic-default` refuses every hand-written `impl Default` except the ones [`CONFIGURATION_DEFAULTS`] lists by file and type.
//! A derived `Default` on a struct is not refused: it is its fields' defaults, and an enum's is `derived-enum-default`'s.
//!
//! `foreign-remainder` refuses a struct literal whose remainder is a call of a `default` function, such as `..Default::default()` or `..Options::default()`, when another crate declares the struct.
//! It does when the struct's path begins at `::`, at a crate name, or at a name imported from one, and it does not when the path begins at `crate`, `self`, `super` or `Self`, at an item this file declares, or at a single name nothing imports, which this crate declares.
//! A struct a macro's metavariable names, or a qualified path such as `<T as Trait>::Output`, is refused as well, because which crate declares it is known only once the macro expands or the path resolves.
//! Code that measures a crate rather than being it is not held to it: a file under a `tests`, `benches`, `examples` or `fuzz` directory, and what is under `#[test]` or a `cfg` that requires `test`, when that attribute is on a module, a function, an `impl`, a trait, a constant or a static, an associated function or constant, a `let`, a macro, a block, a call, a method call or a struct literal.
//! Such an attribute on any other expression, or one written in a macro's tokens, is not read, so the code under it is held as shipping code.
//!
//! The rules read names, not what they resolve to.
//! An item declared under the name `prelude` is taken at its word, whether it is a module or an enum whose variants a glob would import; such an enum needs a `non_camel_case_types` expectation a reviewer reads, and a module named `prelude` that imports a glob of another is itself refused.
//! A rename of `Default` or an alias of `()` written in another file is not followed there; the rename or the alias is refused in the file that writes it.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use proc_macro2::{Delimiter, Group, Span, TokenStream, TokenTree};
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::visit::Visit;

use super::Check;
use crate::lints::{Finding, Kind, Source, Tree, path_text};

const EXTERN_CRATE_ALIAS_TOKENS: usize = 4;
const DERIVE_ATTRIBUTE_TOKEN_WINDOW: usize = 2;
const OUTER_ATTRIBUTE_TOKENS: usize = 2;

/// The one module a glob may import from.
const PRELUDE: &str = "prelude";

/// The hand-written `Default` implementations `semantic-default` accepts, each as the file it is written in and the type it is for.
///
/// Each is a value a caller configures, and its default is a stated configuration rather than a conclusion a layout reaches: the JLReq 2020 style, the composition and resource limits, a trace and a document trace recording their default categories, and an empty layout engine.
/// ADR 0026, the facade's defaults, decides behaviors rather than implementations of `Default`, a furiwake's synthesized splits and a family read from the font, and names no type as a default, so it adds none here; a type it mentions in passing, such as `SpanStyle`, is held like any other.
/// A test holds each entry to the tree, where it is a hand-written `impl Default`, and holds the list to ADR 0026 one way: a type listed here beyond these six is one the ADR names in a sentence about a default.
const CONFIGURATION_DEFAULTS: [(&str, &str); 6] = [
    ("crates/jlreq-core/src/limits.rs", "CompositionLimits"),
    ("crates/jlreq-core/src/style.rs", "Style"),
    ("crates/jlreq-core/src/trace.rs", "Trace"),
    ("crates/jlreq/src/engine/layout.rs", "LayoutEngine"),
    ("crates/jlreq/src/options.rs", "ResourceLimits"),
    ("crates/jlreq/src/trace.rs", "DocumentTrace"),
];

/// The first segments a path of this crate's own begins at.
const LOCAL_ROOTS: [&str; 4] = ["crate", "self", "super", "Self"];

/// The directories of code that measures a crate rather than being it.
const MEASURING: [&str; 4] = ["tests", "benches", "examples", "fuzz"];

/// The rules of this family.
#[derive(Debug)]
pub(super) struct Rules;

impl Check for Rules {
    const ENFORCED: &'static [Kind] = &[
        Kind::DerivedEnumDefault,
        Kind::DefaultDeriveAlias,
        Kind::UnitDomainConversion,
        Kind::SemanticDefault,
        Kind::ForeignRemainder,
        Kind::GlobImport,
    ];

    fn check(tree: &Tree<'_>) -> io::Result<Vec<Finding>> {
        let mut found = Vec::new();
        for source in tree.sources {
            found.extend(read(source).found);
        }
        Ok(found)
    }
}

/// What this family finds in one file.
#[derive(Debug, Default)]
struct Reading {
    /// Every finding.
    found: Vec<Finding>,
    /// Every hand-written `Default` implementation, allowed or not, as the type it is for.
    defaults: Vec<String>,
}

/// Read `source` for every shape of this family.
fn read(source: &Source) -> Reading {
    let mut imports = Imports::default();
    imports.visit_file(&source.syntax);
    let names = Names::of(&source.syntax, &imports.found);
    let mut reading = Reading::default();
    for import in &imports.found {
        import.check(source, &names, &mut reading.found);
    }
    let mut shapes = Shapes {
        source,
        names: &names,
        measuring: measures(&source.path),
        reading: &mut reading,
    };
    shapes.visit_file(&source.syntax);
    reading
}

/// Whether the file at `path` measures a crate rather than being it: it lies under a directory of tests, benchmarks, examples or fuzz targets.
fn measures(path: &str) -> bool {
    path.split('/')
        .rev()
        .skip(1)
        .any(|directory| MEASURING.contains(&directory))
}

/// One thing a `use` or an `extern crate` does, wherever it is written.
#[derive(Debug)]
enum Import {
    /// A `*`, after the segments `path`.
    Glob {
        /// Where the `*` is.
        span: Span,
        /// The segments before it.
        path: Vec<String>,
    },
    /// A name brought into scope.
    Name(Named),
}

/// A name an import brings into scope.
#[derive(Debug)]
struct Named {
    /// Where the name is written: the new name, when the import renames.
    span: Span,
    /// The first segment of the path it is imported from, which says the crate it is rooted at.
    root: String,
    /// The name of what is imported.
    original: String,
    /// The name it is known by here.
    local: String,
    /// The import as written, when it renames what it imports.
    renamed: Option<String>,
}

impl Import {
    /// Record what `glob-import` and `default-derive-alias` refuse of this import.
    fn check(&self, source: &Source, names: &Names, found: &mut Vec<Finding>) {
        match self {
            Self::Glob { span, path } => {
                if path.last().is_some_and(|last| last == PRELUDE) {
                    return;
                }
                let mut written = path.clone();
                written.push(String::from("*"));
                found.push(Finding::at(
                    source,
                    *span,
                    Kind::GlobImport,
                    format!("`use {}`", written.join("::")),
                ));
            },
            Self::Name(imported) => {
                let Some(written) = &imported.renamed else {
                    return;
                };
                if imported.local == PRELUDE && imported.original != PRELUDE {
                    found.push(Finding::at(
                        source,
                        imported.span,
                        Kind::GlobImport,
                        format!(
                            "`{written}`: a rename to `prelude` would let a glob of it pass as a \
                             prelude's"
                        ),
                    ));
                }
                let kept = imported.local == "Default" || imported.local == "_";
                if names.defaults.contains(&imported.original) && !kept {
                    found.push(Finding::at(
                        source,
                        imported.span,
                        Kind::DefaultDeriveAlias,
                        format!("`{written}`"),
                    ));
                }
            },
        }
    }
}

/// Every import of one file, in the order it is written.
#[derive(Debug, Default)]
struct Imports {
    /// Each one found.
    found: Vec<Import>,
}

impl Imports {
    /// Record a name imported as `name` below the segments `path` at `span`, and renamed to `to` if it is renamed.
    fn name(&mut self, named_at: (Span, &str), path: &[String], to: Option<String>) {
        let (span, name) = named_at;
        let original = named(path, name);
        let root = path.first().cloned().unwrap_or_else(|| name.to_owned());
        let renamed = to.as_ref().map(|to| {
            let mut written = path.to_vec();
            written.push(name.to_owned());
            format!("use {} as {to}", written.join("::"))
        });
        self.found.push(Import::Name(Named {
            span,
            root,
            local: to.unwrap_or_else(|| original.clone()),
            original,
            renamed,
        }));
    }

    /// Record `extern crate name`, renamed to `to` if it is renamed.
    fn extern_crate(&mut self, span: Span, name: String, to: Option<String>) {
        let renamed = to.as_ref().map(|to| format!("extern crate {name} as {to}"));
        self.found.push(Import::Name(Named {
            span,
            root: name.clone(),
            local: to.unwrap_or_else(|| name.clone()),
            original: name,
            renamed,
        }));
    }

    /// Record every import of a parsed `use` tree, below the segments `path`.
    fn tree(&mut self, tree: &syn::UseTree, path: &mut Vec<String>) {
        match tree {
            syn::UseTree::Path(step) => {
                path.push(step.ident.unraw().to_string());
                self.tree(&step.tree, path);
                path.pop();
            },
            syn::UseTree::Glob(glob) => {
                let [span] = glob.star_token.spans;
                self.found.push(Import::Glob {
                    span,
                    path: path.clone(),
                });
            },
            syn::UseTree::Group(group) => {
                for item in &group.items {
                    self.tree(item, path);
                }
            },
            syn::UseTree::Rename(renamed) => {
                let name = renamed.ident.unraw().to_string();
                let to = renamed.rename.unraw().to_string();
                self.name((renamed.rename.span(), &name), path, Some(to));
            },
            syn::UseTree::Name(leaf) => {
                let name = leaf.ident.unraw().to_string();
                self.name((leaf.ident.span(), &name), path, None);
            },
        }
    }

    /// Record every import written in `tokens`, a stream `syn` left unparsed.
    ///
    /// A `use` there is the keyword followed by a path, a `$` or a braced group, and runs to the next `;`.
    fn tokens(&mut self, tokens: &TokenStream) {
        let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
        let mut index = 0_usize;
        while let Some(tree) = trees.get(index) {
            index = index.saturating_add(1);
            match tree {
                TokenTree::Ident(keyword)
                    if keyword == "use" && starts_a_path(trees.get(index)) =>
                {
                    let end = trees
                        .iter()
                        .skip(index)
                        .position(|token| punct(Some(token), ';'))
                        .map_or(trees.len(), |length| index.saturating_add(length));
                    self.use_tokens(trees.get(index..end).unwrap_or_default(), &[]);
                    index = end;
                },
                TokenTree::Ident(keyword) if keyword == "extern" => {
                    let rest = trees.get(index..index.saturating_add(EXTERN_CRATE_ALIAS_TOKENS));
                    if let Some(
                        [
                            TokenTree::Ident(krate),
                            TokenTree::Ident(name),
                            TokenTree::Ident(word),
                            TokenTree::Ident(to),
                        ],
                    ) = rest
                    {
                        if krate == "crate" && word == "as" {
                            let (name, renamed) =
                                (name.unraw().to_string(), to.unraw().to_string());
                            self.extern_crate(to.span(), name, Some(renamed));
                        }
                    }
                },
                TokenTree::Group(group) => self.tokens(&group.stream()),
                TokenTree::Ident(_) | TokenTree::Punct(_) | TokenTree::Literal(_) => {},
            }
        }
    }

    /// Record every glob and every rename in the tokens of one `use` tree, below the segments `prefix`.
    ///
    /// A `*` is a glob where a path segment could begin: first in the tree or in a braced group, after `::`, or after a `,`.
    /// Anywhere else it is something else, such as the repetition of `$(…)*`.
    fn use_tokens(&mut self, trees: &[TokenTree], prefix: &[String]) {
        let mut path = prefix.to_vec();
        let mut at_segment = true;
        let mut renaming = false;
        for tree in trees {
            match tree {
                TokenTree::Punct(punct) if punct.as_char() == '*' => {
                    if at_segment {
                        self.found.push(Import::Glob {
                            span: punct.span(),
                            path: path.clone(),
                        });
                    }
                    at_segment = false;
                },
                TokenTree::Punct(punct) if punct.as_char() == ',' => {
                    path = prefix.to_vec();
                    at_segment = true;
                    renaming = false;
                },
                TokenTree::Punct(punct) => at_segment = punct.as_char() == ':',
                TokenTree::Ident(keyword) if keyword == "as" => {
                    renaming = true;
                    at_segment = false;
                },
                TokenTree::Ident(ident) if renaming => {
                    let to = ident.unraw().to_string();
                    let (name, above) = path
                        .split_last()
                        .map_or((String::new(), &[][..]), |(last, above)| {
                            (last.clone(), above)
                        });
                    self.name((ident.span(), &name), above, Some(to));
                    renaming = false;
                    at_segment = false;
                },
                TokenTree::Ident(ident) => {
                    path.push(ident.unraw().to_string());
                    at_segment = false;
                },
                TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => {
                    let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                    self.use_tokens(&inner, &path);
                    at_segment = false;
                },
                TokenTree::Group(_) | TokenTree::Literal(_) => at_segment = false,
            }
        }
    }
}

impl Visit<'_> for Imports {
    fn visit_item_use(&mut self, item: &syn::ItemUse) {
        let mut path = Vec::new();
        if item.leading_colon.is_some() {
            path.push(String::new());
        }
        self.tree(&item.tree, &mut path);
        syn::visit::visit_item_use(self, item);
    }

    fn visit_item_extern_crate(&mut self, item: &syn::ItemExternCrate) {
        let name = item.ident.unraw().to_string();
        match &item.rename {
            Some((_, to)) => self.extern_crate(to.span(), name, Some(to.unraw().to_string())),
            None => self.extern_crate(item.ident.span(), name, None),
        }
        syn::visit::visit_item_extern_crate(self, item);
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        self.tokens(&invocation.tokens);
        syn::visit::visit_macro(self, invocation);
    }
}

/// The name of what the segment `name` below the segments `path` imports: the segment itself, or for `self` the one above it.
fn named(path: &[String], name: &str) -> String {
    if name == "self" {
        path.last().cloned().unwrap_or_default()
    } else {
        name.to_owned()
    }
}

/// Whether `next`, the token after a `use`, can begin the path of an import rather than a `use<…>` bound.
fn starts_a_path(next: Option<&TokenTree>) -> bool {
    match next {
        Some(TokenTree::Ident(_)) => true,
        Some(TokenTree::Punct(punct)) => matches!(punct.as_char(), ':' | '$'),
        Some(TokenTree::Group(group)) => group.delimiter() == Delimiter::Brace,
        Some(TokenTree::Literal(_)) | None => false,
    }
}

/// Every item a file declares by name, and every type alias it declares.
#[derive(Debug, Default)]
struct Declarations<'ast> {
    /// The name of every module, struct, enum, union and trait.
    declared: BTreeSet<String>,
    /// Every type alias, as its name and the type it stands for.
    aliases: Vec<(String, &'ast syn::Type)>,
}

impl<'ast> Visit<'ast> for Declarations<'ast> {
    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        self.declared.insert(item.ident.unraw().to_string());
        syn::visit::visit_item_mod(self, item);
    }

    fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
        self.declared.insert(item.ident.unraw().to_string());
        syn::visit::visit_item_struct(self, item);
    }

    fn visit_item_enum(&mut self, item: &'ast syn::ItemEnum) {
        self.declared.insert(item.ident.unraw().to_string());
        syn::visit::visit_item_enum(self, item);
    }

    fn visit_item_union(&mut self, item: &'ast syn::ItemUnion) {
        self.declared.insert(item.ident.unraw().to_string());
        syn::visit::visit_item_union(self, item);
    }

    fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
        self.declared.insert(item.ident.unraw().to_string());
        syn::visit::visit_item_trait(self, item);
    }

    fn visit_item_type(&mut self, item: &'ast syn::ItemType) {
        self.aliases
            .push((item.ident.unraw().to_string(), &item.ty));
        syn::visit::visit_item_type(self, item);
    }
}

/// What one file calls things.
#[derive(Debug)]
struct Names {
    /// Every name `Default` goes by: its own and each rename of it.
    defaults: BTreeSet<String>,
    /// Every name `From` and `TryFrom` go by, the conversions whose argument is what is converted.
    from_traits: BTreeSet<String>,
    /// Every name `Into` and `TryInto` go by, the conversions whose argument is what is converted to.
    into_traits: BTreeSet<String>,
    /// Every type alias of `()` the file declares.
    units: BTreeSet<String>,
    /// What each imported or aliased name is rooted at: the first segment of the path it was imported or aliased from.
    roots: BTreeMap<String, String>,
    /// Every module, struct, enum, union and trait the file declares.
    declared: BTreeSet<String>,
}

impl Names {
    /// Read what `file`, whose imports are `imports`, calls things.
    fn of(file: &syn::File, imports: &[Import]) -> Self {
        let mut declarations = Declarations::default();
        declarations.visit_file(file);
        let mut names = Self {
            defaults: words(&["Default"]),
            from_traits: words(&["From", "TryFrom"]),
            into_traits: words(&["Into", "TryInto"]),
            units: BTreeSet::new(),
            roots: BTreeMap::new(),
            declared: declarations.declared,
        };
        let renames: Vec<&Named> = imports
            .iter()
            .filter_map(|import| match import {
                Import::Name(imported) if imported.local != "_" => Some(imported),
                Import::Name(_) | Import::Glob { .. } => None,
            })
            .collect();
        for imported in &renames {
            names
                .roots
                .insert(imported.local.clone(), imported.root.clone());
        }
        for (name, held) in &declarations.aliases {
            if let Some(root) = root_of(held) {
                names.roots.entry(name.clone()).or_insert(root);
            }
        }
        loop {
            let mut changed = false;
            for imported in &renames {
                for set in [
                    &mut names.defaults,
                    &mut names.from_traits,
                    &mut names.into_traits,
                ] {
                    if set.contains(&imported.original) {
                        changed |= set.insert(imported.local.clone());
                    }
                }
            }
            for (name, held) in &declarations.aliases {
                if names.unit(held) {
                    changed |= names.units.insert(name.clone());
                }
            }
            if !changed {
                return names;
            }
        }
    }

    /// Whether `held` is `()`: written so, in parentheses, or as an alias of it this file declares.
    fn unit(&self, held: &syn::Type) -> bool {
        if let syn::Type::Tuple(tuple) = held {
            return tuple.elems.is_empty();
        }
        if let syn::Type::Paren(inner) = held {
            return self.unit(&inner.elem);
        }
        let syn::Type::Path(path) = held else {
            return false;
        };
        path.qself.is_none()
            && path
                .path
                .segments
                .last()
                .is_some_and(|segment| self.units.contains(&segment.ident.unraw().to_string()))
    }

    /// Whether `tokens`, the tokens of a type in a macro, are `()`: written so, in parentheses, or as an alias of it this file declares.
    fn unit_tokens(&self, tokens: &[TokenTree]) -> bool {
        match tokens {
            [TokenTree::Group(group)] if group.delimiter() == Delimiter::Parenthesis => {
                let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                inner.is_empty() || self.unit_tokens(&inner)
            },
            [TokenTree::Ident(ident)] => self.units.contains(&ident.unraw().to_string()),
            _ => false,
        }
    }

    /// The name `name` is rooted at, following imports and aliases of imports as far as the file declares them.
    fn origin<'a>(&'a self, name: &'a str) -> &'a str {
        let mut current = name;
        for _ in 0..self.roots.len() {
            match self.roots.get(current) {
                Some(root) if root != current => current = root,
                Some(_) | None => break,
            }
        }
        current
    }

    /// Whether a path beginning at the segment `first` names an item another crate declares, where `qualified` is whether more segments follow.
    fn foreign(&self, first: &str, qualified: bool) -> bool {
        let origin = self.origin(first);
        if origin.is_empty() {
            return true;
        }
        if LOCAL_ROOTS.contains(&origin) || self.declared.contains(origin) {
            return false;
        }
        qualified || self.roots.contains_key(first)
    }
}

/// The words `list` holds, as a set.
fn words(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|word| (*word).to_owned()).collect()
}

/// The first segment of the path `held` names, or `None` when it is not a path; a path written from `::` begins at the empty segment.
fn root_of(held: &syn::Type) -> Option<String> {
    let syn::Type::Path(path) = held else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    if path.path.leading_colon.is_some() {
        return Some(String::new());
    }
    path.path
        .segments
        .first()
        .map(|segment| segment.ident.unraw().to_string())
}

/// The shapes of one file, read with the names it uses.
struct Shapes<'a> {
    /// The file.
    source: &'a Source,
    /// What it calls things.
    names: &'a Names,
    /// Whether the code being read measures a crate rather than being it.
    measuring: bool,
    /// What is found.
    reading: &'a mut Reading,
}

impl Shapes<'_> {
    /// Record a finding of `kind` at `span`.
    fn note(&mut self, span: Span, kind: Kind, message: String) {
        self.reading
            .found
            .push(Finding::at(self.source, span, kind, message));
    }

    /// Record a hand-written `Default` implementation for the type `named`, written at `span`, refusing it unless it is a configuration default.
    fn default_implementation(&mut self, span: Span, named: String) {
        let allowed = CONFIGURATION_DEFAULTS
            .iter()
            .any(|(file, name)| *file == self.source.path && *name == named);
        if !allowed {
            self.note(
                span,
                Kind::SemanticDefault,
                format!("`impl Default for {named}`"),
            );
        }
        self.reading.defaults.push(named);
    }

    /// Read `children` with `attributes` in force, as code that measures a crate if they say so.
    fn within(&mut self, attributes: &[syn::Attribute], children: impl FnOnce(&mut Self)) {
        let outer = self.measuring;
        self.measuring = outer || attributes.iter().any(requires_test);
        children(self);
        self.measuring = outer;
    }

    /// Read `tokens`, a stream `syn` left unparsed, for the shapes of this family written in it.
    ///
    /// `associated` is whether the stream is the body of an `impl` of a trait or of a trait, where a `type` declares an associated type rather than an alias.
    fn tokens(&mut self, tokens: &TokenStream, associated: bool) {
        let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
        let mut derived = false;
        let mut body_associated = false;
        for (index, tree) in trees.iter().enumerate() {
            let rest = trees.get(index..).unwrap_or_default();
            match tree {
                TokenTree::Punct(punct) if punct.as_char() == '#' => {
                    derived |= attribute_tokens(rest)
                        .is_some_and(|meta| derives_tokens(&meta, &self.names.defaults));
                },
                TokenTree::Punct(punct) if punct.as_char() == ';' => derived = false,
                TokenTree::Ident(word) if word == "enum" => {
                    self.enum_tokens(rest, derived);
                    derived = false;
                },
                TokenTree::Ident(word) if word == "impl" => {
                    body_associated = self.impl_tokens(rest);
                },
                TokenTree::Ident(word) if word == "trait" => body_associated = true,
                TokenTree::Ident(word) if word == "type" && !associated => {
                    self.alias_tokens(rest);
                },
                TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => {
                    if !self.measuring {
                        self.remainder_tokens(trees.get(..index).unwrap_or_default(), group);
                    }
                    self.tokens(&group.stream(), body_associated);
                    body_associated = false;
                    derived = false;
                },
                TokenTree::Group(group) => self.tokens(&group.stream(), false),
                TokenTree::Ident(_) | TokenTree::Punct(_) | TokenTree::Literal(_) => {},
            }
        }
    }

    /// Record the enum whose declaration `trees` begins with, at its `enum`, if it derives `Default`, as `derived` says the attributes before it do, or marks a variant `#[default]`.
    fn enum_tokens(&mut self, trees: &[TokenTree], derived: bool) {
        let Some((keyword, rest)) = trees.split_first() else {
            return;
        };
        let (name, span) = name_tokens(rest).unwrap_or_else(|| (String::new(), keyword.span()));
        let body = rest
            .iter()
            .take_while(|tree| !punct(Some(tree), ';'))
            .find_map(|tree| match tree {
                TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => Some(group),
                TokenTree::Group(_)
                | TokenTree::Ident(_)
                | TokenTree::Punct(_)
                | TokenTree::Literal(_) => None,
            });
        let Some(body) = body else {
            return;
        };
        let marked = marker_tokens(&body.stream());
        if let Some(message) = enum_default(&name, derived, marked.as_deref()) {
            self.note(span, Kind::DerivedEnumDefault, message);
        }
    }

    /// Read the header of the `impl` `trees` begins with, and say whether it implements a trait, so its body declares associated items.
    fn impl_tokens(&mut self, trees: &[TokenTree]) -> bool {
        let header: Vec<&TokenTree> = trees
            .iter()
            .skip(1)
            .take_while(|tree| {
                !matches!(tree, TokenTree::Group(group) if group.delimiter() == Delimiter::Brace)
            })
            .collect();
        let Some(split) = header.iter().enumerate().find_map(|(at, tree)| {
            let bound = header
                .get(at..)
                .is_some_and(|rest| punct(rest.get(1).copied(), '<'));
            (ident_is(tree, "for") && !bound).then_some(at)
        }) else {
            return false;
        };
        let (before, after) = header.split_at(split);
        let target: Vec<TokenTree> = after
            .iter()
            .skip(1)
            .take_while(|tree| !ident_is(tree, "where"))
            .map(|tree| (*tree).clone())
            .collect();
        let implemented: Vec<TokenTree> = before.iter().map(|tree| (*tree).clone()).collect();
        let implemented = after_generics(&implemented);
        if punct(implemented.first(), '!') {
            return true;
        }
        let Some((at, trait_name, span)) = trait_tokens(implemented) else {
            return true;
        };
        let arguments = at
            .checked_add(1)
            .and_then(|past_name| implemented.get(past_name..))
            .unwrap_or_default();
        let target_name = type_name_tokens(&target);
        if self.names.defaults.contains(&trait_name) {
            self.default_implementation(span, target_name.clone());
        }
        let unit_argument =
            angle_argument(arguments).is_some_and(|argument| self.names.unit_tokens(argument));
        if self.names.from_traits.contains(&trait_name) && unit_argument {
            let argument = angle_argument(arguments).map(written).unwrap_or_default();
            self.note(
                span,
                Kind::UnitDomainConversion,
                format!("`impl {trait_name}<{argument}> for {target_name}`"),
            );
        }
        if self.names.into_traits.contains(&trait_name) && self.names.unit_tokens(&target) {
            let argument = angle_argument(arguments).map(written).unwrap_or_default();
            self.note(
                span,
                Kind::UnitDomainConversion,
                format!("`impl {trait_name}<{argument}> for {}`", written(&target)),
            );
        }
        true
    }

    /// Record the type alias `trees` begins with if it is an alias of `()`.
    fn alias_tokens(&mut self, trees: &[TokenTree]) {
        let Some((keyword, rest)) = trees.split_first() else {
            return;
        };
        let Some((name, span)) = name_tokens(rest) else {
            return;
        };
        let statement: Vec<TokenTree> = rest
            .iter()
            .take_while(|tree| !punct(Some(tree), ';'))
            .cloned()
            .collect();
        let Some(equals) = statement.iter().position(|tree| punct(Some(tree), '=')) else {
            return;
        };
        let held = equals
            .checked_add(1)
            .and_then(|after| statement.get(after..))
            .unwrap_or_default();
        if self.names.unit_tokens(held) {
            let span = if name.starts_with('$') {
                keyword.span()
            } else {
                span
            };
            self.note(
                span,
                Kind::UnitDomainConversion,
                format!("`type {name} = {}`", written(held)),
            );
        }
    }

    /// Record the struct literal whose braced fields are `group`, after the tokens `before`, if its remainder is a `default` call and another crate may declare it.
    fn remainder_tokens(&mut self, before: &[TokenTree], group: &Group) {
        let inner: Vec<TokenTree> = group.stream().into_iter().collect();
        let Some(call) = remainder_call_tokens(&inner) else {
            return;
        };
        let Some(path) = struct_path_tokens(before) else {
            return;
        };
        let first = path
            .segments
            .first()
            .map(String::as_str)
            .unwrap_or_default();
        let qualified = path.segments.len() > 1;
        let foreign =
            path.leading || first.starts_with('$') || self.names.foreign(first, qualified);
        if foreign {
            let prefix = if path.leading { "::" } else { "" };
            self.note(
                path.span,
                Kind::ForeignRemainder,
                format!("`{prefix}{} {{ ..{call} }}`", path.segments.join("::")),
            );
        }
    }
}

impl Visit<'_> for Shapes<'_> {
    fn visit_item_enum(&mut self, item: &syn::ItemEnum) {
        let derived = item
            .attrs
            .iter()
            .any(|attribute| derives(&attribute.meta, &self.names.defaults));
        let marked = item
            .variants
            .iter()
            .find(|variant| variant.attrs.iter().any(|attribute| marks(&attribute.meta)))
            .map(|variant| variant.ident.unraw().to_string());
        let name = item.ident.unraw().to_string();
        if let Some(message) = enum_default(&name, derived, marked.as_deref()) {
            self.note(item.ident.span(), Kind::DerivedEnumDefault, message);
        }
        syn::visit::visit_item_enum(self, item);
    }

    fn visit_item_impl(&mut self, item: &syn::ItemImpl) {
        if let Some((path, _)) = &item.trait_ {
            if item.modifiers.polarity.is_none() {
                self.implementation(path, &item.self_ty);
            }
        }
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_item_impl(shapes, item);
        });
    }

    fn visit_item_type(&mut self, item: &syn::ItemType) {
        if self.names.unit(&item.ty) {
            let name = item.ident.unraw().to_string();
            self.note(
                item.ident.span(),
                Kind::UnitDomainConversion,
                format!("`type {name} = {}`", type_text(&item.ty)),
            );
        }
        syn::visit::visit_item_type(self, item);
    }

    fn visit_expr_struct(&mut self, literal: &syn::ExprStruct) {
        self.within(&literal.attrs, |shapes| shapes.literal(literal));
    }

    fn visit_item_mod(&mut self, item: &syn::ItemMod) {
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_item_mod(shapes, item);
        });
    }

    fn visit_item_fn(&mut self, item: &syn::ItemFn) {
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_item_fn(shapes, item);
        });
    }

    fn visit_impl_item_fn(&mut self, item: &syn::ImplItemFn) {
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_impl_item_fn(shapes, item);
        });
    }

    fn visit_trait_item_fn(&mut self, item: &syn::TraitItemFn) {
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_trait_item_fn(shapes, item);
        });
    }

    fn visit_item_trait(&mut self, item: &syn::ItemTrait) {
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_item_trait(shapes, item);
        });
    }

    fn visit_item_const(&mut self, item: &syn::ItemConst) {
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_item_const(shapes, item);
        });
    }

    fn visit_impl_item_const(&mut self, item: &syn::ImplItemConst) {
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_impl_item_const(shapes, item);
        });
    }

    fn visit_trait_item_const(&mut self, item: &syn::TraitItemConst) {
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_trait_item_const(shapes, item);
        });
    }

    fn visit_item_static(&mut self, item: &syn::ItemStatic) {
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_item_static(shapes, item);
        });
    }

    fn visit_item_macro(&mut self, item: &syn::ItemMacro) {
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_item_macro(shapes, item);
        });
    }

    fn visit_impl_item_macro(&mut self, item: &syn::ImplItemMacro) {
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_impl_item_macro(shapes, item);
        });
    }

    fn visit_trait_item_macro(&mut self, item: &syn::TraitItemMacro) {
        self.within(&item.attrs, |shapes| {
            syn::visit::visit_trait_item_macro(shapes, item);
        });
    }

    fn visit_local(&mut self, statement: &syn::Local) {
        self.within(&statement.attrs, |shapes| {
            syn::visit::visit_local(shapes, statement);
        });
    }

    fn visit_stmt_macro(&mut self, statement: &syn::StmtMacro) {
        self.within(&statement.attrs, |shapes| {
            syn::visit::visit_stmt_macro(shapes, statement);
        });
    }

    fn visit_expr_block(&mut self, block: &syn::ExprBlock) {
        self.within(&block.attrs, |shapes| {
            syn::visit::visit_expr_block(shapes, block);
        });
    }

    fn visit_expr_call(&mut self, call: &syn::ExprCall) {
        self.within(&call.attrs, |shapes| {
            syn::visit::visit_expr_call(shapes, call);
        });
    }

    fn visit_expr_method_call(&mut self, call: &syn::ExprMethodCall) {
        self.within(&call.attrs, |shapes| {
            syn::visit::visit_expr_method_call(shapes, call);
        });
    }

    fn visit_expr_macro(&mut self, invocation: &syn::ExprMacro) {
        self.within(&invocation.attrs, |shapes| {
            syn::visit::visit_expr_macro(shapes, invocation);
        });
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        self.tokens(&invocation.tokens, false);
        syn::visit::visit_macro(self, invocation);
    }
}

impl Shapes<'_> {
    /// Record the struct literal `literal` if its remainder is a `default` call and another crate may declare it, then read what it holds.
    fn literal(&mut self, literal: &syn::ExprStruct) {
        let call = literal.rest.as_deref().and_then(default_call);
        if let (Some(call), false) = (call, self.measuring) {
            let first = literal.path.segments.first();
            let foreign = literal.qself.is_some()
                || literal.path.leading_colon.is_some()
                || first.is_some_and(|segment| {
                    let qualified = literal.path.segments.len() > 1;
                    self.names
                        .foreign(&segment.ident.unraw().to_string(), qualified)
                });
            if foreign {
                let span = first.map_or_else(Span::call_site, |segment| segment.ident.span());
                let path = path_text(&literal.path);
                self.note(
                    span,
                    Kind::ForeignRemainder,
                    format!("`{path} {{ ..{call} }}`"),
                );
            }
        }
        syn::visit::visit_expr_struct(self, literal);
    }

    /// Record what the implementation of the trait `path` for `target` is refused as, if anything.
    fn implementation(&mut self, path: &syn::Path, target: &syn::Type) {
        let Some(last) = path.segments.last() else {
            return;
        };
        let name = last.ident.unraw().to_string();
        let span = last.ident.span();
        if self.names.defaults.contains(&name) {
            self.default_implementation(span, type_name(target));
        }
        let argument = first_type_argument(last);
        let from_unit = self.names.from_traits.contains(&name)
            && argument.is_some_and(|argument| self.names.unit(argument));
        let into_unit = self.names.into_traits.contains(&name) && self.names.unit(target);
        if from_unit || into_unit {
            let argument = argument.map(type_text).unwrap_or_default();
            self.note(
                span,
                Kind::UnitDomainConversion,
                format!("`impl {name}<{argument}> for {}`", type_text(target)),
            );
        }
    }
}

/// What `derived-enum-default` says of the enum `name`, which derives `Default` if `derived` and marks the variant `marked` `#[default]`, or `None` when it does neither.
fn enum_default(name: &str, derived: bool, marked: Option<&str>) -> Option<String> {
    match (derived, marked) {
        (true, Some(variant)) => Some(format!(
            "`enum {name}` derives `Default` as its variant `{variant}`"
        )),
        (true, None) => Some(format!("`enum {name}` derives `Default`")),
        (false, Some(variant)) => Some(format!(
            "`enum {name}` marks its variant `{variant}` `#[default]`"
        )),
        (false, None) => None,
    }
}

/// Whether the attribute `meta` derives `Default` under one of the names `defaults`, directly or through a `cfg_attr`.
fn derives(meta: &syn::Meta, defaults: &BTreeSet<String>) -> bool {
    let syn::Meta::List(list) = meta else {
        return false;
    };
    if spelled(&list.path, "derive") {
        return match list.parse_args_with(Punctuated::<syn::Path, syn::Token![,]>::parse_terminated)
        {
            Ok(paths) => paths.iter().any(|path| {
                path.segments
                    .last()
                    .is_some_and(|segment| defaults.contains(&segment.ident.unraw().to_string()))
            }),
            Err(_) => lists_default(&list.tokens, defaults),
        };
    }
    if !spelled(&list.path, "cfg_attr") {
        return false;
    }
    match list.parse_args_with(Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated) {
        Ok(arguments) => arguments
            .iter()
            .skip(1)
            .any(|argument| derives(argument, defaults)),
        Err(_) => {
            let tokens: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
            derives_tokens(&tokens, defaults)
        },
    }
}

/// Whether the attribute `meta` marks a variant `#[default]`, directly or through a `cfg_attr`.
fn marks(meta: &syn::Meta) -> bool {
    if spelled(meta.path(), "default") {
        return true;
    }
    let syn::Meta::List(list) = meta else {
        return false;
    };
    spelled(&list.path, "cfg_attr")
        && list
            .parse_args_with(Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated)
            .is_ok_and(|arguments| arguments.iter().skip(1).any(marks))
}

/// Whether `attribute` puts what it is on under `#[test]` or a `cfg` that requires `test`.
fn requires_test(attribute: &syn::Attribute) -> bool {
    let path = attribute.path();
    spelled(path, "test")
        || (spelled(path, "cfg")
            && attribute
                .parse_args::<syn::Meta>()
                .is_ok_and(|predicate| predicate_requires_test(&predicate)))
}

/// Whether the `cfg` predicate `predicate` holds only in a test build: it is `test`, or an `all` of which one is.
fn predicate_requires_test(predicate: &syn::Meta) -> bool {
    match predicate {
        syn::Meta::Path(path) => spelled(path, "test"),
        syn::Meta::List(list) => {
            spelled(&list.path, "all")
                && list
                    .parse_args_with(Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated)
                    .is_ok_and(|all| all.iter().any(predicate_requires_test))
        },
        syn::Meta::NameValue(_) => false,
    }
}

/// Whether `path` is the single identifier `name`, written plainly or as the raw identifier `r#name`.
fn spelled(path: &syn::Path, name: &str) -> bool {
    path.get_ident().is_some_and(|ident| ident.unraw() == name)
}

/// The name of the type `target`: the last segment of its path, or how it is written when it is not a path.
fn type_name(target: &syn::Type) -> String {
    if let syn::Type::Paren(inner) = target {
        return type_name(&inner.elem);
    }
    let syn::Type::Path(path) = target else {
        return type_text(target);
    };
    path.path
        .segments
        .last()
        .map(|segment| segment.ident.unraw().to_string())
        .unwrap_or_default()
}

/// The type `held` as a message writes it: a path's segments without their arguments, `()`, or `_` for anything else.
fn type_text(held: &syn::Type) -> String {
    if let syn::Type::Paren(inner) = held {
        return format!("({})", type_text(&inner.elem));
    }
    if let syn::Type::Path(path) = held {
        if path.qself.is_none() {
            return path_text(&path.path);
        }
    }
    if let syn::Type::Tuple(tuple) = held {
        if tuple.elems.is_empty() {
            return String::from("()");
        }
    }
    String::from("_")
}

/// The first type among the angle-bracketed arguments of `segment`, if it has one.
fn first_type_argument(segment: &syn::PathSegment) -> Option<&syn::Type> {
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    arguments.args.iter().find_map(|argument| {
        if let syn::GenericArgument::Type(held) = argument {
            Some(held)
        } else {
            None
        }
    })
}

/// The function a struct literal's remainder `rest` calls, as written, if it is a call with no arguments of a function named `default`.
fn default_call(rest: &syn::Expr) -> Option<String> {
    if let syn::Expr::Paren(inner) = rest {
        return default_call(&inner.expr);
    }
    let syn::Expr::Call(call) = rest else {
        return None;
    };
    let syn::Expr::Path(function) = call.func.as_ref() else {
        return None;
    };
    let last = function.path.segments.last()?;
    if !call.args.is_empty() || last.ident.unraw() != "default" {
        return None;
    }
    let path = path_text(&function.path);
    Some(match &function.qself {
        None => format!("{path}()"),
        Some(qself) => {
            let written = type_text(&qself.ty);
            let segments: Vec<String> = function
                .path
                .segments
                .iter()
                .map(|segment| segment.ident.unraw().to_string())
                .collect();
            let (as_trait, after) = segments.split_at(qself.position.min(segments.len()));
            if as_trait.is_empty() {
                format!("<{written}>::{}()", after.join("::"))
            } else {
                format!(
                    "<{written} as {}>::{}()",
                    as_trait.join("::"),
                    after.join("::")
                )
            }
        },
    })
}

/// Whether `tree` is the identifier `word`.
fn ident_is(tree: &TokenTree, word: &str) -> bool {
    matches!(tree, TokenTree::Ident(ident) if ident.unraw() == word)
}

/// Whether `tree` is the punctuation `character`.
fn punct(tree: Option<&TokenTree>, character: char) -> bool {
    matches!(tree, Some(TokenTree::Punct(found)) if found.as_char() == character)
}

/// The name `trees` begins with and where it is written: an identifier, or a metavariable written `$name`.
fn name_tokens(trees: &[TokenTree]) -> Option<(String, Span)> {
    match trees {
        [TokenTree::Ident(ident), ..] => Some((ident.unraw().to_string(), ident.span())),
        [TokenTree::Punct(dollar), TokenTree::Ident(ident), ..] if dollar.as_char() == '$' => {
            Some((format!("${}", ident.unraw()), ident.span()))
        },
        _ => None,
    }
}

/// The tokens of the attribute `trees` begins with, `#[…]` or `#![…]`, if it begins with one.
fn attribute_tokens(trees: &[TokenTree]) -> Option<Vec<TokenTree>> {
    let group = match trees {
        [_, TokenTree::Group(group), ..] => group,
        [_, bang, TokenTree::Group(group), ..] if punct(Some(bang), '!') => group,
        _ => return None,
    };
    (group.delimiter() == Delimiter::Bracket).then(|| group.stream().into_iter().collect())
}

/// Whether the tokens of an attribute derive `Default` under one of the names `defaults`: a `derive(…)` listing one, anywhere among them.
fn derives_tokens(tokens: &[TokenTree], defaults: &BTreeSet<String>) -> bool {
    tokens
        .windows(DERIVE_ATTRIBUTE_TOKEN_WINDOW)
        .any(|pair| match pair {
            [TokenTree::Ident(derive), TokenTree::Group(list)] if derive.unraw() == "derive" => {
                lists_default(&list.stream(), defaults)
            },
            _ => false,
        })
        || tokens.iter().any(|token| match token {
            TokenTree::Group(group) => {
                let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                derives_tokens(&inner, defaults)
            },
            TokenTree::Ident(_) | TokenTree::Punct(_) | TokenTree::Literal(_) => false,
        })
}

/// Whether the arguments `tokens` of a `derive` name `Default` under one of the names `defaults`.
fn lists_default(tokens: &TokenStream, defaults: &BTreeSet<String>) -> bool {
    tokens.clone().into_iter().any(|token| {
        matches!(&token, TokenTree::Ident(name) if defaults.contains(&name.unraw().to_string()))
    })
}

/// The variant an enum's body `tokens` marks `#[default]`, if one is marked, however deeply the marker sits in a macro's repetitions.
fn marker_tokens(tokens: &TokenStream) -> Option<String> {
    let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
    for (index, tree) in trees.iter().enumerate() {
        let rest = trees.get(index..).unwrap_or_default();
        if punct(Some(tree), '#') {
            let marked = attribute_tokens(rest).is_some_and(|attribute| {
                syn::parse2::<syn::Meta>(attribute.into_iter().collect())
                    .is_ok_and(|meta| marks(&meta))
            });
            if marked {
                let variant =
                    rest.iter()
                        .skip(OUTER_ATTRIBUTE_TOKENS)
                        .find_map(|token| match token {
                            TokenTree::Ident(ident) => Some(ident.unraw().to_string()),
                            TokenTree::Group(_) | TokenTree::Punct(_) | TokenTree::Literal(_) => {
                                None
                            },
                        });
                return Some(variant.unwrap_or_default());
            }
        }
        if let TokenTree::Group(group) = tree {
            if let Some(variant) = marker_tokens(&group.stream()) {
                return Some(variant);
            }
        }
    }
    None
}

/// `trees` after the generic parameters it begins with, or all of it when it begins with none.
///
/// A `>` that ends a `->` does not close a parameter list.
fn after_generics(trees: &[TokenTree]) -> &[TokenTree] {
    if !punct(trees.first(), '<') {
        return trees;
    }
    let mut depth = 0_usize;
    let mut previous: Option<&TokenTree> = None;
    for (index, tree) in trees.iter().enumerate() {
        if punct(Some(tree), '<') {
            let Some(deeper) = depth.checked_add(1) else {
                return &[];
            };
            depth = deeper;
        } else if punct(Some(tree), '>') && !punct(previous, '-') {
            match depth.checked_sub(1) {
                Some(0) | None => {
                    return index
                        .checked_add(1)
                        .and_then(|after| trees.get(after..))
                        .unwrap_or_default();
                },
                Some(outer) => depth = outer,
            }
        }
        previous = Some(tree);
    }
    &[]
}

/// The trait the tokens `trees` name, as its position, its name and where it is written: the last identifier before its arguments.
fn trait_tokens(trees: &[TokenTree]) -> Option<(usize, String, Span)> {
    let mut named = None;
    for (index, tree) in trees.iter().enumerate() {
        match tree {
            TokenTree::Ident(ident) => {
                named = Some((index, ident.unraw().to_string(), ident.span()));
            },
            TokenTree::Punct(punct) if punct.as_char() == '<' => break,
            TokenTree::Punct(_) | TokenTree::Group(_) | TokenTree::Literal(_) => {},
        }
    }
    named
}

/// The tokens between the `<` that begins `trees` and its closing `>`, when it begins with one.
fn angle_argument(trees: &[TokenTree]) -> Option<&[TokenTree]> {
    let (open, rest) = trees.split_first()?;
    if !punct(Some(open), '<') {
        return None;
    }
    let mut depth = 1_usize;
    for (index, tree) in rest.iter().enumerate() {
        if punct(Some(tree), '<') {
            depth = depth.checked_add(1)?;
        } else if punct(Some(tree), '>') {
            match depth.checked_sub(1) {
                Some(0) | None => return rest.get(..index),
                Some(outer) => depth = outer,
            }
        }
    }
    None
}

/// The name of the type the tokens `trees` write: the last segment of its path, a metavariable as `$name`, or how it is written otherwise.
fn type_name_tokens(trees: &[TokenTree]) -> String {
    let mut named = None;
    let mut dollar = false;
    for tree in trees {
        match tree {
            TokenTree::Punct(punct) if punct.as_char() == '$' => dollar = true,
            TokenTree::Punct(punct) if punct.as_char() == '<' => break,
            TokenTree::Ident(ident) => {
                let name = ident.unraw().to_string();
                named = Some(if dollar && name != "crate" {
                    format!("${name}")
                } else {
                    name
                });
                dollar = false;
            },
            TokenTree::Punct(_) | TokenTree::Group(_) | TokenTree::Literal(_) => dollar = false,
        }
    }
    named.unwrap_or_else(|| written(trees))
}

/// The call a struct literal's braced `fields` end with as their remainder, as written, if it is a call with no arguments of a function named `default`.
///
/// The remainder is the tokens after a `..` that begins the fields or follows a `,`.
fn remainder_call_tokens(fields: &[TokenTree]) -> Option<String> {
    let (call, rest) = fields.split_last()?;
    let (name, mut head) = rest.split_last()?;
    let TokenTree::Group(arguments) = call else {
        return None;
    };
    if !ident_is(name, "default")
        || arguments.delimiter() != Delimiter::Parenthesis
        || !arguments.stream().is_empty()
    {
        return None;
    }
    while let Some((last, init)) = head.split_last() {
        let in_path = match last {
            TokenTree::Ident(_) => true,
            TokenTree::Punct(punct) => matches!(punct.as_char(), ':' | '$' | '<' | '>'),
            TokenTree::Group(_) | TokenTree::Literal(_) => false,
        };
        if !in_path {
            break;
        }
        head = init;
    }
    let called = fields.get(head.len()..)?;
    let [before @ .., first, second] = head else {
        return None;
    };
    let dots = punct(Some(first), '.') && punct(Some(second), '.');
    let opens = before.is_empty() || punct(before.last(), ',');
    (dots && opens).then(|| written(called))
}

/// The path of a struct a macro's tokens write before its braced fields.
#[derive(Debug)]
struct StructPath {
    /// Its segments, a metavariable written `$name` and `$crate` written `crate`.
    segments: Vec<String>,
    /// Whether it is written from `::`.
    leading: bool,
    /// Where its first segment is.
    span: Span,
}

/// The path `before`, the tokens ahead of a braced group, ends with, if it ends with one.
fn struct_path_tokens(before: &[TokenTree]) -> Option<StructPath> {
    let mut segments = Vec::new();
    let mut rest = before;
    let mut span = None;
    let mut leading = false;
    while let Some((TokenTree::Ident(ident), before_name)) = rest.split_last() {
        let mut name = ident.unraw().to_string();
        rest = before_name;
        if let Some((dollar, before_dollar)) = rest.split_last() {
            if punct(Some(dollar), '$') {
                rest = before_dollar;
                if name != "crate" {
                    name = format!("${name}");
                }
            }
        }
        segments.push(name);
        span = Some(ident.span());
        let [before_colons @ .., first, second] = rest else {
            leading = false;
            break;
        };
        leading = punct(Some(first), ':') && punct(Some(second), ':');
        if !leading {
            break;
        }
        rest = before_colons;
    }
    segments.reverse();
    Some(StructPath {
        segments,
        leading,
        span: span?,
    })
}

/// The tokens `trees` as a message writes them: words apart, punctuation and groups against them.
fn written(trees: &[TokenTree]) -> String {
    let mut text = String::new();
    let mut after_word = false;
    for tree in trees {
        match tree {
            TokenTree::Ident(ident) => {
                if after_word {
                    text.push(' ');
                }
                text.push_str(&ident.unraw().to_string());
                after_word = true;
            },
            TokenTree::Literal(literal) => {
                if after_word {
                    text.push(' ');
                }
                text.push_str(&literal.to_string());
                after_word = true;
            },
            TokenTree::Punct(punct) => {
                text.push(punct.as_char());
                after_word = false;
            },
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Brace => ("{", "}"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::None => ("", ""),
                };
                let inner: Vec<TokenTree> = group.stream().into_iter().collect();
                text.push_str(open);
                text.push_str(&written(&inner));
                text.push_str(close);
                after_word = false;
            },
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    use super::{CONFIGURATION_DEFAULTS, read};
    use crate::lints::{Source, scan_source, universe};
    use crate::shared;

    /// Every finding labeled `label` in `text`, read as the file at `path`, as its line and message.
    fn at(path: &str, label: &str, text: &str) -> Vec<(usize, String)> {
        scan_source(Path::new("."), path, text)
            .expect("the source parses")
            .findings
            .into_iter()
            .filter(|finding| finding.kind.label() == label)
            .map(|finding| (finding.line, finding.message))
            .collect()
    }

    /// Every finding labeled `label` in `text`, read as a library source of no real crate.
    fn found(label: &str, text: &str) -> Vec<(usize, String)> {
        at("crates/x/src/lib.rs", label, text)
    }

    /// The lines of every finding labeled `label` in `text`.
    fn lines(label: &str, text: &str) -> Vec<usize> {
        found(label, text)
            .into_iter()
            .map(|(line, _)| line)
            .collect()
    }

    /// Every glob-import finding in `text`.
    fn globs(text: &str) -> Vec<(usize, String)> {
        found("glob-import", text)
    }

    #[test]
    fn a_glob_from_anything_but_a_prelude_is_refused() {
        let text = "use super::*;\npub use crate::a::{b, c::*};\nuse ::std::io::*;\nmod tests {\n    use Kind::*;\n}\n";
        assert_eq!(
            globs(text),
            [
                (1, "`use super::*`".to_owned()),
                (2, "`use crate::a::c::*`".to_owned()),
                (3, "`use ::std::io::*`".to_owned()),
                (5, "`use Kind::*`".to_owned()),
            ]
        );
    }

    #[test]
    fn a_glob_from_a_module_named_prelude_is_accepted() {
        let text = "use std::io::prelude::*;\nuse crate::prelude::{*};\nuse a::{prelude::*, b};\nfn f() { use std::io::prelude::*; }\n";
        assert!(globs(text).is_empty(), "{:?}", globs(text));
    }

    #[test]
    fn a_glob_inside_a_function_or_a_group_is_found_on_its_own_line() {
        let text = "fn f() {\n    use std::collections::{\n        BTreeMap,\n        btree_map::*,\n    };\n}\n";
        assert_eq!(
            globs(text),
            [(4, "`use std::collections::btree_map::*`".to_owned())]
        );
    }

    #[test]
    fn a_glob_written_in_a_macro_is_refused_where_it_will_expand() {
        let text = "macro_rules! m {\n    () => {\n        use $crate::a::*;\n        use x::{prelude::*, y::*, z as w};\n        use {q::*};\n    };\n}\nfn f() { quiet!(use std::io::*;); }\n";
        assert_eq!(
            globs(text),
            [
                (3, "`use crate::a::*`".to_owned()),
                (4, "`use x::y::*`".to_owned()),
                (5, "`use q::*`".to_owned()),
                (8, "`use std::io::*`".to_owned()),
            ]
        );
    }

    #[test]
    fn a_rename_to_prelude_is_refused_unless_it_names_a_prelude_already() {
        let text = "use crate::shapes as prelude;\nuse prelude::*;\nuse a::{b::{self as r#prelude}, c};\nextern crate core as prelude;\nextern crate self as prelude;\nuse std::io::prelude as prelude;\nuse a::prelude::{self as prelude};\nuse r#prelude::*;\nuse a::b as c;\nextern crate alloc as heap;\n";
        assert_eq!(
            globs(text),
            [
                (
                    1,
                    "`use crate::shapes as prelude`: a rename to `prelude` would let a glob of it \
                     pass as a prelude's"
                        .to_owned()
                ),
                (
                    3,
                    "`use a::b::self as prelude`: a rename to `prelude` would let a glob of it pass \
                     as a prelude's"
                        .to_owned()
                ),
                (
                    4,
                    "`extern crate core as prelude`: a rename to `prelude` would let a glob of it \
                     pass as a prelude's"
                        .to_owned()
                ),
                (
                    5,
                    "`extern crate self as prelude`: a rename to `prelude` would let a glob of it \
                     pass as a prelude's"
                        .to_owned()
                ),
            ]
        );
    }

    #[test]
    fn a_rename_to_prelude_written_in_a_macro_is_refused_where_it_will_expand() {
        let text = "macro_rules! m {\n    () => {\n        use $crate::shapes as prelude;\n        use x::{prelude as prelude, y::{self as prelude}, z as w};\n        extern crate core as prelude;\n        extern crate alloc as heap;\n        extern \"C\" { fn f(); }\n    };\n}\n";
        let lines: Vec<usize> = globs(text).into_iter().map(|(line, _)| line).collect();
        assert_eq!(lines, [3, 4, 5], "{:?}", globs(text));
        let found = globs(text);
        assert!(
            found[0].1.starts_with("`use crate::shapes as prelude`"),
            "{found:?}"
        );
        assert!(
            found[1].1.starts_with("`use x::y::self as prelude`"),
            "{found:?}"
        );
        assert!(
            found[2].1.starts_with("`extern crate core as prelude`"),
            "{found:?}"
        );
    }

    #[test]
    fn a_star_that_is_not_an_import_is_not_a_glob() {
        let text = "macro_rules! m {\n    ($($x:expr),*) => { $(let _ = $x * 2;)* };\n    ($($t:tt)*) => { use $($t)*; };\n}\nfn f(x: u8) -> u8 { calc!(x * 2) }\nfn g() -> impl Sized + use<> { m!(1 * 2) }\nfn h() { quiet!(use<'a> { a * b }); }\n";
        assert!(globs(text).is_empty(), "{:?}", globs(text));
    }

    #[test]
    fn an_enum_that_derives_or_marks_a_default_is_refused_once_at_its_name() {
        let text = "#[derive(Debug, Default)]\nenum Mode {\n    #[default]\n    Horizontal,\n    Vertical,\n}\n#[derive(core::default::Default)]\nenum Side { #[default] Over }\nenum Marked { #[default] Only }\n#[derive(Default)]\nenum Bare { A }\n";
        assert_eq!(
            found("derived-enum-default", text),
            [
                (
                    2,
                    "`enum Mode` derives `Default` as its variant `Horizontal`".to_owned()
                ),
                (
                    8,
                    "`enum Side` derives `Default` as its variant `Over`".to_owned()
                ),
                (
                    9,
                    "`enum Marked` marks its variant `Only` `#[default]`".to_owned()
                ),
                (11, "`enum Bare` derives `Default`".to_owned()),
            ]
        );
    }

    #[test]
    fn a_default_a_cfg_attr_applies_or_a_renamed_derive_names_is_still_refused() {
        let text = "#[cfg_attr(test, derive(Default))]\nenum A { #[cfg_attr(test, default)] X }\nuse std::default::Default as Zero;\n#[derive(Zero)]\nenum B { Y }\n#[r#derive(Default)]\nenum C { Z }\n#[cfg_attr(test, derive(Default), unknown tokens)]\nenum D { W }\n#[derive(Default + nonsense)]\nenum E { V }\n";
        assert_eq!(lines("derived-enum-default", text), [2, 5, 7, 9, 11]);
    }

    #[test]
    fn a_struct_deriving_default_and_an_attribute_that_only_mentions_one_are_not_refused() {
        let text = "#[derive(Debug, Default)]\nstruct Counts { lines: u8 }\nenum Mode { #[serde(default)] A, #[doc = \"#[default]\"] B }\n#[cfg_attr(test, derive(Debug))]\nenum Side { C }\n#[cfg(test)]\nenum Plain { D }\n#[cfg_attr(test, expect(dead_code, reason = \"r\"))]\nenum Quiet { E }\n";
        assert!(
            found("derived-enum-default", text).is_empty(),
            "{:?}",
            found("derived-enum-default", text)
        );
    }

    #[test]
    fn an_enum_default_written_in_a_macro_is_refused_where_it_will_expand() {
        let text = "macro_rules! m {\n    () => {\n        #[derive(Default)]\n        enum Mode { #[default] A, B }\n        #[derive(Default)]\n        struct Counts;\n        enum Plain { C }\n        enum $name { $( #[default] $first, )? D }\n        #[derive(Default)]\n        pub(crate) enum Bare { E }\n        #[derive(Default)]\n        struct S { f: u8 }\n        enum After { F }\n        enum Declared;\n    };\n}\n";
        assert_eq!(
            found("derived-enum-default", text),
            [
                (
                    4,
                    "`enum Mode` derives `Default` as its variant `A`".to_owned()
                ),
                (
                    8,
                    "`enum $name` marks its variant `first` `#[default]`".to_owned()
                ),
                (10, "`enum Bare` derives `Default`".to_owned()),
            ]
        );
    }

    #[test]
    fn a_rename_of_default_or_of_a_rename_of_it_is_refused() {
        let text = "use std::default::Default as Zero;\nuse core::default::{Default as Initial, self};\nuse Zero as Twice;\npub use Default as Neutral;\nuse std::default::Default;\nuse std::default::Default as _;\nuse Zero as Default;\nuse std::convert::From as Make;\n";
        assert_eq!(
            found("default-derive-alias", text),
            [
                (1, "`use std::default::Default as Zero`".to_owned()),
                (2, "`use core::default::Default as Initial`".to_owned()),
                (3, "`use Zero as Twice`".to_owned()),
                (4, "`use Default as Neutral`".to_owned()),
            ]
        );
    }

    #[test]
    fn a_rename_of_default_written_in_a_macro_is_refused_where_it_will_expand() {
        let text = "macro_rules! m {\n    () => {\n        use core::default::Default as Neutral;\n        use core::default::{Default as Initial, Default};\n        use core::convert::From as Make;\n    };\n}\n";
        assert_eq!(lines("default-derive-alias", text), [3, 4]);
    }

    #[test]
    fn a_conversion_from_the_unit_value_is_refused_however_it_is_spelled() {
        let text = "impl From<()> for Mode { fn from((): ()) -> Self { Self } }\nimpl core::convert::From<()> for Mode {}\nimpl TryFrom<(())> for Mode {}\nimpl Into<Mode> for () {}\nimpl<T> TryInto<T> for ((),) {}\ntype Nothing = ();\ntype Void = Nothing;\nimpl From<Void> for Side {}\nuse core::convert::From as Make;\nimpl Make<Nothing> for Side {}\n";
        assert_eq!(
            found("unit-domain-conversion", text),
            [
                (1, "`impl From<()> for Mode`".to_owned()),
                (2, "`impl From<()> for Mode`".to_owned()),
                (3, "`impl TryFrom<(())> for Mode`".to_owned()),
                (4, "`impl Into<Mode> for ()`".to_owned()),
                (6, "`type Nothing = ()`".to_owned()),
                (7, "`type Void = Nothing`".to_owned()),
                (8, "`impl From<Void> for Side`".to_owned()),
                (10, "`impl Make<Nothing> for Side`".to_owned()),
            ]
        );
    }

    #[test]
    fn a_conversion_from_a_value_an_associated_unit_and_a_unit_parameter_are_accepted() {
        let text = "impl From<Side> for Mode { fn from(side: Side) -> Self { Self::of(side) } }\nimpl Iterator for Walk { type Item = (); fn next(&mut self) -> Option<()> { None } }\nfn observe((): ()) {}\nfn bound<T: From<()>>() {}\nimpl<T> Trait for T where T: From<()> {}\nimpl From for Mode {}\nimpl !From<()> for Side {}\n";
        assert!(
            found("unit-domain-conversion", text).is_empty(),
            "{:?}",
            found("unit-domain-conversion", text)
        );
    }

    #[test]
    fn a_conversion_from_the_unit_value_written_in_a_macro_is_refused_where_it_will_expand() {
        let text = "macro_rules! m {\n    ($t:ty) => {\n        impl From<()> for $t { fn from((): ()) -> Self { todo() } }\n        impl<T: Clone> core::convert::TryFrom<(())> for Wrapper<T> {}\n        impl Into<$t> for () {}\n        type Nothing = ();\n        type $alias = (());\n        impl Iterator for Walk { type Item = (); }\n        impl From<$t> for Mode {}\n        fn f() -> impl Into<u8> { 1 }\n        impl<F: Fn() -> u8> From<F> for Mode {}\n        impl !From<()> for Side {}\n        trait Unit { type Assoc = (); }\n    };\n}\n";
        assert_eq!(
            found("unit-domain-conversion", text),
            [
                (3, "`impl From<()> for $t`".to_owned()),
                (4, "`impl TryFrom<(())> for Wrapper`".to_owned()),
                (5, "`impl Into<$t> for ()`".to_owned()),
                (6, "`type Nothing = ()`".to_owned()),
                (7, "`type $alias = (())`".to_owned()),
            ]
        );
    }

    #[test]
    fn a_hand_written_default_is_refused_unless_it_is_a_configuration_default() {
        let text = "struct Layout;\nimpl Default for Layout { fn default() -> Self { Self } }\nimpl core::default::Default for Fact {}\nuse std::default::Default as Zero;\nimpl<T> Zero for Shape<T> {}\nimpl Default for Style {}\nimpl Default for (u8) {}\n";
        assert_eq!(
            found("semantic-default", text),
            [
                (2, "`impl Default for Layout`".to_owned()),
                (3, "`impl Default for Fact`".to_owned()),
                (5, "`impl Default for Shape`".to_owned()),
                (6, "`impl Default for Style`".to_owned()),
                (7, "`impl Default for u8`".to_owned()),
            ]
        );
        let style = "impl Default for Style { fn default() -> Self { Self::jlreq_2020() } }\nimpl Default for StyleBuilder {}\n";
        assert_eq!(
            at("crates/jlreq-core/src/style.rs", "semantic-default", style),
            [(2, "`impl Default for StyleBuilder`".to_owned())]
        );
    }

    #[test]
    fn a_derived_default_and_a_negative_implementation_are_not_hand_written_defaults() {
        let text = "#[derive(Default)]\nstruct Counts { lines: u8 }\nimpl !Default for Token {}\nimpl Layout { fn default() -> Self { Self } }\n";
        assert!(
            found("semantic-default", text).is_empty(),
            "{:?}",
            found("semantic-default", text)
        );
    }

    #[test]
    fn a_hand_written_default_in_a_macro_is_refused_unless_it_is_a_configuration_default() {
        let text = "macro_rules! m {\n    ($name:ident) => {\n        impl Default for $name { fn default() -> Self { Self::new() } }\n        impl<T> ::core::default::Default for Shape<T> {}\n        impl Default for $crate::Style {}\n        fn f() -> impl Default { 0 }\n        impl !Default for Token {}\n        impl Layout { fn default() -> Self { Self } }\n        impl Default for {}\n    };\n}\n";
        assert_eq!(
            found("semantic-default", text),
            [
                (3, "`impl Default for $name`".to_owned()),
                (4, "`impl Default for Shape`".to_owned()),
                (5, "`impl Default for Style`".to_owned()),
                (9, "`impl Default for `".to_owned()),
            ]
        );
        let style = "macro_rules! m { () => { impl Default for Style {} }; }\n";
        assert!(at("crates/jlreq-core/src/style.rs", "semantic-default", style).is_empty());
    }

    #[test]
    fn a_remainder_from_another_crates_default_is_refused() {
        let text = "use knobs::Options;\nuse core::ops::Range as Span;\nuse ::other::Settings;\nfn f() {\n    let a = Options { verify: true, ..Options::default() };\n    let b = Span { start: 1, ..Default::default() };\n    let c = knobs::Options { ..Default::default() };\n    let d = ::knobs::Options { ..<Options as Default>::default() };\n    let e = Settings { ..(Default::default()) };\n    let f = <T as Trait>::Output { ..Default::default() };\n    let g = Options { ..<Options>::default() };\n}\n";
        assert_eq!(
            found("foreign-remainder", text),
            [
                (5, "`Options { ..Options::default() }`".to_owned()),
                (6, "`Span { ..Default::default() }`".to_owned()),
                (7, "`knobs::Options { ..Default::default() }`".to_owned()),
                (
                    8,
                    "`::knobs::Options { ..<Options as Default>::default() }`".to_owned()
                ),
                (9, "`Settings { ..Default::default() }`".to_owned()),
                (10, "`Trait::Output { ..Default::default() }`".to_owned()),
                (11, "`Options { ..<Options>::default() }`".to_owned()),
            ]
        );
    }

    #[test]
    fn a_remainder_this_crate_owns_or_computed_is_accepted() {
        let text = "use super::Local as Here;\nuse crate::a as b;\nuse b::Deep;\nuse knobs::Options;\nmod shapes { pub struct Square { pub side: u8 } }\nunion Raw { a: u8 }\ntype Out = <T as Trait>::Output;\nfn f(base: Options) {\n    let a = Local { verify: true, ..Default::default() };\n    let b = crate::Local { ..Default::default() };\n    let c = Self { ..Default::default() };\n    let d = Here { ..Here::default() };\n    let e = Deep { ..Default::default() };\n    let f = shapes::Square { ..Default::default() };\n    let g = Options { verify: true, ..base };\n    let h = Options { verify: true, ..Options::quiet() };\n    let i = Options { verify: true, ..Options::default_with(1) };\n    let j = Options { verify: true, ..make()() };\n    let k = Raw::Bits { ..Default::default() };\n}\n";
        assert!(
            found("foreign-remainder", text).is_empty(),
            "{:?}",
            found("foreign-remainder", text)
        );
    }

    #[test]
    fn code_that_measures_rather_than_ships_may_take_another_crates_defaults() {
        let text = "use knobs::Options;\nfn go() -> Options { Options { verify: true, ..Options::default() } }\n";
        for path in [
            "crates/x/tests/suite.rs",
            "crates/x/benches/b.rs",
            "crates/x/examples/e.rs",
            "fuzz/fuzz_targets/f.rs",
        ] {
            assert!(at(path, "foreign-remainder", text).is_empty(), "{path}");
        }
        assert_eq!(
            at("crates/x/src/lib.rs", "foreign-remainder", text).len(),
            1
        );
        let measured = "use knobs::Options;\n#[cfg(test)]\nmod tests { fn go() -> Options { Options { ..Options::default() } } }\n#[test]\nfn a() { let o = Options { ..Options::default() }; }\n#[cfg(all(test, unix))]\nfn b() { let o = Options { ..Options::default() }; }\nimpl T { #[test] fn c() { let o = Options { ..Options::default() }; } }\ntrait U { #[test] fn d() { let o = Options { ..Options::default() }; } }\n#[cfg(test)]\nimpl V { fn e() { m!(Options { ..Default::default() }); } }\n";
        assert!(
            found("foreign-remainder", measured).is_empty(),
            "{:?}",
            found("foreign-remainder", measured)
        );
        let shipped = "use knobs::Options;\n#[cfg(any(test, unix))]\nfn b() { let o = Options { ..Options::default() }; }\n#[cfg(feature = \"x\")]\nfn c() { let o = Options { ..Options::default() }; }\n#[cfg(not(test))]\nfn d() { let o = Options { ..Options::default() }; }\n#[cfg(all(unix))]\nfn e() { let o = Options { ..Options::default() }; }\n";
        assert_eq!(lines("foreign-remainder", shipped), [3, 5, 7, 9]);
    }

    #[test]
    fn a_statement_a_constant_or_a_macro_under_a_test_cfg_measures_as_well() {
        let measured = "use knobs::Options;\n#[cfg(test)]\nconst A: Options = Options { ..Options::default() };\n#[cfg(test)]\nstatic B: Options = Options { ..Options::default() };\nimpl T {\n    #[cfg(test)]\n    const C: Options = Options { ..Options::default() };\n    #[cfg(test)]\n    m!(Options { ..Default::default() });\n}\n#[cfg(test)]\ntrait U {\n    const D: Options = Options { ..Options::default() };\n    fn e() { let o = Options { ..Options::default() }; }\n}\ntrait V {\n    #[cfg(test)]\n    const F: Options = Options { ..Options::default() };\n    #[cfg(test)]\n    m!(Options { ..Default::default() });\n}\n#[cfg(test)]\nm!(Options { ..Default::default() });\nfn g() {\n    #[cfg(test)]\n    let o = Options { ..Options::default() };\n    #[cfg(test)]\n    m!(Options { ..Default::default() });\n    #[cfg(test)]\n    {\n        let o = Options { ..Options::default() };\n    }\n    #[cfg(test)]\n    check(Options { ..Options::default() });\n    #[cfg(test)]\n    probe.check(Options { ..Options::default() });\n    let all = [#[cfg(test)] Options { ..Options::default() }];\n    let tail = {\n        #[cfg(test)]\n        m!(Options { ..Default::default() })\n    };\n}\n";
        assert!(
            found("foreign-remainder", measured).is_empty(),
            "{:?}",
            found("foreign-remainder", measured)
        );
        let shipped = "use knobs::Options;\nfn g() {\n    #[cfg(test)]\n    if ready { let o = Options { ..Options::default() }; }\n    #[cfg(unix)]\n    let o = Options { ..Options::default() };\n    let p = Options { ..Options::default() };\n    m! {\n        #[cfg(test)]\n        fn h() { let o = Options { ..Default::default() }; }\n    }\n}\n#[cfg(unix)]\nconst A: Options = Options { ..Options::default() };\n";
        assert_eq!(lines("foreign-remainder", shipped), [4, 6, 7, 10, 14]);
    }

    #[test]
    fn a_remainder_written_in_a_macro_is_refused_where_it_will_expand() {
        let text = "use knobs::Options;\nfn f() {\n    let a = vec![Options { verify: true, ..Default::default() }];\n    let b = m!($t { ..Default::default() });\n    let c = m!(::knobs::Options { ..Options::default() });\n    let d = m!(knobs::Options { ..<Options as Default>::default() });\n    let e = m!($crate::Local { ..Default::default() });\n    let f = m!(Local { ..Default::default() });\n    let g = m!(if ready { ..Default::default() } else { 0..1 });\n    let h = m!(Options { verify: true, ..base });\n    let i = m!(Options { range: a..Default::default() });\n    let j = m!(Options { ..Options::default(1) });\n    let k = m!({ ..Default::default() });\n    let l = m!(Options { ..Options::default });\n}\n";
        assert_eq!(
            found("foreign-remainder", text),
            [
                (3, "`Options { ..Default::default() }`".to_owned()),
                (4, "`$t { ..Default::default() }`".to_owned()),
                (5, "`::knobs::Options { ..Options::default() }`".to_owned()),
                (
                    6,
                    "`knobs::Options { ..<Options as Default>::default() }`".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn a_path_an_alias_leaves_to_another_crate_is_foreign() {
        let text = "type Opts = ::knobs::Options;\ntype Tuned = knobs::Settings;\nfn f() {\n    let a = Opts { ..Default::default() };\n    let b = Tuned { ..Default::default() };\n}\n";
        assert_eq!(lines("foreign-remainder", text), [4, 5]);
    }

    #[test]
    fn tokens_a_macro_leaves_unfinished_or_writes_unusually_are_read_without_a_guess() {
        let text = "macro_rules! m {\n    () => {\n        impl Into<[u8; 2]> for () {}\n        impl<T> Into<Wrap<T, 3>> for () {}\n        impl<T Default for X {}\n        impl From< for X {}\n        type = ();\n        type Y;\n        let x = Options { ..Default::default() };\n        # enum Loose { #[default] A }\n    };\n}\n";
        assert_eq!(
            found("unit-domain-conversion", text),
            [
                (3, "`impl Into<[u8;2]> for ()`".to_owned()),
                (4, "`impl Into<Wrap<T,3>> for ()`".to_owned()),
            ]
        );
        assert!(found("semantic-default", text).is_empty());
        assert!(found("foreign-remainder", text).is_empty());
        assert_eq!(lines("derived-enum-default", text), [10]);
    }

    /// The configuration types [`CONFIGURATION_DEFAULTS`] holds on its own word, beside any ADR 0026 names as a default: the JLReq 2020 style, the composition and resource limits, the two traces and the layout engine.
    const STATED: [&str; 6] = [
        "Style",
        "CompositionLimits",
        "ResourceLimits",
        "Trace",
        "DocumentTrace",
        "LayoutEngine",
    ];

    /// The type names ADR 0026 writes as code in a sentence that says `default`: every identifier that opens a code span there and begins with a capital letter.
    ///
    /// A sentence ends at a full stop before a space or at the end of its paragraph, however the ADR wraps its lines.
    fn adr_defaults(text: &str) -> BTreeSet<String> {
        let sentences: Vec<String> = text
            .split("\n\n")
            .flat_map(|paragraph| {
                let prose = paragraph
                    .split_whitespace()
                    .collect::<Vec<&str>>()
                    .join(" ");
                prose
                    .split(". ")
                    .map(str::to_owned)
                    .collect::<Vec<String>>()
            })
            .collect();
        sentences
            .iter()
            .filter(|sentence| sentence.to_lowercase().contains("default"))
            .flat_map(|sentence| sentence.split('`').skip(1).step_by(2))
            .filter_map(|code| {
                let name: String = code
                    .chars()
                    .take_while(|character| character.is_ascii_alphanumeric() || *character == '_')
                    .collect();
                name.starts_with(|first: char| first.is_ascii_uppercase())
                    .then_some(name)
            })
            .collect()
    }

    #[test]
    fn each_configuration_default_is_a_hand_written_default_the_tree_holds() {
        let root = shared::workspace_root().expect("the repository root");
        let universe = universe::read(&root).expect("the tree reads");
        let held: BTreeSet<(String, String)> = universe
            .sources
            .iter()
            .flat_map(|source: &Source| {
                read(source)
                    .defaults
                    .into_iter()
                    .map(|name| (source.path.clone(), name))
            })
            .collect();
        for (file, name) in CONFIGURATION_DEFAULTS {
            assert!(
                held.contains(&(file.to_owned(), name.to_owned())),
                "{file} implements `Default` for `{name}` by hand"
            );
        }
    }

    #[test]
    fn a_configuration_default_is_a_stated_one_or_one_adr_0026_names_as_a_default() {
        let root = shared::workspace_root().expect("the repository root");
        let adr = fs::read_to_string(root.join("docs/adr/0026-facade-convenience-defaults.md"))
            .expect("ADR 0026 is readable");
        let named = adr_defaults(&adr);
        for (file, name) in CONFIGURATION_DEFAULTS {
            assert!(
                STATED.contains(&name) || named.contains(name),
                "{file}: `{name}` is neither a stated configuration default nor one ADR 0026 names as a default ({named:?})"
            );
        }
    }

    #[test]
    fn adr_0026_names_a_type_as_a_default_only_in_a_sentence_that_says_default() {
        let text = "`Document::furiwake(range)`, `input.x`, ``, `FontId` and `None` are\ndefaults. A `SpanStyle` with a family\nmatches nothing. `Trace::default()` records. The `FontResource` defaults to\nempty.\n\n# `Heading`\n\nA default.";
        let expected: BTreeSet<String> = ["Document", "FontId", "None", "Trace", "FontResource"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        assert_eq!(adr_defaults(text), expected);
    }
}
