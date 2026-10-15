// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! jlreq's own shapes: what this repository's layout code, and no other, must not write.
//!
//! This family owns and enforces `wildcard-over-our-own`, `direction-site`, `scalar-site`, `raw-geometry-scalar`, `float-outside-units`, `spec-citation` and `global-state`.
//! Every file is read once, by one walk that records each shape any of the seven looks for together with the items enclosing it, and each rule then keeps the shapes in the files it governs.
//!
//! Four of the kinds are refused everywhere except in the places a register beside the sources names, and each register's total is a number in a file of its own under `xtask/ceilings/`:
//! `direction-site` reads `docs/direction-sites.toml`, `scalar-site` reads `docs/scalar-sites.toml`, `global-state` reads `docs/global-state.toml`, and `wildcard-over-our-own` reads `docs/wildcard-waivers.toml`.
//! A register names a place by its file and the path of items around it, never by a line, so an edit that moves code within an item leaves the register as it is, while one that moves the shape into another item is a change to the register a reviewer reads.
//! A row also says how many times its place holds the shape, and is held to exactly that: one more is a finding at the new occurrence, and one fewer is a finding at the row, so the room a fix made is not spent on the next occurrence.
//! A register that is missing is read as empty, and one that does not parse stops the gate.
//! An occurrence no register names is a finding like any other, and the debt of every kind here, with a register or without one, is held by `docs/strictness/lints.toml`.
//!
//! The walk reads names, not what they resolve to.
//! Where a rule needs to know which enum a name means, it reads the `use` items of the file and the declarations of the tree, and passes over a name it cannot place rather than guessing.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use proc_macro2::{Delimiter, Group, Span, TokenStream, TokenTree};
use syn::ext::IdentExt;
use syn::visit::Visit;

use super::Check;
use crate::lints::{Finding, Kind, Source, Tree, path_text};
use crate::shared::{self, Detail};

const RULE_DIRECTION_CONDITIONAL_FIELD: usize = 3;
const MAX_IMPORT_ORIGIN_DEPTH: usize = 4;
const INNER_ATTRIBUTE_HASH_LOOKBEHIND: usize = 2;
const ASSOCIATED_PATH_FIRST_COLON_LOOKBEHIND: usize = 2;
const PATH_SECOND_COLON_OFFSET: usize = 2;
const MACRO_ARGUMENT_GROUP_OFFSET: usize = 2;
const MUTABLE_STATIC_PREFIX_TOKENS: usize = 2;

/// The rules of this family.
#[derive(Debug)]
pub(super) struct Rules;

impl Check for Rules {
    const ENFORCED: &'static [Kind] = &[
        Kind::WildcardOverOurOwn,
        Kind::DirectionSite,
        Kind::ScalarSite,
        Kind::RawGeometryScalar,
        Kind::FloatOutsideUnits,
        Kind::SpecCitation,
        Kind::GlobalState,
    ];

    fn check(tree: &Tree<'_>) -> io::Result<Vec<Finding>> {
        let context = Context::of(tree.sources);
        let inventory = Inventory::read(tree.root)?;
        let surveys: Vec<Survey<'_>> = tree
            .sources
            .iter()
            .map(|source| Survey::of(source, &context))
            .collect();
        let mut found = Vec::new();
        found.extend(direction_sites(tree, &surveys, &inventory)?);
        found.extend(scalar_sites(tree, &surveys)?);
        found.extend(global_state(tree, &surveys)?);
        found.extend(wildcards(tree, &surveys, &context)?);
        for survey in &surveys {
            found.extend(raw_geometry(survey));
            found.extend(floats(survey));
            found.extend(citations(survey, &inventory));
        }
        Ok(found)
    }
}

/// Where the layout core's sources are.
const CORE_SOURCE: &str = "crates/jlreq-core/src/";

/// Where the core's generated tables are, which no hand writes.
const GENERATED: &str = "crates/jlreq-core/src/generated/";

/// The whole layout core package: its sources, tests, examples and benchmarks.
const CORE: &str = "crates/jlreq-core/";

/// Where the facade's sources are.
const FACADE_SOURCE: &str = "crates/jlreq/src/";

/// The one module that may build an axis value from a bare integer and read one back out (ADR 0011).
const AXIS: [&str; 2] = [
    "crates/jlreq-core/src/axis.rs",
    "crates/jlreq-core/src/axis/",
];

/// The facade's units module, the one place floating point meets the fixed-point units.
const UNITS: [&str; 2] = ["crates/jlreq/src/units.rs", "crates/jlreq/src/units/"];

/// The facade modules that hold no logical geometry: font units and metrics, the conversion into units, the checks of the physical result, and the replay bundle's text format and digest.
const NOT_LOGICAL: [&str; 7] = [
    "crates/jlreq/src/font.rs",
    "crates/jlreq/src/sfnt.rs",
    "crates/jlreq/src/units.rs",
    "crates/jlreq/src/units/",
    "crates/jlreq/src/verify.rs",
    "crates/jlreq/src/replay.rs",
    "crates/jlreq/src/replay/",
];

/// The directories of a package whose files Cargo compiles, each into crates of its own kind.
const AREAS: [&str; 5] = ["src", "tests", "examples", "benches", "fuzz_targets"];

/// Whether `path` is `module` or, when `module` ends in `/`, inside it.
fn under(path: &str, module: &str) -> bool {
    if module.ends_with('/') {
        path.starts_with(module)
    } else {
        path == module
    }
}

/// Whether `path` is a handwritten source of the layout core.
fn handwritten_core(path: &str) -> bool {
    path.starts_with(CORE_SOURCE) && !path.starts_with(GENERATED)
}

/// Whether a source path is an internal test module.
fn test_source(path: &str) -> bool {
    path.split('/').any(|part| part == "tests")
        || path.ends_with("/tests.rs")
        || path.ends_with("/lean_vectors.rs")
}

/// Whether `path` is a facade module that carries logical geometry.
fn logical_facade(path: &str) -> bool {
    path.starts_with(FACADE_SOURCE) && !NOT_LOGICAL.iter().any(|module| under(path, module))
}

/// The crate a repository path is compiled into, as far as these rules tell crates apart: its package's directory and the area of the package it is in, such as `crates/jlreq/src` or `crates/jlreq/tests`.
///
/// A file outside every area is taken to be in its own directory's crate.
fn group(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.iter().position(|part| AREAS.contains(part)) {
        Some(area) => parts.get(..=area).unwrap_or_default().join("/"),
        None => path
            .rsplit_once('/')
            .map_or_else(String::new, |(directory, _)| directory.to_owned()),
    }
}

/// The name another crate writes the library of `group`'s package with: the package directory's last component, with `-` read as `_`.
fn crate_name(group: &str) -> Option<String> {
    let (package, _) = group.rsplit_once('/')?;
    let last = package.rsplit('/').next()?;
    (!last.is_empty()).then(|| last.replace('-', "_"))
}

/// What the rules need to know about the whole tree before they read one file of it.
#[derive(Debug, Default)]
struct Context {
    /// The variants of the core's `WritingMode`: the names a direction site is written with.
    directions: BTreeSet<String>,
    /// Every enum each crate declares, by name, with the variants of every declaration of that name.
    enums: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    /// Every module name each crate declares, so that a path starting with one is known to stay in the crate.
    modules: BTreeMap<String, BTreeSet<String>>,
    /// The library crate of every package of the workspace, by the name another crate writes it with.
    crates: BTreeMap<String, String>,
}

impl Context {
    /// Read the declarations of every file of `sources`.
    fn of(sources: &[Source]) -> Self {
        let mut context = Self::default();
        for source in sources {
            let group = group(&source.path);
            if let (Some(name), Some((package, _))) = (crate_name(&group), group.rsplit_once('/')) {
                context.crates.insert(name, format!("{package}/src"));
            }
            let mut declarations = Declarations {
                enums: context.enums.entry(group.clone()).or_default(),
                modules: context.modules.entry(group).or_default(),
            };
            declarations.visit_file(&source.syntax);
        }
        let core = CORE_SOURCE.trim_end_matches('/');
        if let Some(mode) = context
            .enums
            .get(core)
            .and_then(|enums| enums.get("WritingMode"))
        {
            context.directions = mode.clone();
        }
        context
    }

    /// The variants every enum `group` declares under `name` has, when it declares one.
    fn variants(&self, group: &str, name: &str) -> Option<&BTreeSet<String>> {
        self.enums.get(group).and_then(|enums| enums.get(name))
    }
}

/// The enums and modules one file declares, at any depth.
struct Declarations<'a> {
    /// The enums of its crate, with their variants.
    enums: &'a mut BTreeMap<String, BTreeSet<String>>,
    /// The modules of its crate.
    modules: &'a mut BTreeSet<String>,
}

impl Visit<'_> for Declarations<'_> {
    fn visit_item_enum(&mut self, item: &syn::ItemEnum) {
        self.enums
            .entry(item.ident.unraw().to_string())
            .or_default()
            .extend(
                item.variants
                    .iter()
                    .map(|variant| variant.ident.unraw().to_string()),
            );
        syn::visit::visit_item_enum(self, item);
    }

    fn visit_item_mod(&mut self, item: &syn::ItemMod) {
        self.modules.insert(item.ident.unraw().to_string());
        syn::visit::visit_item_mod(self, item);
    }
}

/// The rule inventory, as a repository path.
const RULES: &str = "spec/derived/rules.tsv";

/// The list of numbered sections, as a repository path.
const ANCHORS: &str = "spec/derived/anchors.tsv";

/// The rule inventory and the numbered sections of the specification, as `spec/derived/` holds them.
#[derive(Debug, Default)]
struct Inventory {
    /// Every address the rule inventory holds a row for.
    rules: BTreeSet<String>,
    /// The rows of it marked direction-conditional.
    conditional: BTreeSet<String>,
    /// Every section the published rendering numbers.
    anchors: BTreeSet<String>,
}

impl Inventory {
    /// Read both files under `root`; a file that is missing holds nothing.
    fn read(root: &Path) -> io::Result<Self> {
        let mut inventory = Self::default();
        for fields in rows_of(&optional(&root.join(RULES))?) {
            let Some(address) = fields.first() else {
                continue;
            };
            if fields.get(RULE_DIRECTION_CONDITIONAL_FIELD) == Some(&"true") {
                inventory.conditional.insert((*address).to_owned());
            }
            inventory.rules.insert((*address).to_owned());
        }
        for fields in rows_of(&optional(&root.join(ANCHORS))?) {
            if let Some(address) = fields.first() {
                inventory.anchors.insert((*address).to_owned());
            }
        }
        Ok(inventory)
    }

    /// Why `text`, written after a `§`, names nothing either file holds, or `None` when it names something.
    ///
    /// A section resolves in either file, a note only in the rule inventory, and a matrix cell by its section.
    fn unresolved(&self, text: &str) -> Option<String> {
        let Some(address) = shared::address(text) else {
            return Some(format!(
                "`§{text}` is not an address the grammar in xtask/src/shared.rs reads"
            ));
        };
        let known = |section: &str| self.rules.contains(section) || self.anchors.contains(section);
        let resolved = match &address.detail {
            Detail::Whole => known(text),
            Detail::Note(_) => self.rules.contains(text),
            Detail::Cell(_, _) => known(&address.section.to_string()),
        };
        (!resolved).then(|| format!("`§{text}` names nothing {RULES} or {ANCHORS} holds"))
    }
}

/// The tab-separated fields of each row of a derived file, past its comments and its header.
fn rows_of(text: &str) -> Vec<Vec<&str>> {
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(|line| line.split('\t').collect::<Vec<&str>>())
        .filter(|fields| fields.first() != Some(&"address"))
        .collect()
}

/// The text of the file at `path`, or nothing when there is no such file.
fn optional(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error),
    }
}

/// One occurrence of a shape a register holds: the items around it, where it is, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Site {
    /// The items enclosing it, outermost first, joined by `::`; empty at the top of a file.
    item: String,
    /// The line it starts on.
    line: usize,
    /// The shape as written.
    text: String,
}

/// One shape a rule without a register refuses wherever it governs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Spot {
    /// The line it starts on.
    line: usize,
    /// What it is.
    text: String,
    /// Whether it is in test code: inside a `#[cfg(test)]` item or a `#[test]` function.
    test: bool,
}

/// A `match` whose arms name an enum of this workspace, and which has an arm catching every value left.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Catching {
    /// The items enclosing it.
    item: String,
    /// The crate that declares the enum.
    group: String,
    /// The enum.
    over: String,
    /// Every variant of it the arms name.
    named: BTreeSet<String>,
    /// The line of each arm that catches every value left.
    arms: Vec<usize>,
}

/// Every shape one file holds that a rule of this family looks for.
#[derive(Debug, Default)]
struct Shapes {
    /// Each writing-mode variant the file names.
    directions: Vec<Site>,
    /// Each use of the raw-value pair, `from_units` and `.units()`.
    scalars: Vec<Site>,
    /// Each static that is global state, keyed by the items around it and its own name.
    statics: Vec<Site>,
    /// Each `match` with a catch-all over an enum of this workspace.
    matches: Vec<Catching>,
    /// Each field, parameter or return that carries a raw integer under a geometric name.
    geometry: Vec<Spot>,
    /// Each declared name among `x`, `y`, `width` and `height`.
    planar: Vec<Spot>,
    /// Each floating-point literal, cast, path, method and operation.
    floats: Vec<Spot>,
    /// Each `§` in documentation that cites something, as the line it is on and what it cites.
    citations: Vec<(usize, Cited)>,
}

/// One file, read once for every rule of this family.
struct Survey<'a> {
    /// The file.
    source: &'a Source,
    /// The crate it is in.
    group: String,
    /// What it holds.
    shapes: Shapes,
}

impl<'a> Survey<'a> {
    /// Read `source`, knowing `context` about the tree around it.
    fn of(source: &'a Source, context: &Context) -> Self {
        let group = group(&source.path);
        let mut imports = Imports::default();
        imports.visit_file(&source.syntax);
        let mut walk = Walk {
            context,
            group: &group,
            imports: &imports,
            items: Vec::new(),
            impls: Vec::new(),
            tests: false,
            floats: Vec::new(),
            shapes: Shapes::default(),
        };
        walk.visit_file(&source.syntax);
        let shapes = walk.shapes;
        Self {
            source,
            group,
            shapes,
        }
    }

    /// The file's repository path.
    fn path(&self) -> &str {
        &self.source.path
    }
}

/// Every name a file's `use` items bring into scope, read without regard to the module each is in.
#[derive(Debug, Default)]
struct Imports {
    /// Each name, with the path it stands for.
    names: BTreeMap<String, Vec<String>>,
    /// The path of each glob.
    globs: Vec<Vec<String>>,
}

impl Imports {
    /// Record the names `tree` brings in below the segments `path`.
    fn tree(&mut self, tree: &syn::UseTree, path: &mut Vec<String>) {
        match tree {
            syn::UseTree::Path(step) => {
                path.push(step.ident.unraw().to_string());
                self.tree(&step.tree, path);
                path.pop();
            },
            syn::UseTree::Name(name) => {
                let name = name.ident.unraw().to_string();
                if name == "self" {
                    if let Some(last) = path.last() {
                        self.names.insert(last.clone(), path.clone());
                    }
                } else {
                    let mut full = path.clone();
                    full.push(name.clone());
                    self.names.insert(name, full);
                }
            },
            syn::UseTree::Rename(rename) => {
                let name = rename.ident.unraw().to_string();
                let mut full = path.clone();
                if name != "self" {
                    full.push(name);
                }
                self.names.insert(rename.rename.unraw().to_string(), full);
            },
            syn::UseTree::Glob(_) => self.globs.push(path.clone()),
            syn::UseTree::Group(group) => {
                for item in &group.items {
                    self.tree(item, path);
                }
            },
        }
    }
}

impl Visit<'_> for Imports {
    fn visit_item_use(&mut self, item: &syn::ItemUse) {
        self.tree(&item.tree, &mut Vec::new());
    }
}

/// A name an arm's pattern gives at its top.
enum Named<'p> {
    /// A path such as `Mode::Vertical` or `Mode::Vertical(_)`.
    Path(&'p syn::Path),
    /// A bare name such as `Vertical`, which only an import can place.
    Bare(&'p syn::Ident),
}

/// The primitive integer types.
const INTEGERS: [&str; 12] = [
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize",
];

/// The primitive floating-point types.
const FLOATS: [&str; 2] = ["f32", "f64"];

/// The names ADR 0011 keeps out of the core: a plane's coordinates, where the core has an inline axis and a block axis.
const PLANAR: [&str; 4] = ["x", "y", "width", "height"];

/// The raw-value pair an axis value is built from a bare integer with and read back out through.
const PAIR: [&str; 2] = ["from_units", "units"];

/// Methods only a floating-point value has.
const FLOAT_METHODS: [&str; 16] = [
    "round",
    "floor",
    "ceil",
    "trunc",
    "fract",
    "sqrt",
    "powf",
    "powi",
    "to_bits",
    "is_nan",
    "is_finite",
    "is_infinite",
    "mul_add",
    "recip",
    "total_cmp",
    "copysign",
];

/// Type names whose value can change behind a shared reference, besides the atomics.
const INTERIOR: [&str; 13] = [
    "Cell",
    "RefCell",
    "UnsafeCell",
    "SyncUnsafeCell",
    "OnceCell",
    "OnceLock",
    "LazyCell",
    "LazyLock",
    "Lazy",
    "Mutex",
    "RwLock",
    "ReentrantMutex",
    "Condvar",
];

/// Whether the type named `name` can change behind a shared reference.
fn interior(name: &str) -> bool {
    INTERIOR.contains(&name) || name.starts_with("Atomic")
}

/// Whether a field, parameter or function named `name` is, by its name, a position or a length on an axis.
fn geometric(name: &str) -> bool {
    name.starts_with("inline")
        || name.starts_with("block")
        || name.ends_with("_extent")
        || name.ends_with("_origin")
        || name == "advance"
}

fn geometric_in(group: &str, name: &str) -> bool {
    geometric(name)
        || (group.starts_with(CORE) && (name.ends_with("_inline") || name.ends_with("_block")))
}

/// The containers a raw integer is still a raw position or length inside.
const WRAPPERS: [&str; 5] = ["Option", "Vec", "Box", "Range", "RangeInclusive"];

/// `ty` without the references, parentheses and invisible groups around it.
fn peeled(ty: &syn::Type) -> &syn::Type {
    if let syn::Type::Reference(reference) = ty {
        return peeled(&reference.elem);
    }
    if let syn::Type::Paren(paren) = ty {
        return peeled(&paren.elem);
    }
    if let syn::Type::Group(group) = ty {
        return peeled(&group.elem);
    }
    ty
}

/// The primitive integer `ty` carries, looking through references, parentheses, arrays, slices, tuples and the containers of `WRAPPERS` around it.
fn raw_integer(ty: &syn::Type) -> Option<String> {
    let bare = peeled(ty);
    if let syn::Type::Array(array) = bare {
        return raw_integer(&array.elem);
    }
    if let syn::Type::Slice(slice) = bare {
        return raw_integer(&slice.elem);
    }
    if let syn::Type::Tuple(tuple) = bare {
        return tuple.elems.iter().find_map(raw_integer);
    }
    let syn::Type::Path(path) = bare else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let last = path.path.segments.last()?;
    let name = last.ident.to_string();
    if path.path.segments.len() == 1 && INTEGERS.contains(&name.as_str()) {
        return Some(name);
    }
    if !WRAPPERS.contains(&name.as_str()) {
        return None;
    }
    let syn::PathArguments::AngleBracketed(arguments) = &last.arguments else {
        return None;
    };
    arguments.args.iter().find_map(|argument| {
        let syn::GenericArgument::Type(inner) = argument else {
            return None;
        };
        raw_integer(inner)
    })
}

/// Whether `ty` is a floating-point type, looking through references and parentheses.
fn float_type(ty: &syn::Type) -> bool {
    let syn::Type::Path(path) = peeled(ty) else {
        return false;
    };
    path.qself.is_none()
        && path.path.segments.len() == 1
        && path
            .path
            .segments
            .first()
            .is_some_and(|segment| FLOATS.iter().any(|float| segment.ident == float))
}

/// The walk over every path segment of a type, keeping the first that names a type with interior mutability.
#[derive(Debug, Default)]
struct Interior(Option<String>);

impl Visit<'_> for Interior {
    fn visit_path_segment(&mut self, segment: &syn::PathSegment) {
        let name = segment.ident.to_string();
        if self.0.is_none() && interior(&name) {
            self.0 = Some(name);
        }
        syn::visit::visit_path_segment(self, segment);
    }
}

/// The first type name in `ty` whose value can change behind a shared reference.
fn interior_type(ty: &syn::Type) -> Option<String> {
    let mut walk = Interior::default();
    walk.visit_type(ty);
    walk.0
}

/// Whether `attributes` make an item test code: `#[test]`, or a `cfg` that names `test`.
fn marks_test(attributes: &[syn::Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        let path = attribute.path();
        if path.is_ident("test") {
            return true;
        }
        let syn::Meta::List(list) = &attribute.meta else {
            return false;
        };
        path.is_ident("cfg") && names_test(&list.tokens)
    })
}

/// Whether `tokens` hold the identifier `test` at any depth.
fn names_test(tokens: &TokenStream) -> bool {
    tokens.clone().into_iter().any(|tree| match tree {
        TokenTree::Ident(ident) => ident == "test",
        TokenTree::Group(group) => names_test(&group.stream()),
        TokenTree::Punct(_) | TokenTree::Literal(_) => false,
    })
}

/// The span of an arm's pattern when it catches every value left: `_`, or a bare binding whose name is not a variant's.
///
/// A guard makes an arm conditional, so `_ if ready` catches nothing on its own and is not one.
fn catch_all(pattern: &syn::Pat) -> Option<Span> {
    if let syn::Pat::Wild(wild) = pattern {
        return Some(wild.underscore_token.span);
    }
    let syn::Pat::Ident(binding) = pattern else {
        return None;
    };
    if binding.subpat.is_some() {
        return None;
    }
    let name = binding.ident.unraw().to_string();
    name.starts_with(|first: char| first.is_lowercase() || first == '_')
        .then(|| binding.ident.span())
}

/// Every name the top of `pattern` gives, through `|`, parentheses, a guard, a reference and a binding's `@`.
fn top_names<'p>(pattern: &'p syn::Pat, found: &mut Vec<Named<'p>>) {
    if let syn::Pat::Or(or) = pattern {
        for case in &or.cases {
            top_names(case, found);
        }
    } else if let syn::Pat::Paren(paren) = pattern {
        top_names(&paren.pat, found);
    } else if let syn::Pat::Guard(guard) = pattern {
        top_names(&guard.pat, found);
    } else if let syn::Pat::Reference(reference) = pattern {
        top_names(&reference.pat, found);
    } else if let syn::Pat::Path(path) = pattern {
        found.push(Named::Path(&path.path));
    } else if let syn::Pat::TupleStruct(tuple) = pattern {
        found.push(Named::Path(&tuple.path));
    } else if let syn::Pat::Struct(structure) = pattern {
        found.push(Named::Path(&structure.path));
    } else if let syn::Pat::Ident(binding) = pattern {
        if let Some((_, inner)) = &binding.subpat {
            top_names(inner, found);
        } else if binding
            .ident
            .unraw()
            .to_string()
            .starts_with(char::is_uppercase)
        {
            found.push(Named::Bare(&binding.ident));
        }
    }
}

/// The segments of `path`, without a raw identifier's `r#`.
fn segments(path: &syn::Path) -> Vec<String> {
    path.segments
        .iter()
        .map(|segment| segment.ident.unraw().to_string())
        .collect()
}

/// The name an `impl` block is for: the last segment of its type.
fn impl_head(ty: &syn::Type) -> String {
    if let syn::Type::Reference(reference) = ty {
        return impl_head(&reference.elem);
    }
    let syn::Type::Path(path) = ty else {
        return String::from("impl");
    };
    path.path.segments.last().map_or_else(
        || String::from("impl"),
        |last| last.ident.unraw().to_string(),
    )
}

/// Whether `tree` is the punctuation `character`.
fn punct(tree: Option<&TokenTree>, character: char) -> bool {
    matches!(tree, Some(TokenTree::Punct(punct)) if punct.as_char() == character)
}

/// The documentation text of `meta` and the line its literal starts on, when it is `doc = "…"`.
fn documentation(meta: &syn::Meta) -> Option<(String, usize)> {
    let syn::Meta::NameValue(pair) = meta else {
        return None;
    };
    if !pair.path.is_ident("doc") {
        return None;
    }
    let syn::Expr::Lit(syn::ExprLit {
        lit: syn::Lit::Str(text),
        ..
    }) = &pair.value
    else {
        return None;
    };
    Some((text.value(), text.span().start().line))
}

/// The documentation text of the attribute whose brackets are `group` and the line its literal starts on, when it is `doc = "…"`.
///
/// Tokens that do not parse as an attribute are not documentation.
fn attribute_documentation(group: &Group) -> Option<(String, usize)> {
    match syn::parse2::<syn::Meta>(group.stream()) {
        Ok(meta) => documentation(&meta),
        Err(_) => None,
    }
}

/// What follows a `§` in documentation.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Cited {
    /// An address written right after it.
    Address(String),
    /// An address written after a space.
    Spaced(String),
    /// Nothing an address begins with: the sign is named, not cited with.
    Sign,
}

/// What `text`, the documentation right after a `§`, cites.
fn cited(text: &str) -> Cited {
    let starts = |rest: &str| rest.starts_with(|first: char| first.is_ascii_alphanumeric());
    if starts(text) {
        Cited::Address(address_after(text))
    } else if let Some(rest) = text.strip_prefix(' ').filter(|rest| starts(rest)) {
        Cited::Spaced(address_after(rest))
    } else {
        Cited::Sign
    }
}

/// The address written at the start of `text`: letters, digits, `.`, `#` and `@`, and after an `@` also `,` and `-`, without the punctuation that ends a sentence.
fn address_after(text: &str) -> String {
    let mut address = String::new();
    let mut cell = false;
    for character in text.chars() {
        let allowed = character.is_ascii_alphanumeric()
            || matches!(character, '.' | '#' | '@')
            || (cell && matches!(character, ',' | '-'));
        if !allowed {
            break;
        }
        cell |= character == '@';
        address.push(character);
    }
    while address.ends_with(['.', ',', '-']) {
        address.pop();
    }
    address
}

/// The walk that records every shape of one file.
struct Walk<'a> {
    /// What the tree declares.
    context: &'a Context,
    /// The crate the file is in.
    group: &'a str,
    /// What the file imports.
    imports: &'a Imports,
    /// The name of each enclosing item, outermost first.
    items: Vec<String>,
    /// The type of each enclosing `impl`, innermost last.
    impls: Vec<String>,
    /// Whether an enclosing item is test code.
    tests: bool,
    /// The names bound to a floating-point value in each enclosing function, innermost last.
    floats: Vec<BTreeSet<String>>,
    /// What was found.
    shapes: Shapes,
}

impl Walk<'_> {
    /// The enclosing items, joined by `::`.
    fn item(&self) -> String {
        self.items.join("::")
    }

    /// Walk into an item named `name` with `attributes`, letting `walk` visit what it holds.
    fn within(
        &mut self,
        name: String,
        attributes: &[syn::Attribute],
        walk: impl FnOnce(&mut Self),
    ) {
        let outer = self.tests;
        self.tests = outer || marks_test(attributes);
        self.items.push(name);
        walk(self);
        self.items.pop();
        self.tests = outer;
    }

    /// Walk into a function whose signature is `signature`, keeping which of its parameters hold a floating-point value.
    fn function(
        &mut self,
        signature: &syn::Signature,
        attributes: &[syn::Attribute],
        walk: impl FnOnce(&mut Self),
    ) {
        let mut floats = BTreeSet::new();
        for input in &signature.inputs {
            let syn::FnArg::Typed(typed) = input else {
                continue;
            };
            if let syn::Pat::Ident(binding) = typed.pat.as_ref() {
                if float_type(&typed.ty) {
                    floats.insert(binding.ident.unraw().to_string());
                }
            }
        }
        self.floats.push(floats);
        self.within(signature.ident.unraw().to_string(), attributes, walk);
        self.floats.pop();
    }

    /// A shape of a register at `span`, in the enclosing items.
    fn site(&self, span: Span, text: String) -> Site {
        Site {
            item: self.item(),
            line: span.start().line,
            text,
        }
    }

    /// Record a writing-mode variant named at `span`.
    fn direction(&mut self, span: Span, text: String) {
        let site = self.site(span, text);
        self.shapes.directions.push(site);
    }

    /// Record a use of the raw-value pair at `span`.
    fn scalar(&mut self, span: Span, text: String) {
        if self.tests {
            return;
        }
        let site = self.site(span, text);
        self.shapes.scalars.push(site);
    }

    /// Record a global static named `name` at `span`, for the reason `why`.
    fn global(&mut self, name: &str, span: Span, why: &str) {
        let mut items = self.items.clone();
        items.push(name.to_owned());
        self.shapes.statics.push(Site {
            item: items.join("::"),
            line: span.start().line,
            text: format!("`{name}`, {why}"),
        });
    }

    /// Record a floating-point shape at `span`.
    fn float(&mut self, span: Span, text: String) {
        self.shapes.floats.push(Spot {
            line: span.start().line,
            text,
            test: self.tests,
        });
    }

    /// Record a raw integer under a geometric name at `span`.
    fn geometry(&mut self, span: Span, text: String) {
        self.shapes.geometry.push(Spot {
            line: span.start().line,
            text,
            test: self.tests,
        });
    }

    /// Record a planar name declared at `span`.
    fn planar(&mut self, span: Span, text: String) {
        self.shapes.planar.push(Spot {
            line: span.start().line,
            text,
            test: self.tests,
        });
    }

    /// Whether `expression` is a bare name the enclosing function bound to a floating-point value, and which name.
    fn float_binding(&self, expression: &syn::Expr) -> Option<String> {
        let syn::Expr::Path(path) = expression else {
            return None;
        };
        let name = path.path.get_ident()?.unraw().to_string();
        self.floats
            .last()
            .is_some_and(|names| names.contains(&name))
            .then_some(name)
    }

    /// Record the parameters and the return of `signature` that carry a raw integer under a geometric name, and a function with a planar name.
    fn signature_geometry(&mut self, signature: &syn::Signature) {
        let function = signature.ident.unraw().to_string();
        for input in &signature.inputs {
            let syn::FnArg::Typed(typed) = input else {
                continue;
            };
            let syn::Pat::Ident(binding) = typed.pat.as_ref() else {
                continue;
            };
            let name = binding.ident.unraw().to_string();
            if let Some(integer) =
                raw_integer(&typed.ty).filter(|_| geometric_in(self.group, &name))
            {
                self.geometry(
                    binding.ident.span(),
                    format!("parameter `{name}` of `fn {function}` is a raw `{integer}`"),
                );
            }
        }
        if let syn::ReturnType::Type(_, output) = &signature.output {
            if let Some(integer) =
                raw_integer(output).filter(|_| geometric_in(self.group, &function))
            {
                self.geometry(
                    signature.ident.span(),
                    format!("`fn {function}` returns a raw `{integer}`"),
                );
            }
        }
        if PLANAR.contains(&function.as_str()) {
            self.planar(signature.ident.span(), format!("`fn {function}`"));
        }
    }

    /// Record every `§` of the documentation `text`, whose first line is `line`, that cites something.
    fn documentation(&mut self, text: &str, line: usize) {
        for (offset, _) in text.match_indices('§') {
            let before = text.get(..offset).unwrap_or_default();
            let after = text
                .get(offset..)
                .and_then(|sign| sign.strip_prefix('§'))
                .unwrap_or_default();
            let cited = cited(after);
            if cited != Cited::Sign {
                if let Some(at) = line.checked_add(before.matches('\n').count()) {
                    self.shapes.citations.push((at, cited));
                }
            }
        }
    }

    /// The crate, the enum and the variant a name in a pattern stands for, when it names a variant this workspace declares.
    fn resolve(&self, named: &Named<'_>) -> Option<(String, String, String)> {
        match named {
            Named::Path(path) => self.resolve_path(&segments(path)),
            Named::Bare(ident) => {
                let variant = ident.unraw().to_string();
                if let Some(full) = self.imports.names.get(&variant) {
                    return self.resolve_path(full);
                }
                self.imports.globs.iter().find_map(|glob| {
                    let mut full = glob.clone();
                    full.push(variant.clone());
                    self.resolve_path(&full)
                })
            },
        }
    }

    /// The crate, the enum and the variant the path `segments` names, when it names a variant this workspace declares.
    fn resolve_path(&self, segments: &[String]) -> Option<(String, String, String)> {
        let (variant, rest) = segments.split_last()?;
        let Some((enumeration, qualifier)) = rest.split_last() else {
            let full = self.imports.names.get(variant)?;
            return (full.len() > 1).then(|| self.resolve_path(full)).flatten();
        };
        let (enumeration, group) = if enumeration == "Self" {
            (self.impls.last()?.clone(), Some(self.group.to_owned()))
        } else {
            let group = match qualifier.first() {
                Some(first) => self.origin(first, 0),
                None => self.origin_of_enum(enumeration),
            };
            (enumeration.clone(), group)
        };
        let group = group?;
        self.context
            .variants(&group, &enumeration)
            .is_some_and(|variants| variants.contains(variant))
            .then(|| (group, enumeration, variant.clone()))
    }

    /// The crate a path beginning with `first` is in, when it is one of this workspace's.
    fn origin(&self, first: &str, depth: usize) -> Option<String> {
        if ["crate", "self", "super", "Self"].contains(&first) {
            return Some(self.group.to_owned());
        }
        if let Some(library) = self.context.crates.get(first) {
            return Some(library.clone());
        }
        if let Some(full) = self.imports.names.get(first) {
            let head = full.first()?;
            let deeper = depth
                .checked_add(1)
                .filter(|_| head != first && depth < MAX_IMPORT_ORIGIN_DEPTH)?;
            return self.origin(head, deeper);
        }
        self.context
            .modules
            .get(self.group)
            .is_some_and(|modules| modules.contains(first))
            .then(|| self.group.to_owned())
    }

    /// The crate an enum written by its bare name is from, when it is one of this workspace's.
    fn origin_of_enum(&self, enumeration: &str) -> Option<String> {
        if let Some(full) = self.imports.names.get(enumeration) {
            let head = full.first()?;
            return (full.len() > 1).then(|| self.origin(head, 0)).flatten();
        }
        if self.context.variants(self.group, enumeration).is_some() {
            return Some(self.group.to_owned());
        }
        self.imports.globs.iter().find_map(|glob| {
            let group = self.origin(glob.first()?, 0)?;
            self.context
                .variants(&group, enumeration)
                .is_some()
                .then_some(group)
        })
    }

    /// Record `matching` if its arms name an enum of this workspace and one of them catches every value left.
    fn catching(&mut self, matching: &syn::ExprMatch) {
        let mut over: Option<(String, String)> = None;
        let mut named = BTreeSet::new();
        let mut arms = Vec::new();
        for arm in &matching.arms {
            if let Some(span) = catch_all(&arm.pat) {
                arms.push(span.start().line);
                continue;
            }
            let mut given = Vec::new();
            top_names(&arm.pat, &mut given);
            for name in &given {
                let Some((group, enumeration, variant)) = self.resolve(name) else {
                    continue;
                };
                let target = (group, enumeration);
                if over.is_none() {
                    over = Some(target.clone());
                }
                if over.as_ref() == Some(&target) {
                    named.insert(variant);
                }
            }
        }
        let Some((group, over)) = over else {
            return;
        };
        if arms.is_empty() {
            return;
        }
        let item = self.item();
        self.shapes.matches.push(Catching {
            item,
            group,
            over,
            named,
            arms,
        });
    }

    /// Record every shape written in `tokens`, a stream `syn` left unparsed, as rustc will read it once the macro expands.
    fn tokens(&mut self, tokens: &TokenStream) {
        let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
        let mut skip = 0_usize;
        for (at, tree) in trees.iter().enumerate() {
            if let Some(left) = skip.checked_sub(1) {
                skip = left;
                continue;
            }
            let back = |steps: usize| at.checked_sub(steps).and_then(|before| trees.get(before));
            match tree {
                TokenTree::Ident(ident) => skip = self.ident_tokens(ident, &trees, at),
                TokenTree::Literal(literal) => {
                    if let syn::Lit::Float(float) = syn::Lit::new(literal.clone()) {
                        self.float(
                            literal.span(),
                            format!(
                                "`{digits}{suffix}`, a floating-point literal",
                                digits = float.base10_digits(),
                                suffix = float.suffix()
                            ),
                        );
                    }
                },
                TokenTree::Group(group) => {
                    let attribute = group.delimiter() == Delimiter::Bracket
                        && (punct(back(1), '#')
                            || (punct(back(1), '!')
                                && punct(back(INNER_ATTRIBUTE_HASH_LOOKBEHIND), '#')));
                    let documented = attribute.then(|| attribute_documentation(group)).flatten();
                    match documented {
                        Some((text, line)) => self.documentation(&text, line),
                        None => self.tokens(&group.stream()),
                    }
                },
                TokenTree::Punct(_) => {},
            }
        }
    }

    /// Record every shape the tokens from `ident`, at `at` in `trees`, write; return how many of the tokens after it are read with it.
    fn ident_tokens(&mut self, ident: &syn::Ident, trees: &[TokenTree], at: usize) -> usize {
        let from = trees.get(at..).unwrap_or_default();
        let back = |steps: usize| at.checked_sub(steps).and_then(|before| trees.get(before));
        let ahead = |steps: usize| from.get(steps);
        let name = ident.unraw().to_string();
        if self.context.directions.contains(&name) {
            self.direction(ident.span(), format!("`{name}`"));
        }
        let called = matches!(ahead(1), Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Parenthesis);
        let method = punct(back(1), '.') && called;
        let associated = punct(back(1), ':')
            && punct(back(ASSOCIATED_PATH_FIRST_COLON_LOOKBEHIND), ':')
            && !punct(ahead(1), ':');
        if PAIR.contains(&name.as_str()) && (method || associated) {
            let written = if method {
                format!("`.{name}()`")
            } else {
                format!("`::{name}`")
            };
            self.scalar(ident.span(), written);
        }
        if let (true, Some(TokenTree::Ident(target))) = (name == "as", ahead(1)) {
            if FLOATS.iter().any(|float| target == float) {
                self.float(target.span(), format!("a cast to `{target}`"));
            }
        }
        if FLOATS.contains(&name.as_str())
            && punct(ahead(1), ':')
            && punct(ahead(PATH_SECOND_COLON_OFFSET), ':')
        {
            self.float(ident.span(), format!("`{name}::…`, a floating-point path"));
        }
        if name == "static" {
            return self.static_tokens(from.get(1..).unwrap_or_default());
        }
        if name == "thread_local" && punct(ahead(1), '!') {
            if let Some(TokenTree::Group(group)) = ahead(MACRO_ARGUMENT_GROUP_OFFSET) {
                self.thread_local(&group.stream());
                return MACRO_ARGUMENT_GROUP_OFFSET;
            }
        }
        0
    }

    /// Record the static declared by `rest`, the tokens just past a `static`, when it is global state; return how many of them are read with it.
    fn static_tokens(&mut self, rest: &[TokenTree]) -> usize {
        let mutable = matches!(rest.first(), Some(TokenTree::Ident(word)) if word == "mut");
        let declaration = if mutable {
            rest.get(1..).unwrap_or_default()
        } else {
            rest
        };
        let Some(TokenTree::Ident(name)) = declaration.first() else {
            return 0;
        };
        let (written, span) = (name.unraw().to_string(), name.span());
        if mutable {
            self.global(&written, span, "a `static mut`");
            return MUTABLE_STATIC_PREFIX_TOKENS;
        }
        let declared = declaration
            .iter()
            .take_while(|tree| !punct(Some(tree), '=') && !punct(Some(tree), ';'))
            .find_map(|tree| match tree {
                TokenTree::Ident(word) if interior(&word.to_string()) => Some(word.to_string()),
                TokenTree::Ident(_)
                | TokenTree::Group(_)
                | TokenTree::Punct(_)
                | TokenTree::Literal(_) => None,
            });
        if let Some(declared) = declared {
            self.global(&written, span, &format!("a `static` of a `{declared}`"));
        }
        0
    }

    /// Record every static a `thread_local!` declares in `tokens`.
    fn thread_local(&mut self, tokens: &TokenStream) {
        let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
        let mut previous: Option<&TokenTree> = None;
        for tree in &trees {
            let declared = matches!(previous, Some(TokenTree::Ident(word)) if word == "static");
            if let (true, TokenTree::Ident(name)) = (declared, tree) {
                self.global(
                    &name.unraw().to_string(),
                    name.span(),
                    "declared by `thread_local!`",
                );
            }
            previous = Some(tree);
        }
    }
}

impl Visit<'_> for Walk<'_> {
    fn visit_item_mod(&mut self, item: &syn::ItemMod) {
        self.within(item.ident.unraw().to_string(), &item.attrs, |walk| {
            syn::visit::visit_item_mod(walk, item);
        });
    }

    fn visit_item_impl(&mut self, item: &syn::ItemImpl) {
        let head = impl_head(&item.self_ty);
        self.impls.push(head.clone());
        self.within(head, &item.attrs, |walk| {
            syn::visit::visit_item_impl(walk, item);
        });
        self.impls.pop();
    }

    fn visit_item_trait(&mut self, item: &syn::ItemTrait) {
        self.within(item.ident.unraw().to_string(), &item.attrs, |walk| {
            syn::visit::visit_item_trait(walk, item);
        });
    }

    fn visit_item_fn(&mut self, item: &syn::ItemFn) {
        self.function(&item.sig, &item.attrs, |walk| {
            syn::visit::visit_item_fn(walk, item);
        });
    }

    fn visit_impl_item_fn(&mut self, item: &syn::ImplItemFn) {
        self.function(&item.sig, &item.attrs, |walk| {
            syn::visit::visit_impl_item_fn(walk, item);
        });
    }

    fn visit_trait_item_fn(&mut self, item: &syn::TraitItemFn) {
        self.function(&item.sig, &item.attrs, |walk| {
            syn::visit::visit_trait_item_fn(walk, item);
        });
    }

    fn visit_item_const(&mut self, item: &syn::ItemConst) {
        self.within(item.ident.unraw().to_string(), &item.attrs, |walk| {
            syn::visit::visit_item_const(walk, item);
        });
    }

    fn visit_impl_item_const(&mut self, item: &syn::ImplItemConst) {
        self.within(item.ident.unraw().to_string(), &item.attrs, |walk| {
            syn::visit::visit_impl_item_const(walk, item);
        });
    }

    fn visit_trait_item_const(&mut self, item: &syn::TraitItemConst) {
        self.within(item.ident.unraw().to_string(), &item.attrs, |walk| {
            syn::visit::visit_trait_item_const(walk, item);
        });
    }

    fn visit_item_static(&mut self, item: &syn::ItemStatic) {
        let name = item.ident.unraw().to_string();
        if let syn::StaticMutability::Mut(_) = item.mutability {
            self.global(&name, item.ident.span(), "a `static mut`");
        } else if let Some(written) = interior_type(&item.ty) {
            self.global(
                &name,
                item.ident.span(),
                &format!("a `static` of a `{written}`"),
            );
        }
        self.within(name, &item.attrs, |walk| {
            syn::visit::visit_item_static(walk, item);
        });
    }

    fn visit_item_struct(&mut self, item: &syn::ItemStruct) {
        self.within(item.ident.unraw().to_string(), &item.attrs, |walk| {
            syn::visit::visit_item_struct(walk, item);
        });
    }

    fn visit_item_enum(&mut self, item: &syn::ItemEnum) {
        self.within(item.ident.unraw().to_string(), &item.attrs, |walk| {
            syn::visit::visit_item_enum(walk, item);
        });
    }

    fn visit_item_union(&mut self, item: &syn::ItemUnion) {
        self.within(item.ident.unraw().to_string(), &item.attrs, |walk| {
            syn::visit::visit_item_union(walk, item);
        });
    }

    fn visit_item_type(&mut self, item: &syn::ItemType) {
        self.within(item.ident.unraw().to_string(), &item.attrs, |walk| {
            syn::visit::visit_item_type(walk, item);
        });
    }

    fn visit_item_macro(&mut self, item: &syn::ItemMacro) {
        match &item.ident {
            Some(name) => self.within(name.unraw().to_string(), &item.attrs, |walk| {
                syn::visit::visit_item_macro(walk, item);
            }),
            None => syn::visit::visit_item_macro(self, item),
        }
    }

    fn visit_signature(&mut self, signature: &syn::Signature) {
        self.signature_geometry(signature);
        syn::visit::visit_signature(self, signature);
    }

    fn visit_field(&mut self, field: &syn::Field) {
        if let Some(ident) = &field.ident {
            let name = ident.unraw().to_string();
            if let Some(integer) =
                raw_integer(&field.ty).filter(|_| geometric_in(self.group, &name))
            {
                self.geometry(ident.span(), format!("field `{name}` is a raw `{integer}`"));
            }
            if PLANAR.contains(&name.as_str()) {
                self.planar(ident.span(), format!("field `{name}`"));
            }
        }
        syn::visit::visit_field(self, field);
    }

    fn visit_pat_ident(&mut self, binding: &syn::PatIdent) {
        let name = binding.ident.unraw().to_string();
        if PLANAR.contains(&name.as_str()) {
            self.planar(binding.ident.span(), format!("binding `{name}`"));
        }
        if binding.subpat.is_none() && self.context.directions.contains(&name) {
            self.direction(binding.ident.span(), format!("`{name}`"));
        }
        syn::visit::visit_pat_ident(self, binding);
    }

    fn visit_path(&mut self, path: &syn::Path) {
        if let Some(last) = path.segments.last() {
            if self
                .context
                .directions
                .contains(&last.ident.unraw().to_string())
            {
                self.direction(last.ident.span(), format!("`{}`", path_text(path)));
            }
        }
        syn::visit::visit_path(self, path);
    }

    fn visit_use_name(&mut self, name: &syn::UseName) {
        let written = name.ident.unraw().to_string();
        if self.context.directions.contains(&written) {
            self.direction(name.ident.span(), format!("`use …::{written}`"));
        }
        syn::visit::visit_use_name(self, name);
    }

    fn visit_use_rename(&mut self, rename: &syn::UseRename) {
        let written = rename.ident.unraw().to_string();
        if self.context.directions.contains(&written) {
            self.direction(
                rename.ident.span(),
                format!("`use …::{written} as {}`", rename.rename),
            );
        }
        syn::visit::visit_use_rename(self, rename);
    }

    fn visit_expr_path(&mut self, expression: &syn::ExprPath) {
        let written = segments(&expression.path);
        let text = path_text(&expression.path);
        let paired = written
            .last()
            .is_some_and(|last| PAIR.contains(&last.as_str()));
        if let (true, Some(last)) = (paired && written.len() > 1, expression.path.segments.last()) {
            self.scalar(last.ident.span(), format!("`{text}`"));
        }
        let floating = written
            .first()
            .is_some_and(|first| FLOATS.contains(&first.as_str()));
        if let (true, Some(first)) = (
            floating && written.len() > 1,
            expression.path.segments.first(),
        ) {
            self.float(
                first.ident.span(),
                format!("`{text}`, a floating-point path"),
            );
        }
        syn::visit::visit_expr_path(self, expression);
    }

    fn visit_expr_method_call(&mut self, call: &syn::ExprMethodCall) {
        let method = call.method.unraw().to_string();
        if PAIR.contains(&method.as_str()) {
            self.scalar(call.method.span(), format!("`.{method}()`"));
        }
        if let Some(name) = self.float_binding(&call.receiver) {
            self.float(
                call.method.span(),
                format!("`{name}.{method}()` on the floating-point `{name}`"),
            );
        } else if FLOAT_METHODS.contains(&method.as_str()) {
            self.float(
                call.method.span(),
                format!("`.{method}()`, a floating-point method"),
            );
        }
        syn::visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_cast(&mut self, cast: &syn::ExprCast) {
        if float_type(&cast.ty) {
            self.float(cast.as_token.span, String::from("a cast to floating point"));
        }
        syn::visit::visit_expr_cast(self, cast);
    }

    fn visit_expr_binary(&mut self, binary: &syn::ExprBinary) {
        let arithmetic = matches!(
            binary.op,
            syn::BinOp::Add(_)
                | syn::BinOp::Sub(_)
                | syn::BinOp::Mul(_)
                | syn::BinOp::Div(_)
                | syn::BinOp::Rem(_)
                | syn::BinOp::AddAssign(_)
                | syn::BinOp::SubAssign(_)
                | syn::BinOp::MulAssign(_)
                | syn::BinOp::DivAssign(_)
                | syn::BinOp::RemAssign(_)
        );
        let operand = self
            .float_binding(&binary.left)
            .map(|name| (name, &binary.left))
            .or_else(|| {
                self.float_binding(&binary.right)
                    .map(|name| (name, &binary.right))
            });
        if let (true, Some((name, side))) = (arithmetic, operand) {
            let span = if let syn::Expr::Path(path) = side.as_ref() {
                path.path
                    .segments
                    .first()
                    .map_or_else(Span::call_site, |first| first.ident.span())
            } else {
                Span::call_site()
            };
            self.float(span, format!("arithmetic on the floating-point `{name}`"));
        }
        syn::visit::visit_expr_binary(self, binary);
    }

    fn visit_expr_unary(&mut self, unary: &syn::ExprUnary) {
        if let (syn::UnOp::Neg(minus), Some(name)) = (&unary.op, self.float_binding(&unary.expr)) {
            self.float(
                minus.span,
                format!("the negation of the floating-point `{name}`"),
            );
        }
        syn::visit::visit_expr_unary(self, unary);
    }

    fn visit_lit_float(&mut self, literal: &syn::LitFloat) {
        self.float(
            literal.span(),
            format!(
                "`{digits}{suffix}`, a floating-point literal",
                digits = literal.base10_digits(),
                suffix = literal.suffix()
            ),
        );
        syn::visit::visit_lit_float(self, literal);
    }

    fn visit_local(&mut self, local: &syn::Local) {
        let (pattern, floating) = if let syn::Pat::Type(typed) = &local.pat {
            (typed.pat.as_ref(), float_type(&typed.ty))
        } else {
            (&local.pat, false)
        };
        let bound = if let syn::Pat::Ident(binding) = pattern {
            Some((binding.ident.unraw().to_string(), floating))
        } else {
            None
        };
        syn::visit::visit_local(self, local);
        if let (Some((name, float)), Some(names)) = (bound, self.floats.last_mut()) {
            if float {
                names.insert(name);
            } else {
                names.remove(&name);
            }
        }
    }

    fn visit_expr_closure(&mut self, closure: &syn::ExprClosure) {
        for input in &closure.inputs {
            let syn::Pat::Type(typed) = input else {
                continue;
            };
            if let (syn::Pat::Ident(binding), Some(names)) =
                (typed.pat.as_ref(), self.floats.last_mut())
            {
                if float_type(&typed.ty) {
                    names.insert(binding.ident.unraw().to_string());
                }
            }
        }
        syn::visit::visit_expr_closure(self, closure);
    }

    fn visit_expr_match(&mut self, matching: &syn::ExprMatch) {
        self.catching(matching);
        syn::visit::visit_expr_match(self, matching);
    }

    fn visit_attribute(&mut self, attribute: &syn::Attribute) {
        if let Some((text, line)) = documentation(&attribute.meta) {
            self.documentation(&text, line);
        }
        syn::visit::visit_attribute(self, attribute);
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        let thread_local = invocation
            .path
            .segments
            .last()
            .is_some_and(|last| last.ident == "thread_local");
        if thread_local {
            self.thread_local(&invocation.tokens);
        } else {
            self.tokens(&invocation.tokens);
        }
        syn::visit::visit_macro(self, invocation);
    }
}

/// A register beside the sources: the places one kind is permitted, and the ceiling on how many.
#[derive(Debug, Clone, Copy)]
struct Register {
    /// The kind it permits.
    kind: Kind,
    /// Its repository path.
    path: &'static str,
    /// The repository path of its ceiling.
    ceiling: &'static str,
    /// The name of the array of tables its rows are.
    table: &'static str,
    /// A field that is part of what a row names, besides `file` and `item`.
    detail: Option<&'static str>,
    /// The field saying how many times the place holds the shape, when it may hold it more than once.
    count: Option<&'static str>,
    /// Every other field a row must have.
    fields: &'static [&'static str],
    /// What the shape is called, counted.
    noun: &'static str,
}

/// The direction-site register.
const DIRECTION_SITES: Register = Register {
    kind: Kind::DirectionSite,
    path: "docs/direction-sites.toml",
    ceiling: "xtask/ceilings/direction-sites.txt",
    table: "site",
    detail: None,
    count: Some("names"),
    fields: &["kind", "rule"],
    noun: "writing-mode variant(s)",
};

/// The scalar-site register.
const SCALAR_SITES: Register = Register {
    kind: Kind::ScalarSite,
    path: "docs/scalar-sites.toml",
    ceiling: "xtask/ceilings/scalar-sites.txt",
    table: "site",
    detail: None,
    count: Some("uses"),
    fields: &["reason"],
    noun: "use(s) of the raw-value pair",
};

/// The global-state register.
const GLOBAL_STATE: Register = Register {
    kind: Kind::GlobalState,
    path: "docs/global-state.toml",
    ceiling: "xtask/ceilings/global-state.txt",
    table: "static",
    detail: None,
    count: None,
    fields: &["reason"],
    noun: "global static(s)",
};

/// The register of catch-all arms not yet named out.
const WILDCARD_WAIVERS: Register = Register {
    kind: Kind::WildcardOverOurOwn,
    path: "docs/wildcard-waivers.toml",
    ceiling: "xtask/ceilings/wildcard-waivers.txt",
    table: "waiver",
    detail: Some("over"),
    count: Some("arms"),
    fields: &[],
    noun: "catch-all arm(s)",
};

/// One row of a register.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    /// The line its table header is on.
    line: usize,
    /// Every field it writes, by name.
    values: BTreeMap<String, String>,
    /// How many times the place it names may hold the shape.
    count: usize,
}

impl Row {
    /// The value of the field `name`, empty when it has none.
    fn value(&self, name: &str) -> &str {
        self.values.get(name).map_or("", String::as_str)
    }

    /// What the row names: its file, its item, and its detail when the register has one.
    fn key(&self, register: &Register) -> Key {
        Key {
            file: self.value("file").to_owned(),
            item: self.value("item").to_owned(),
            detail: register
                .detail
                .map_or_else(String::new, |detail| self.value(detail).to_owned()),
        }
    }
}

/// A place a register names.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    /// The file.
    file: String,
    /// The items around the shape, joined by `::`, empty at the top of the file.
    item: String,
    /// What else the place is told apart by, such as the enum a catch-all is over.
    detail: String,
}

impl Key {
    /// The place as a person reads it: `file::item`, then ` over detail` when there is one.
    fn place(&self) -> String {
        let mut place = self.file.clone();
        if !self.item.is_empty() {
            place.push_str("::");
            place.push_str(&self.item);
        }
        if !self.detail.is_empty() {
            place.push_str(" over ");
            place.push_str(&self.detail);
        }
        place
    }
}

/// One occurrence a register's rule found.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Occurrence {
    /// The line it is on.
    line: usize,
    /// What it is.
    text: String,
}

/// What a register's rule found, by the place a row would name.
type Measured = BTreeMap<Key, Vec<Occurrence>>;

/// Read the rows of `register` from `text`.
///
/// # Errors
///
/// One message per line that is neither a comment, the table header, nor a field of the register written as a one-line string, or as a count above zero for the count field; per field written twice in a row; and per row missing a field.
fn parse_register(register: &Register, text: &str) -> Result<Vec<Row>, Vec<String>> {
    let header = format!("[[{}]]", register.table);
    let mut rows: Vec<Row> = Vec::new();
    let mut errors = Vec::new();
    for (number, raw) in (1_usize..).zip(text.lines()) {
        let line = shared::before_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line == header {
            rows.push(Row {
                line: number,
                values: BTreeMap::new(),
                count: 1,
            });
            continue;
        }
        let at = format!("{path}:{number}", path = register.path);
        let Some((name, value)) = line.split_once('=') else {
            errors.push(format!(
                "{at}: is neither a comment, `{header}`, nor a field: {line}"
            ));
            continue;
        };
        let (name, value) = (name.trim(), value.trim());
        let Some(row) = rows.last_mut() else {
            errors.push(format!("{at}: a field before the first `{header}`"));
            continue;
        };
        if let Err(error) = write_field(register, row, name, value) {
            errors.push(format!("{at}: {error}"));
        }
    }
    let required: Vec<&str> = ["file", "item"]
        .into_iter()
        .chain(register.detail)
        .chain(register.count)
        .chain(register.fields.iter().copied())
        .collect();
    for row in &rows {
        for name in &required {
            if !row.values.contains_key(*name) {
                errors.push(format!(
                    "{path}:{line}: this `{header}` has no `{name}`",
                    path = register.path,
                    line = row.line
                ));
            }
        }
    }
    if errors.is_empty() {
        Ok(rows)
    } else {
        Err(errors)
    }
}

/// Why a field cannot be written into a row of a register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FieldRefusal<'a> {
    /// The count field, with the value written for it, which is not a count above zero.
    NotACount(&'a str, &'a str),
    /// A field whose value is not a one-line string.
    NotAString(&'a str),
    /// A name that is not a field of the register's table, and that table.
    NotAField(&'a str, &'static str),
    /// A field the row already writes.
    Twice(&'a str),
}

impl fmt::Display for FieldRefusal<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotACount(name, value) => write!(
                formatter,
                "`{name}` is a count above zero, and this is `{value}`"
            ),
            Self::NotAString(name) => write!(formatter, "`{name}` is a one-line string"),
            Self::NotAField(name, table) => {
                write!(formatter, "`{name}` is not a field of `[[{table}]]`")
            },
            Self::Twice(name) => write!(formatter, "`{name}` is written twice in one row"),
        }
    }
}

/// Write the field `name = value` into `row`, a row of `register`, and its count into the row's count when it is the count field.
///
/// # Errors
///
/// What is wrong with the field, to follow its place: it is not a field of the register, its value is neither a one-line string nor, for the count field, a count above zero, or `row` already writes it.
fn write_field<'a>(
    register: &Register,
    row: &mut Row,
    name: &'a str,
    value: &'a str,
) -> Result<(), FieldRefusal<'a>> {
    let written = if register.count == Some(name) {
        match value.parse::<usize>() {
            Ok(count) if count > 0 => {
                row.count = count;
                value
            },
            _ => return Err(FieldRefusal::NotACount(name, value)),
        }
    } else if name == "file"
        || name == "item"
        || register.detail == Some(name)
        || register.fields.contains(&name)
    {
        shared::basic_string(value).ok_or(FieldRefusal::NotAString(name))?
    } else {
        return Err(FieldRefusal::NotAField(name, register.table));
    };
    if row
        .values
        .insert(name.to_owned(), written.to_owned())
        .is_some()
    {
        return Err(FieldRefusal::Twice(name));
    }
    Ok(())
}

/// The rows of `register` under `root`, none when the file is missing.
///
/// # Errors
///
/// The file cannot be read, or does not parse.
fn read_register(register: &Register, root: &Path) -> io::Result<Vec<Row>> {
    let text = optional(&root.join(register.path))?;
    parse_register(register, &text)
        .map_err(|errors| io::Error::new(io::ErrorKind::InvalidData, errors.join("\n")))
}

/// The number the ceiling of `register` holds and the line it is on, or zero on the first line when the file is missing.
///
/// # Errors
///
/// The file cannot be read, or holds anything but comments and one number.
fn read_ceiling(register: &Register, root: &Path) -> io::Result<(usize, usize)> {
    let text = optional(&root.join(register.ceiling))?;
    let mut found = None;
    for (number, raw) in (1_usize..).zip(text.lines()) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match (found, line.parse::<usize>()) {
            (None, Ok(value)) => found = Some((value, number)),
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "{path}: holds comment lines and one number, and `{line}` is not that",
                        path = register.ceiling
                    ),
                ));
            },
        }
    }
    Ok(found.unwrap_or((0, 1)))
}

/// What the rows of `register` permit at each place, and what they say about `measured`, the occurrences found at each place: a place named twice, a row permitting more than its place holds, and a row naming a file the repository does not hold.
///
/// A row whose file is not in the tree is held only to its file existing, because a tree read for a fixture holds one file and the register describes the repository.
/// For the same reason a row is not held to a file of the tree whose text is not the text on disk: that file stands in for the one at its path, as a fixture that names a real path does.
///
/// # Errors
///
/// Whether a row's file exists cannot be read.
fn rows_held(
    register: &Register,
    rows: &[Row],
    measured: &Measured,
    tree: &Tree<'_>,
) -> io::Result<(BTreeMap<Key, usize>, Vec<Finding>)> {
    let mut found = Vec::new();
    let at_row = |row: &Row, message: String| Finding {
        file: register.path.to_owned(),
        line: row.line,
        kind: register.kind,
        message,
    };
    let mut permitted: BTreeMap<Key, usize> = BTreeMap::new();
    for row in rows {
        let key = row.key(register);
        if permitted.insert(key.clone(), row.count).is_some() {
            found.push(at_row(row, format!("a second row for {}", key.place())));
            continue;
        }
        let source = tree.sources.iter().find(|source| source.path == key.file);
        if let Some(source) = source {
            if stands_in(tree.root, source) {
                continue;
            }
            let holds = measured.get(&key).map_or(0, Vec::len);
            if holds < row.count {
                found.push(at_row(
                    row,
                    format!(
                        "permits {count} {noun} in {place}, which holds {holds}; lower the row to \
                         what it holds or remove it, and lower {ceiling} with it",
                        count = row.count,
                        noun = register.noun,
                        place = key.place(),
                        ceiling = register.ceiling
                    ),
                ));
            }
        } else if !holds_file(&tree.root.join(&key.file))? {
            found.push(at_row(
                row,
                format!(
                    "names {file}, which the repository does not hold; remove the row and lower \
                     {ceiling}",
                    file = key.file,
                    ceiling = register.ceiling
                ),
            ));
        }
    }
    Ok((permitted, found))
}

/// Whether `path` is a file.
///
/// # Errors
///
/// Its metadata cannot be read for a reason other than there being nothing at `path`.
fn holds_file(path: &Path) -> io::Result<bool> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(false)
        },
        Err(error) => Err(error),
    }
}

/// Every occurrence of `measured` at a place that holds more than `register` permits there.
fn occurrences_held(
    register: &Register,
    permitted: &BTreeMap<Key, usize>,
    measured: &Measured,
) -> Vec<Finding> {
    let mut found = Vec::new();
    for (key, occurrences) in measured {
        let allowed = permitted.get(key).copied().unwrap_or(0);
        if occurrences.len() <= allowed {
            continue;
        }
        found.extend(occurrences.iter().map(|occurrence| Finding {
            file: key.file.clone(),
            line: occurrence.line,
            kind: register.kind,
            message: format!(
                "{text}: {place} holds {holds} {noun}, and {path} permits {allowed}",
                text = occurrence.text,
                place = key.place(),
                holds = occurrences.len(),
                noun = register.noun,
                path = register.path
            ),
        }));
    }
    found
}

/// The finding of the ceiling of `register`, `ceiling` with the line it is on, when it is not the total the rows permit.
///
/// Rows that permit more in all than a `usize` counts have a total no ceiling holds.
fn total_held(register: &Register, rows: &[Row], ceiling: (usize, usize)) -> Option<Finding> {
    let (value, line) = ceiling;
    let total = match rows
        .iter()
        .try_fold(0_usize, |total, row| total.checked_add(row.count))
    {
        Some(total) if total == value => return None,
        Some(total) => total.to_string(),
        None => format!("more than {}", usize::MAX),
    };
    Some(Finding {
        file: register.ceiling.to_owned(),
        line,
        kind: register.kind,
        message: format!(
            "holds {value}, and {path} permits {total} {noun} in all; the two move together",
            path = register.path,
            noun = register.noun
        ),
    })
}

/// Whether `source` stands in for a different file at its path under `root`: one the repository holds with other text.
fn stands_in(root: &Path, source: &Source) -> bool {
    fs::read_to_string(root.join(&source.path)).is_ok_and(|text| text != source.text)
}

/// Read `register` and its ceiling under the tree's root, and hold `measured` to them.
///
/// # Errors
///
/// Either file cannot be read, or does not parse.
fn held(
    register: &Register,
    tree: &Tree<'_>,
    measured: &Measured,
) -> io::Result<(Vec<Row>, Vec<Finding>)> {
    let rows = read_register(register, tree.root)?;
    let ceiling = read_ceiling(register, tree.root)?;
    let (permitted, mut found) = rows_held(register, &rows, measured, tree)?;
    found.extend(occurrences_held(register, &permitted, measured));
    found.extend(total_held(register, &rows, ceiling));
    Ok((rows, found))
}

/// Add `sites` of the file at `path` to the places a register names.
fn places(path: &str, sites: &[Site], measured: &mut Measured) {
    for site in sites {
        measured
            .entry(Key {
                file: path.to_owned(),
                item: site.item.clone(),
                detail: String::new(),
            })
            .or_default()
            .push(Occurrence {
                line: site.line,
                text: site.text.clone(),
            });
    }
}

/// Every `direction-site` finding: a writing-mode variant named in the handwritten core outside the items `docs/direction-sites.toml` lists, and every row of it that does not hold.
///
/// A row is a `rule` site, which reads a rule `spec/derived/rules.tsv` marks direction-conditional, or a `mapping`, which maps the two axes onto a writing mode as the section it names describes.
fn direction_sites(
    tree: &Tree<'_>,
    surveys: &[Survey<'_>],
    inventory: &Inventory,
) -> io::Result<Vec<Finding>> {
    let register = &DIRECTION_SITES;
    let mut measured = Measured::new();
    for survey in surveys
        .iter()
        .filter(|survey| handwritten_core(survey.path()))
    {
        places(survey.path(), &survey.shapes.directions, &mut measured);
    }
    let (rows, mut found) = held(register, tree, &measured)?;
    for row in &rows {
        let rule = row.value("rule");
        let message = match row.value("kind") {
            "rule" if inventory.conditional.contains(rule) => None,
            "rule" => Some(format!(
                "a `rule` site reads a rule {RULES} marks direction-conditional, and it does not \
                 mark `§{rule}`"
            )),
            "mapping" => inventory.unresolved(rule),
            other => Some(format!(
                "`kind = \"{other}\"`: a site is a `rule` or a `mapping`"
            )),
        };
        found.extend(message.map(|message| Finding {
            file: register.path.to_owned(),
            line: row.line,
            kind: register.kind,
            message,
        }));
    }
    Ok(found)
}

/// Every `scalar-site` finding: a use of the raw-value pair in the product sources outside the axis module and the items `docs/scalar-sites.toml` lists, and every row of it that does not hold.
fn scalar_sites(tree: &Tree<'_>, surveys: &[Survey<'_>]) -> io::Result<Vec<Finding>> {
    let register = &SCALAR_SITES;
    let mut measured = Measured::new();
    for survey in surveys {
        let path = survey.path();
        let product = handwritten_core(path) || path.starts_with(FACADE_SOURCE);
        if product
            && !test_source(path)
            && !AXIS
                .iter()
                .any(|axis| path == *axis || path.starts_with(axis))
            && !UNITS.iter().any(|units| under(path, units))
        {
            places(path, &survey.shapes.scalars, &mut measured);
        }
    }
    let (rows, mut found) = held(register, tree, &measured)?;
    found.extend(empty_reasons(register, &rows));
    Ok(found)
}

/// Every `global-state` finding: a global static anywhere outside the ones `docs/global-state.toml` lists, and every row of it that does not hold.
fn global_state(tree: &Tree<'_>, surveys: &[Survey<'_>]) -> io::Result<Vec<Finding>> {
    let register = &GLOBAL_STATE;
    let mut measured = Measured::new();
    for survey in surveys {
        places(survey.path(), &survey.shapes.statics, &mut measured);
    }
    let (rows, mut found) = held(register, tree, &measured)?;
    found.extend(empty_reasons(register, &rows));
    Ok(found)
}

/// A finding for every row of `register` whose reason says nothing.
fn empty_reasons(register: &Register, rows: &[Row]) -> Vec<Finding> {
    rows.iter()
        .filter(|row| row.value("reason").trim().is_empty())
        .map(|row| Finding {
            file: register.path.to_owned(),
            line: row.line,
            kind: register.kind,
            message: String::from(
                "a row says why its place is permitted, and this `reason` is empty",
            ),
        })
        .collect()
}

/// Every `wildcard-over-our-own` finding: a catch-all arm over an enum its own crate declares, or over another workspace crate's enum while a variant goes unnamed, outside the arms `docs/wildcard-waivers.toml` waives; and every waiver that does not hold.
fn wildcards(
    tree: &Tree<'_>,
    surveys: &[Survey<'_>],
    context: &Context,
) -> io::Result<Vec<Finding>> {
    let mut measured = Measured::new();
    for survey in surveys {
        for matching in &survey.shapes.matches {
            let (detail, text) = if matching.group == survey.group {
                (
                    matching.over.clone(),
                    format!(
                        "a catch-all over `{}`, which this crate declares",
                        matching.over
                    ),
                )
            } else {
                let unnamed: Vec<&String> = context
                    .variants(&matching.group, &matching.over)
                    .map(|declared| declared.difference(&matching.named).collect())
                    .unwrap_or_default();
                if unnamed.is_empty() {
                    continue;
                }
                let over = format!(
                    "{owner}::{over}",
                    owner = crate_name(&matching.group).unwrap_or_default(),
                    over = matching.over
                );
                let unnamed: Vec<&str> = unnamed.into_iter().map(String::as_str).collect();
                let text = format!(
                    "a catch-all over `{over}` that leaves {} unnamed",
                    unnamed.join(", ")
                );
                (over, text)
            };
            let key = Key {
                file: survey.path().to_owned(),
                item: matching.item.clone(),
                detail,
            };
            measured
                .entry(key)
                .or_default()
                .extend(matching.arms.iter().map(|line| Occurrence {
                    line: *line,
                    text: text.clone(),
                }));
        }
    }
    let (_, found) = held(&WILDCARD_WAIVERS, tree, &measured)?;
    Ok(found)
}

/// Every `raw-geometry-scalar` finding of one file: a field, parameter or return carrying a raw integer under a geometric name in the handwritten core or a logical facade module, and a planar name in the handwritten core.
fn raw_geometry(survey: &Survey<'_>) -> Vec<Finding> {
    let path = survey.path();
    let core = handwritten_core(path);
    let mut spots: Vec<&Spot> = Vec::new();
    if core || logical_facade(path) {
        spots.extend(&survey.shapes.geometry);
    }
    if core {
        spots.extend(&survey.shapes.planar);
    }
    spots
        .into_iter()
        .map(|spot| Finding {
            file: path.to_owned(),
            line: spot.line,
            kind: Kind::RawGeometryScalar,
            message: spot.text.clone(),
        })
        .collect()
}

/// Every `float-outside-units` finding of one file: any floating-point operation in the core package, and one in the facade's sources outside the units module and outside test code.
fn floats(survey: &Survey<'_>) -> Vec<Finding> {
    let path = survey.path();
    let core = path.starts_with(CORE);
    let facade = path.starts_with(FACADE_SOURCE) && !UNITS.iter().any(|units| under(path, units));
    survey
        .shapes
        .floats
        .iter()
        .filter(|spot| core || (facade && !spot.test))
        .map(|spot| Finding {
            file: path.to_owned(),
            line: spot.line,
            kind: Kind::FloatOutsideUnits,
            message: spot.text.clone(),
        })
        .collect()
}

/// Every `spec-citation` finding of one file: a `§` in documentation written apart from its address, or naming no address the rule inventory or the section list holds.
fn citations(survey: &Survey<'_>, inventory: &Inventory) -> Vec<Finding> {
    survey
        .shapes
        .citations
        .iter()
        .filter_map(|(line, cited)| {
            let message = match cited {
                Cited::Address(address) => inventory.unresolved(address),
                Cited::Spaced(address) => Some(format!(
                    "`§ {address}` puts a space between the sign and the address; write `§{address}`"
                )),
                Cited::Sign => None,
            }?;
            Some(Finding {
                file: survey.path().to_owned(),
                line: *line,
                kind: Kind::SpecCitation,
                message,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{
        Check, Cited, DIRECTION_SITES, GLOBAL_STATE, Inventory, Rules, SCALAR_SITES,
        WILDCARD_WAIVERS, address_after, cited, crate_name, group, parse_register, raw_integer,
        read_ceiling, read_register,
    };
    use crate::lints::{Kind, Source, Tree};
    use crate::write::Scratch;

    /// A root that holds nothing, so every register reads as empty and every ceiling as zero.
    const NOWHERE: &str = "/nonexistent/jlreq-lints-root";

    /// Every finding of `kind` the family reports over `files` in the repository at `root`, each as the gate prints it.
    fn found(root: &Path, files: &[(&str, &str)], kind: Kind) -> Vec<String> {
        let sources: Vec<Source> = files
            .iter()
            .map(|(path, text)| Source::parse(path, (*text).to_owned()).expect("the source parses"))
            .collect();
        let tree = Tree {
            root,
            sources: &sources,
        };
        Rules::check(&tree)
            .expect("the rules run")
            .into_iter()
            .filter(|finding| finding.kind == kind)
            .map(|finding| finding.to_string())
            .collect()
    }

    /// The line and the leading words of each of `found`, dropping the path and the kind.
    fn lines(found: &[String]) -> Vec<String> {
        found
            .iter()
            .map(|finding| {
                let mut parts = finding.splitn(3, ": ");
                let place = parts.next().unwrap_or_default();
                let line = place.rsplit(':').next().unwrap_or_default();
                parts.next();
                format!("{line}: {}", parts.next().unwrap_or_default())
            })
            .collect()
    }

    /// A scratch repository holding `files`.
    fn repository(label: &str, files: &[(&str, &str)]) -> Scratch {
        Scratch::new(label, files).expect("a scratch directory")
    }

    const MODEL: (&str, &str) = (
        "crates/jlreq-core/src/model.rs",
        "pub enum WritingMode { HorizontalTb, VerticalRl }\n",
    );

    #[test]
    fn a_path_is_grouped_by_its_package_and_the_area_cargo_compiles_it_in() {
        assert_eq!(
            group("crates/jlreq/src/engine/layout.rs"),
            "crates/jlreq/src"
        );
        assert_eq!(
            group("crates/jlreq/tests/behavior_support/lock.rs"),
            "crates/jlreq/tests"
        );
        assert_eq!(group("fuzz/fuzz_targets/replay.rs"), "fuzz/fuzz_targets");
        assert_eq!(group("xtask/build.rs"), "xtask");
        assert_eq!(group("build.rs"), "");
        assert_eq!(group("src/lib.rs"), "src");
        assert_eq!(
            crate_name("crates/jlreq-core/src"),
            Some("jlreq_core".to_owned())
        );
        assert_eq!(crate_name("xtask/tests"), Some("xtask".to_owned()));
        assert_eq!(crate_name("src"), None);
    }

    #[test]
    fn what_follows_a_section_sign_is_an_address_a_spaced_address_or_the_sign_named() {
        assert_eq!(cited("3.1.2."), Cited::Address("3.1.2".to_owned()));
        assert_eq!(cited("B.2#3's note"), Cited::Address("B.2#3".to_owned()));
        assert_eq!(
            cited("B.1@cl-05,cl-05, a cell"),
            Cited::Address("B.1@cl-05,cl-05".to_owned())
        );
        assert_eq!(cited("3.1.2-style"), Cited::Address("3.1.2".to_owned()));
        assert_eq!(cited("3.1.2, 3.1.3"), Cited::Address("3.1.2".to_owned()));
        assert_eq!(cited(" C.2 Notes"), Cited::Spaced("C.2".to_owned()));
        assert_eq!(cited("` is a sign"), Cited::Sign);
        assert_eq!(cited("  3.1"), Cited::Sign);
        assert_eq!(cited(""), Cited::Sign);
        assert_eq!(address_after("A.19)"), "A.19");
    }

    #[test]
    fn a_raw_integer_is_found_through_references_wrappers_and_tuples() {
        let integer = |text: &str| raw_integer(&syn::parse_str::<syn::Type>(text).expect("a type"));
        assert_eq!(integer("i32").as_deref(), Some("i32"));
        assert_eq!(integer("&mut [u16]").as_deref(), Some("u16"));
        assert_eq!(integer("Option<Vec<i64>>").as_deref(), Some("i64"));
        assert_eq!(integer("(String, usize)").as_deref(), Some("usize"));
        assert_eq!(integer("[Box<isize>; 2]").as_deref(), Some("isize"));
        assert_eq!(integer("Range<i32>").as_deref(), Some("i32"));
        assert_eq!(integer("(i8)").as_deref(), Some("i8"));
        assert_eq!(integer("InlineOffset"), None);
        assert_eq!(integer("core::primitive::i32"), None);
        assert_eq!(integer("Option<InlineOffset>"), None);
        assert_eq!(integer("Option<'a>"), None);
        assert_eq!(integer("<T as Trait>::Output"), None);
        assert_eq!(integer("fn() -> i32"), None);
    }

    #[test]
    fn a_writing_mode_variant_is_a_direction_site_in_the_handwritten_core_only() {
        let site = "use crate::model::WritingMode;\nuse crate::model::WritingMode::VerticalRl as Vertical;\nfn sign(mode: WritingMode) -> i8 {\n    match mode {\n        WritingMode::HorizontalTb => 1,\n        VerticalRl => -1,\n    }\n}\nfn check(mode: WritingMode) { assert!(matches!(mode, WritingMode::VerticalRl)); }\n/// `WritingMode::VerticalRl` in documentation is not a site.\nfn name() -> &'static str { \"VerticalRl\" }\n";
        let files = [
            MODEL,
            ("crates/jlreq-core/src/sites.rs", site),
            ("crates/jlreq-core/src/generated/table.rs", site),
            ("crates/jlreq/src/facade.rs", site),
        ];
        let found = found(Path::new(NOWHERE), &files, Kind::DirectionSite);
        let file = "crates/jlreq-core/src/sites.rs";
        assert_eq!(
            brief(&found),
            [
                format!("{file}:2 `use …::VerticalRl as Vertical`"),
                format!("{file}:9 `VerticalRl`"),
                format!("{file}:5 `WritingMode::HorizontalTb`"),
                format!("{file}:6 `VerticalRl`"),
            ]
        );
        assert_eq!(
            lines(&found),
            [
                "2: `use …::VerticalRl as Vertical`: crates/jlreq-core/src/sites.rs holds 1 \
                 writing-mode variant(s), and docs/direction-sites.toml permits 0",
                "9: `VerticalRl`: crates/jlreq-core/src/sites.rs::check holds 1 writing-mode \
                 variant(s), and docs/direction-sites.toml permits 0",
                "5: `WritingMode::HorizontalTb`: crates/jlreq-core/src/sites.rs::sign holds 2 \
                 writing-mode variant(s), and docs/direction-sites.toml permits 0",
                "6: `VerticalRl`: crates/jlreq-core/src/sites.rs::sign holds 2 writing-mode \
                 variant(s), and docs/direction-sites.toml permits 0",
            ]
        );
        let nothing = found_without_model(site);
        assert!(nothing.is_empty(), "{nothing:?}");
    }

    /// The direction sites of `site` in a core without a `WritingMode` to take the variants from.
    fn found_without_model(site: &str) -> Vec<String> {
        found(
            Path::new(NOWHERE),
            &[("crates/jlreq-core/src/sites.rs", site)],
            Kind::DirectionSite,
        )
    }

    const RULES_TSV: &str = "# Generated.\naddress\tname\tstanding\tdirection_conditional\tstatement_en\tstatement_ja\n# Note.\n3.1.2\tA\tNormative\tfalse\ten\tja\n3.1.3\tB\tNormative\ttrue\ten\tja\n3.2.5\tC\tNormative\ttrue\ten\tja\nB.2#3\tD\tNormative\tfalse\ten\tja\n";

    const ANCHORS_TSV: &str = "# Generated.\naddress\tanchor\ttitle_en\ttitle_ja\n2.3.1\tdirections\tDirections\t方向\nA\tclasses\tClasses\t分類\nA.19\tideographs\tIdeographs\t漢字\nB.1\tspacing\tSpacing\t空き\n";

    #[test]
    fn a_direction_site_is_held_to_its_row_and_every_row_to_what_it_says() {
        let register = "# The sites.\n\n[[site]]\nfile = \"crates/jlreq-core/src/sites.rs\"\nitem = \"sign\"\nkind = \"rule\"\nrule = \"3.1.3\"\nnames = 2\n\n[[site]]\nfile = \"crates/jlreq-core/src/sites.rs\"\nitem = \"check\"\nkind = \"mapping\"\nrule = \"2.3.1\" # the axes\nnames = 2\n\n[[site]]\nfile = \"crates/jlreq-core/src/sites.rs\"\nitem = \"\"\nkind = \"rule\"\nrule = \"3.1.2\"\nnames = 1\n\n[[site]]\nfile = \"crates/jlreq-core/src/gone.rs\"\nitem = \"f\"\nkind = \"mapping\"\nrule = \"9.9\"\nnames = 1\n\n[[site]]\nfile = \"crates/jlreq-core/src/sites.rs\"\nitem = \"sign\"\nkind = \"branch\"\nrule = \"3.1.3\"\nnames = 2\n\n[[site]]\nfile = \"crates/jlreq-core/src/model.rs\"\nitem = \"x\"\nkind = \"mapping\"\nrule = \"3..1\"\nnames = 1\n";
        let scratch = repository(
            "lints-direction-sites",
            &[
                ("docs/direction-sites.toml", register),
                ("xtask/ceilings/direction-sites.txt", "# Ceiling.\n9\n"),
                ("spec/derived/rules.tsv", RULES_TSV),
                ("spec/derived/anchors.tsv", ANCHORS_TSV),
            ],
        );
        let site = "use crate::model::WritingMode::VerticalRl;\nfn sign(mode: WritingMode) -> i8 { if mode == WritingMode::VerticalRl { -1 } else { 1 } }\nfn check(mode: WritingMode) { assert!(matches!(mode, WritingMode::VerticalRl)); }\n";
        let found = found(
            scratch.path(),
            &[MODEL, ("crates/jlreq-core/src/sites.rs", site)],
            Kind::DirectionSite,
        );
        let stale = |line: usize, count: usize, place: &str, holds: usize| {
            format!(
                "{line}: permits {count} writing-mode variant(s) in crates/jlreq-core/src/{place}, \
                 which holds {holds}; lower the row to what it holds or remove it, and lower \
                 xtask/ceilings/direction-sites.txt with it"
            )
        };
        assert_eq!(
            lines(&found),
            [
                stale(3, 2, "sites.rs::sign", 1),
                stale(10, 2, "sites.rs::check", 1),
                String::from(
                    "24: names crates/jlreq-core/src/gone.rs, which the repository does not \
                     hold; remove the row and lower xtask/ceilings/direction-sites.txt"
                ),
                String::from("31: a second row for crates/jlreq-core/src/sites.rs::sign"),
                stale(38, 1, "model.rs::x", 0),
                String::from(
                    "17: a `rule` site reads a rule spec/derived/rules.tsv marks \
                     direction-conditional, and it does not mark `§3.1.2`"
                ),
                String::from(
                    "24: `§9.9` names nothing spec/derived/rules.tsv or \
                     spec/derived/anchors.tsv holds"
                ),
                String::from("31: `kind = \"branch\"`: a site is a `rule` or a `mapping`"),
                String::from(
                    "38: `§3..1` is not an address the grammar in xtask/src/shared.rs reads"
                ),
            ]
        );
        assert!(
            found
                .iter()
                .all(|finding| finding.starts_with("docs/direction-sites.toml:")),
            "{found:#?}"
        );
    }

    #[test]
    fn a_ceiling_that_is_not_the_register_total_is_a_finding_at_its_number() {
        let register = "[[site]]\nfile = \"crates/jlreq-core/src/sites.rs\"\nitem = \"sign\"\nkind = \"mapping\"\nrule = \"2.3.1\"\nnames = 1\n";
        let scratch = repository(
            "lints-direction-ceiling",
            &[
                ("docs/direction-sites.toml", register),
                ("xtask/ceilings/direction-sites.txt", "# Ceiling.\n#\n3\n"),
                ("spec/derived/anchors.tsv", ANCHORS_TSV),
            ],
        );
        let site = "fn sign(mode: WritingMode) -> i8 { if mode == WritingMode::VerticalRl { -1 } else { 1 } }\n";
        let found = found(
            scratch.path(),
            &[MODEL, ("crates/jlreq-core/src/sites.rs", site)],
            Kind::DirectionSite,
        );
        assert_eq!(
            found,
            [
                "xtask/ceilings/direction-sites.txt:3: direction-site: holds 3, and \
              docs/direction-sites.toml permits 1 writing-mode variant(s) in all; the two move \
              together"
            ]
        );
    }

    /// Each of `found` as its place and the first part of its message, the shape as written.
    fn brief(found: &[String]) -> Vec<String> {
        found
            .iter()
            .map(|finding| {
                let mut parts = finding.splitn(4, ": ");
                let place = parts.next().unwrap_or_default();
                parts.next();
                format!("{place} {}", parts.next().unwrap_or_default())
            })
            .collect()
    }

    const SHIFT: &str = "fn shift(offset: &InlineOffset) -> InlineOffset {\n    InlineOffset::from_units(offset.units())\n}\nfn read(offsets: &[InlineOffset]) -> Vec<i32> {\n    offsets.iter().map(InlineOffset::units).collect()\n}\nfn module() -> f32 { crate::units::to_f32(1) }\nfn field(line: &Line) -> i32 { line.units }\nfn quoted() { assert_eq!(value.units(), InlineOffset::from_units(2)); check!(crate::units::to_f32); }\n#[cfg(test)]\nmod tests {\n    fn boundary(offset: &InlineOffset) -> InlineOffset { InlineOffset::from_units(offset.units()) }\n}\n#[test]\nfn test_boundary() { assert_eq!(offset.units(), InlineOffset::from_units(2)); }\n";

    #[test]
    fn the_raw_value_pair_is_a_scalar_site_in_the_product_sources_outside_the_axis_module() {
        let files = [
            ("crates/jlreq-core/src/shift.rs", SHIFT),
            ("crates/jlreq-core/src/axis.rs", SHIFT),
            ("crates/jlreq-core/src/tests.rs", SHIFT),
            ("crates/jlreq-core/src/shift/lean_vectors.rs", SHIFT),
            ("crates/jlreq/src/shift.rs", SHIFT),
            ("crates/jlreq/src/units.rs", SHIFT),
            ("xtask/src/shift.rs", SHIFT),
        ];
        let found = found(Path::new(NOWHERE), &files, Kind::ScalarSite);
        let expected = |file: &str| {
            [
                format!("{file}:9 `.units()`"),
                format!("{file}:9 `::from_units`"),
                format!("{file}:5 `InlineOffset::units`"),
                format!("{file}:2 `InlineOffset::from_units`"),
                format!("{file}:2 `.units()`"),
            ]
        };
        let mut all = expected("crates/jlreq-core/src/shift.rs").to_vec();
        all.extend(expected("crates/jlreq/src/shift.rs"));
        assert_eq!(brief(&found), all);
        assert!(
            found[0].ends_with(
                "crates/jlreq-core/src/shift.rs::quoted holds 2 use(s) of the raw-value pair, \
                 and docs/scalar-sites.toml permits 0"
            ),
            "{found:#?}"
        );
    }

    #[test]
    fn a_scalar_site_row_says_why_and_a_row_for_a_file_outside_the_tree_is_left_alone() {
        let register = "[[site]]\nfile = \"crates/jlreq-core/src/shift.rs\"\nitem = \"shift\"\nuses = 2\nreason = \"The bridge.\"\n\n[[site]]\nfile = \"crates/jlreq-core/src/shift.rs\"\nitem = \"read\"\nuses = 1\nreason = \" \"\n\n[[site]]\nfile = \"crates/jlreq-core/src/other.rs\"\nitem = \"elsewhere\"\nuses = 4\nreason = \"Read in another tree.\"\n\n[[site]]\nfile = \"crates/jlreq-core/src/stand.rs\"\nitem = \"real\"\nuses = 1\nreason = \"The file on disk uses it.\"\n";
        let real = "fn real(offset: &InlineOffset) -> i32 { offset.units() }\n";
        let text = "fn shift(offset: &InlineOffset) -> InlineOffset {\n    InlineOffset::from_units(offset.units())\n}\nfn read(offsets: &[InlineOffset]) -> Vec<i32> {\n    offsets.iter().map(InlineOffset::units).collect()\n}\n";
        let scratch = repository(
            "lints-scalar-sites",
            &[
                ("docs/scalar-sites.toml", register),
                ("xtask/ceilings/scalar-sites.txt", "8\n"),
                ("crates/jlreq-core/src/other.rs", "fn elsewhere() {}\n"),
                ("crates/jlreq-core/src/stand.rs", real),
                ("crates/jlreq-core/src/shift.rs", text),
            ],
        );
        let found = found(
            scratch.path(),
            &[
                ("crates/jlreq-core/src/shift.rs", text),
                ("crates/jlreq-core/src/stand.rs", "fn real() {}\n"),
            ],
            Kind::ScalarSite,
        );
        assert_eq!(
            found,
            [
                "docs/scalar-sites.toml:7: scalar-site: a row says why its place is permitted, and \
              this `reason` is empty"
            ]
        );
    }

    const STATICS: &str = "use std::cell::RefCell;\nstatic TABLE: [u8; 3] = [1, 2, 3];\nstatic NEXT: AtomicU64 = AtomicU64::new(1);\nstatic mut COUNT: u32 = 0;\nstatic CACHE: &Mutex<Vec<u8>> = &LOCK;\nconst EMPTY: Cell<u8> = Cell::new(0);\nthread_local! {\n    static SCRATCH: RefCell<Vec<u8>> = RefCell::new(Vec::new());\n    static OTHER: u8 = 0;\n}\nfn f() {\n    static INNER: OnceLock<u8> = OnceLock::new();\n}\nmacro_rules! m {\n    () => {\n        static mut HIDDEN: u8 = 0;\n        static SHARED: std::sync::RwLock<u8> = std::sync::RwLock::new(0);\n        static PLAIN: u8 = 0;\n        thread_local!(static LOCAL: u8 = 0);\n    };\n}\n";

    #[test]
    fn a_static_that_can_change_is_global_state_wherever_it_is_written() {
        let found = found(
            Path::new(NOWHERE),
            &[("xtask/src/statics.rs", STATICS)],
            Kind::GlobalState,
        );
        let file = "xtask/src/statics.rs";
        assert_eq!(
            brief(&found),
            [
                format!("{file}:5 `CACHE`, a `static` of a `Mutex`"),
                format!("{file}:4 `COUNT`, a `static mut`"),
                format!("{file}:3 `NEXT`, a `static` of a `AtomicU64`"),
                format!("{file}:9 `OTHER`, declared by `thread_local!`"),
                format!("{file}:8 `SCRATCH`, declared by `thread_local!`"),
                format!("{file}:12 `INNER`, a `static` of a `OnceLock`"),
                format!("{file}:16 `HIDDEN`, a `static mut`"),
                format!("{file}:19 `LOCAL`, declared by `thread_local!`"),
                format!("{file}:17 `SHARED`, a `static` of a `RwLock`"),
            ]
        );
        assert!(
            found[5].ends_with(
                "xtask/src/statics.rs::f::INNER holds 1 global static(s), and \
                 docs/global-state.toml permits 0"
            ),
            "{found:#?}"
        );
    }

    #[test]
    fn a_global_static_the_register_lists_with_a_reason_is_permitted() {
        let register = "[[static]]\nfile = \"crates/x/src/lib.rs\"\nitem = \"NEXT\"\nreason = \"Minted once per process.\"\n\n[[static]]\nfile = \"crates/x/src/lib.rs\"\nitem = \"COUNT\"\nreason = \"\"\n";
        let scratch = repository(
            "lints-global-state",
            &[
                ("docs/global-state.toml", register),
                ("xtask/ceilings/global-state.txt", "# Rows.\n2\n"),
            ],
        );
        let text = "static NEXT: AtomicU64 = AtomicU64::new(1);\nstatic mut COUNT: u8 = 0;\nstatic mut MORE: u8 = 0;\n";
        let found = found(
            scratch.path(),
            &[("crates/x/src/lib.rs", text)],
            Kind::GlobalState,
        );
        assert_eq!(
            found,
            [
                "crates/x/src/lib.rs:3: global-state: `MORE`, a `static mut`: \
                 crates/x/src/lib.rs::MORE holds 1 global static(s), and docs/global-state.toml \
                 permits 0",
                "docs/global-state.toml:6: global-state: a row says why its place is permitted, \
                 and this `reason` is empty",
            ]
        );
    }

    const OWNER: &str = "pub enum Mode { Horizontal, Vertical, Sideways }\nmod inner;\nfn sign(mode: Mode) -> i8 {\n    match mode {\n        Mode::Vertical => -1,\n        _ => 1,\n    }\n}\nimpl Mode {\n    fn upright(&self) -> bool {\n        match self {\n            Self::Sideways => false,\n            other => true,\n        }\n    }\n}\nfn guarded(mode: Mode, now: bool) -> u8 {\n    match mode {\n        Mode::Vertical => 0,\n        _ if now => 1,\n        Mode::Horizontal | Mode::Sideways => 2,\n    }\n}\nfn foreign(order: std::cmp::Ordering) -> i8 {\n    match order {\n        std::cmp::Ordering::Less => -1,\n        _ => 1,\n    }\n}\nfn unplaced(value: Unknown) -> u8 {\n    match value {\n        Unknown::A => 0,\n        _ => 1,\n    }\n}\n";

    const INNER: &str = "use crate::Mode::{Horizontal, Vertical};\nuse super::Mode;\nfn lines(mode: Mode) -> u8 {\n    match mode {\n        Horizontal | Vertical => 1,\n        _ => 2,\n    }\n}\nfn globbed(mode: crate::Mode) -> u8 {\n    use crate::Mode::*;\n    match mode {\n        Sideways => 0,\n        rest => 1,\n    }\n}\n";

    const NEIGHBOR: &str = "use a::Mode;\nfn complete(mode: Mode) -> u8 {\n    match mode {\n        Mode::Horizontal => 0,\n        Mode::Vertical | a::Mode::Sideways => 1,\n        _ => 2,\n    }\n}\nfn partial(mode: a::Mode) -> u8 {\n    match mode {\n        a::Mode::Horizontal => 0,\n        _ => 1,\n    }\n}\n";

    const TEST: &str = "fn t(mode: a::Mode) {\n    match mode {\n        a::Mode::Vertical => {},\n        (_) => {},\n        _ => {},\n    }\n}\n";

    #[test]
    fn a_catch_all_over_this_crates_enum_or_over_a_neighbors_with_a_variant_unnamed_is_refused() {
        let found = found(
            Path::new(NOWHERE),
            &[
                ("crates/a/src/lib.rs", OWNER),
                ("crates/a/src/inner.rs", INNER),
                ("crates/b/src/lib.rs", NEIGHBOR),
                ("crates/a/tests/it.rs", TEST),
            ],
            Kind::WildcardOverOurOwn,
        );
        let ours = "a catch-all over `Mode`, which this crate declares";
        assert_eq!(
            brief(&found),
            [
                format!("crates/a/src/inner.rs:13 {ours}"),
                format!("crates/a/src/inner.rs:6 {ours}"),
                format!("crates/a/src/lib.rs:13 {ours}"),
                format!("crates/a/src/lib.rs:6 {ours}"),
                String::from(
                    "crates/a/tests/it.rs:5 a catch-all over `a::Mode` that leaves Horizontal, \
                     Sideways unnamed"
                ),
                String::from(
                    "crates/b/src/lib.rs:12 a catch-all over `a::Mode` that leaves Sideways, \
                     Vertical unnamed"
                ),
            ]
        );
        assert!(
            found[4].ends_with(
                "crates/a/tests/it.rs::t over a::Mode holds 1 catch-all arm(s), and \
                 docs/wildcard-waivers.toml permits 0"
            ),
            "{found:#?}"
        );
    }

    #[test]
    fn a_waiver_names_the_enum_so_one_over_another_set_does_not_carry_over() {
        let register = "[[waiver]]\nfile = \"crates/a/src/lib.rs\"\nitem = \"sign\"\nover = \"Mode\"\narms = 1\n\n[[waiver]]\nfile = \"crates/a/src/lib.rs\"\nitem = \"Mode::upright\"\nover = \"Other\"\narms = 1\n";
        let scratch = repository(
            "lints-wildcard-waivers",
            &[
                ("docs/wildcard-waivers.toml", register),
                ("xtask/ceilings/wildcard-waivers.txt", "2\n"),
            ],
        );
        let found = found(
            scratch.path(),
            &[("crates/a/src/lib.rs", OWNER)],
            Kind::WildcardOverOurOwn,
        );
        assert_eq!(
            found,
            [
                "docs/wildcard-waivers.toml:7: wildcard-over-our-own: permits 1 catch-all arm(s) \
                 in crates/a/src/lib.rs::Mode::upright over Other, which holds 0; lower the row \
                 to what it holds or remove it, and lower xtask/ceilings/wildcard-waivers.txt \
                 with it",
                "crates/a/src/lib.rs:13: wildcard-over-our-own: a catch-all over `Mode`, which \
                 this crate declares: crates/a/src/lib.rs::Mode::upright over Mode holds 1 \
                 catch-all arm(s), and docs/wildcard-waivers.toml permits 0",
            ]
        );
    }

    const LINE: &str = "struct Line {\n    inline_extent: i32,\n    block_origin: Option<i64>,\n    clusters: usize,\n    x: i32,\n}\nenum Placement {\n    Cluster { advance: i32, offset: InlineOffset },\n}\nfn place(line: &Line, inline: i32, height: u8) -> usize {\n    let width = 3;\n    line.clusters\n}\nfn inline_size(line: &Line) -> Option<u16> {\n    None\n}\ntrait Measure {\n    fn block_extent(&self) -> i32;\n    fn y(&self);\n}\nstruct Exact { exact_inline: Vec<i64> }\n";

    #[test]
    fn a_raw_integer_under_a_geometric_name_is_refused_in_the_core_and_the_logical_facade() {
        let files = [
            ("crates/jlreq-core/src/line.rs", LINE),
            ("crates/jlreq-core/src/generated/line.rs", LINE),
            ("crates/jlreq/src/engine/line.rs", LINE),
            ("crates/jlreq/src/font.rs", LINE),
            ("xtask/src/line.rs", LINE),
        ];
        let found = found(Path::new(NOWHERE), &files, Kind::RawGeometryScalar);
        let geometry = |file: &str| {
            [
                format!("{file}:2: raw-geometry-scalar: field `inline_extent` is a raw `i32`"),
                format!("{file}:3: raw-geometry-scalar: field `block_origin` is a raw `i64`"),
                format!("{file}:8: raw-geometry-scalar: field `advance` is a raw `i32`"),
                format!(
                    "{file}:10: raw-geometry-scalar: parameter `inline` of `fn place` is a raw \
                     `i32`"
                ),
                format!("{file}:14: raw-geometry-scalar: `fn inline_size` returns a raw `u16`"),
                format!("{file}:18: raw-geometry-scalar: `fn block_extent` returns a raw `i32`"),
            ]
        };
        let core = "crates/jlreq-core/src/line.rs";
        let mut expected = geometry(core).to_vec();
        expected.push(format!(
            "{core}:21: raw-geometry-scalar: field `exact_inline` is a raw `i64`"
        ));
        expected.extend([
            format!("{core}:5: raw-geometry-scalar: field `x`"),
            format!("{core}:10: raw-geometry-scalar: binding `height`"),
            format!("{core}:11: raw-geometry-scalar: binding `width`"),
            format!("{core}:19: raw-geometry-scalar: `fn y`"),
        ]);
        expected.extend(geometry("crates/jlreq/src/engine/line.rs"));
        assert_eq!(found, expected);
    }

    const SCALE: &str = "fn scaled(size: f32, scale: f32) -> f32 {\n    size * scale\n}\nfn half() -> f32 { 0.5 }\nfn widened(value: u16) -> f64 { f64::from(value) }\nfn nearest(value: f32) -> f32 { value.round() }\nfn cast(value: i32) -> f32 { value as f32 }\nfn negated(value: f32) -> f32 { -value }\nfn rounded(value: Size) -> Size { value.round() }\nfn closure() { let halve = |value: f64| value / 2.0; }\nfn shadowed(value: f32) -> i32 { let value = to_units(value); value + 1 }\nfn typed() { let ratio: f64 = ratio(); let doubled = ratio * 2; }\nfn quoted() { assert!(1.5 > limit as f64); show!(f32::MAX); }\n#[cfg(test)]\nmod tests {\n    fn sized() -> f32 { 16.0 }\n}\n#[test]\nfn alone() { let size = 12.0; }\n";

    #[test]
    fn floating_point_is_refused_in_the_core_and_in_facade_code_outside_the_units_module() {
        let files = [
            ("crates/jlreq/src/scale.rs", SCALE),
            ("crates/jlreq/src/units.rs", SCALE),
            ("crates/jlreq/src/units/kani_laws.rs", SCALE),
            ("crates/jlreq-core/tests/scale.rs", SCALE),
            ("xtask/src/scale.rs", SCALE),
        ];
        let found = found(Path::new(NOWHERE), &files, Kind::FloatOutsideUnits);
        let product = |file: &str| {
            [
                format!("{file}:2 arithmetic on the floating-point `size`"),
                format!("{file}:4 `0.5`, a floating-point literal"),
                format!("{file}:5 `f64::from`, a floating-point path"),
                format!("{file}:6 `value.round()` on the floating-point `value`"),
                format!("{file}:7 a cast to floating point"),
                format!("{file}:8 the negation of the floating-point `value`"),
                format!("{file}:9 `.round()`, a floating-point method"),
                format!("{file}:10 arithmetic on the floating-point `value`"),
                format!("{file}:10 `2.0`, a floating-point literal"),
                format!("{file}:12 arithmetic on the floating-point `ratio`"),
                format!("{file}:13 `1.5`, a floating-point literal"),
                format!("{file}:13 a cast to `f64`"),
                format!("{file}:13 `f32::…`, a floating-point path"),
            ]
        };
        let core = "crates/jlreq-core/tests/scale.rs";
        let mut expected = product("crates/jlreq/src/scale.rs").to_vec();
        expected.extend(product(core));
        expected.extend([
            format!("{core}:16 `16.0`, a floating-point literal"),
            format!("{core}:19 `12.0`, a floating-point literal"),
        ]);
        let mut sorted = brief(&found);
        sorted.sort();
        expected.sort();
        assert_eq!(sorted, expected);
    }

    const CITING: &str = "//! Composes what §3.1.2 states, and §3.1.99 does not exist.\n/// Follows §3.1.3 and §B.2#3, and names §A.19 and §B.1@cl-05,cl-05.\n/// The sign alone, `§`, is not a citation, and § C.2 is spaced.\n/// A broken §3..1 and a note §3.1.2#1 and a cell §B.1@cl-99,cl-01.\nfn f() {}\n/** A block\n * that cites §9.9 on its second line. */\nfn g() {}\nmacro_rules! m {\n    () => {\n        /// Inside a macro, §7.7.\n        fn h() {}\n    };\n}\n#[doc = \"Built §B.2#9.\"]\nfn k() {}\n";

    #[test]
    fn a_citation_in_documentation_resolves_in_the_inventory_or_is_refused() {
        let scratch = repository(
            "lints-citations",
            &[
                ("spec/derived/rules.tsv", RULES_TSV),
                ("spec/derived/anchors.tsv", ANCHORS_TSV),
            ],
        );
        let found = found(
            scratch.path(),
            &[("crates/fixture/src/lib.rs", CITING)],
            Kind::SpecCitation,
        );
        let nothing = |address: &str| {
            format!(
                "`§{address}` names nothing spec/derived/rules.tsv or spec/derived/anchors.tsv holds"
            )
        };
        let unread = |address: &str| {
            format!("`§{address}` is not an address the grammar in xtask/src/shared.rs reads")
        };
        assert_eq!(
            lines(&found),
            [
                format!("1: {}", nothing("3.1.99")),
                String::from(
                    "3: `§ C.2` puts a space between the sign and the address; write `§C.2`"
                ),
                format!("4: {}", unread("3..1")),
                format!("4: {}", nothing("3.1.2#1")),
                format!("4: {}", unread("B.1@cl-99,cl-01")),
                format!("7: {}", nothing("9.9")),
                format!("11: {}", nothing("7.7")),
                format!("15: {}", nothing("B.2#9")),
            ]
        );
    }

    #[test]
    fn a_register_line_that_cannot_be_read_is_an_error_naming_it() {
        let text = "name = \"early\"\n[[site]]\nfile = \"a.rs\"\nitem = 3\nnames = 0\nkind = \"rule\"\nkind = \"rule\"\nextra = \"x\"\nnonsense\n[[site]]\nfile = \"b.rs\"\n";
        let errors = parse_register(&DIRECTION_SITES, text).expect_err("refused");
        let at =
            |line: usize, message: &str| format!("docs/direction-sites.toml:{line}: {message}");
        assert_eq!(
            errors,
            [
                at(1, "a field before the first `[[site]]`"),
                at(4, "`item` is a one-line string"),
                at(5, "`names` is a count above zero, and this is `0`"),
                at(7, "`kind` is written twice in one row"),
                at(8, "`extra` is not a field of `[[site]]`"),
                at(9, "is neither a comment, `[[site]]`, nor a field: nonsense"),
                at(2, "this `[[site]]` has no `item`"),
                at(2, "this `[[site]]` has no `names`"),
                at(2, "this `[[site]]` has no `rule`"),
                at(10, "this `[[site]]` has no `item`"),
                at(10, "this `[[site]]` has no `names`"),
                at(10, "this `[[site]]` has no `kind`"),
                at(10, "this `[[site]]` has no `rule`"),
            ]
        );
        let waiver = parse_register(
            &WILDCARD_WAIVERS,
            "[[waiver]]\nfile = \"a.rs\"\nitem = \"\"\narms = 1\n",
        )
        .expect_err("refused");
        assert_eq!(
            waiver,
            ["docs/wildcard-waivers.toml:1: this `[[waiver]]` has no `over`"]
        );
        let rows = parse_register(&GLOBAL_STATE, "# None yet.\n").expect("read");
        assert!(rows.is_empty());
    }

    #[test]
    fn a_register_or_a_ceiling_that_does_not_parse_stops_the_rule_and_a_missing_one_is_empty() {
        let scratch = repository(
            "lints-registers-unreadable",
            &[
                ("docs/scalar-sites.toml", "[[site]]\nuses = many\n"),
                ("xtask/ceilings/scalar-sites.txt", "# Ceiling.\n1\n2\n"),
                ("xtask/ceilings/global-state.txt", "# Ceiling.\n\n4\n"),
            ],
        );
        let error = read_register(&SCALAR_SITES, scratch.path()).expect_err("refused");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert!(
            error
                .to_string()
                .starts_with("docs/scalar-sites.toml:2: `uses` is a count"),
            "{error}"
        );
        let ceiling = read_ceiling(&SCALAR_SITES, scratch.path()).expect_err("refused");
        assert_eq!(
            ceiling.to_string(),
            "xtask/ceilings/scalar-sites.txt: holds comment lines and one number, and `2` is not \
             that"
        );
        assert_eq!(
            read_ceiling(&GLOBAL_STATE, scratch.path()).expect("read"),
            (4, 3)
        );
        assert_eq!(
            read_ceiling(&DIRECTION_SITES, scratch.path()).expect("read"),
            (0, 1)
        );
        assert!(
            read_register(&DIRECTION_SITES, scratch.path())
                .expect("read")
                .is_empty()
        );

        let sources = [
            Source::parse("crates/jlreq-core/src/a.rs", String::from("fn f() {}\n"))
                .expect("parses"),
        ];
        let tree = Tree {
            root: scratch.path(),
            sources: &sources,
        };
        let stopped = Rules::check(&tree).expect_err("the rules stop");
        assert!(
            stopped.to_string().contains("`uses` is a count"),
            "{stopped}"
        );
    }

    #[test]
    fn the_inventory_reads_the_rule_rows_their_direction_and_the_numbered_sections() {
        let scratch = repository(
            "lints-inventory",
            &[
                ("spec/derived/rules.tsv", RULES_TSV),
                ("spec/derived/anchors.tsv", ANCHORS_TSV),
            ],
        );
        let inventory = Inventory::read(scratch.path()).expect("read");
        assert!(inventory.rules.contains("B.2#3"));
        assert!(!inventory.rules.contains("address"));
        assert_eq!(
            inventory
                .conditional
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["3.1.3", "3.2.5"]
        );
        assert!(inventory.anchors.contains("A.19"));
        assert_eq!(inventory.unresolved("B.1@line-head,cl-02"), None);
        assert_eq!(inventory.unresolved("2.3.1"), None);
        assert!(inventory.unresolved("C.2#1").is_some());
        let empty = Inventory::read(Path::new(NOWHERE)).expect("read");
        assert!(empty.rules.is_empty() && empty.anchors.is_empty());
    }
}
