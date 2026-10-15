// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Results, computations and the runtime: a failure, a value or a resource that is let go without anyone deciding to.
//!
//! This family owns and enforces fourteen kinds, read by five walks over each file, one per group of them.
//! `string-alias` and `result-alias`, which keep a textual or unit error from hiding behind another name, belong to `types.rs` with the other aliases.
//!
//! Every rule reads names, not what they resolve to: a type checker is what knows that a `.ok()` is `Result::ok`, and this family has the syntax tree alone.
//! What a file's own declarations say about a name is followed: a `type` alias of `String`, `str`, `()` or `serde_json`'s `Value`, and a `use` that renames `Result`, `String`, `str`, `Value`, `drop`, `forget`, `leak`, `into_raw`, `ManuallyDrop`, `spawn`, `channel` or `PoisonError`, or the modules `mem`, `mpsc` and `mpmc`, so that the name the file gives one of them is read as that one.
//! A name another file declares is taken at its word.
//!
//! - `string-error` refuses a `Result` whose error is `String` or `str`, behind a reference, a `Box`, an `Rc`, an `Arc` or a `Cow`, or an alias of one, and `unit-error` one whose error is `()`.
//!   Every path segment naming `Result` with two type arguments is read, in a type, an expression or a pattern.
//! - `discarded-result` refuses `.ok()` and `.err()`; the paths `Result::ok`, `Result::err` and `Result::into_iter`; an `if let` whose pattern names `Ok` and that has no `else`, and a `while let` whose pattern names `Ok`; `.flatten()` over a directory listing or a reader's lines, bytes or connections, called in place or bound to a name in the same function; and an `unwrap_or_else`, `or_else` or `map_or_else` whose first argument is a closure of one input it never reads.
//! - `dropped-computation` refuses `drop` or `mem::drop` of a computed value: a call, a method call or a macro, or something that holds one, which is a `?`, an `.await`, a reference, a cast, a field, an index or a block's value around one, a tuple or an array with one in it, and an `if` or a `match` with one in a branch.
//!   It also refuses a `use` that renames `drop`, since a call under the new name is read as `drop` only in the file that renames it.
//! - `ignored-computation` refuses such a computed value bound by `let _`, by `let _: T`, or by a pattern with an underscore-prefixed name anywhere in it, and assigned to `_`.
//! - `forgotten-value` refuses `mem::forget`, `leak`, `into_raw`, and every mention of `ManuallyDrop` in a type, an expression or a renaming import.
//! - `poison-recovery` refuses `clear_poison`; `PoisonError::into_inner`, `get_ref` and `get_mut`, and a renamed `PoisonError`; and taking the guard out of a lock's error with the same three methods: in a closure `unwrap_or_else`, `or_else`, `map_or_else` or `map_err` hands that error to, in a `match` arm or an `if let` binding it with `Err`, or from any value whose name says it is poisoned.
//!   A lock's error is what `lock`, `read`, `write`, their `try_` forms, a condition variable's `wait` forms, and a lock's own `into_inner` and `get_mut` fail with.
//! - `unbounded-channel` refuses `mpsc::channel` and `mpmc::channel`, `channel` called by itself, which only an import of one of them names, and a renamed `channel`.
//! - `unowned-spawn` refuses `spawn`, `spawn_scoped` and `spawn_unchecked`, as a path such as `thread::spawn`, as a method such as `Command::spawn`, and renamed by a `use`, everywhere but the two process owners, `xtask/src/process.rs` and `crates/jlreq-conformance/src/runner/process.rs`.
//! - `lossy-text` refuses `from_utf8_lossy`, `from_utf8_lossy_owned`, the three `from_utf16…_lossy` and `to_string_lossy`, as paths and as methods.
//! - `unchecked-cast` refuses an `as` whose target is a named type other than `char`, a raw pointer, or `_`; an `as` to a reference, a function pointer or a trait object is a coercion and is not refused.
//! - `unstated-saturation` refuses every `saturating_*` operation and `std::num::Saturating`, and a failed `try_from`, `try_into` or `checked_*` answered with a `MAX` or a `MIN`, or with an `if` choosing between them, by `unwrap_or`, `unwrap_or_else`, `map_or` or `map_or_else`, everywhere but the three homes of the integer contract's named operations, `crates/jlreq-core/src/arith.rs`, `crates/jlreq-core/src/axis.rs` and `crates/jlreq/src/units.rs`.
//! - `wrapping-counter` refuses every `wrapping_*` operation, `fetch_add`, `fetch_sub` and `std::num::Wrapping`.
//! - `direct-json-input` confines JSON decoding to `crates/jlreq-conformance/src/strict_json.rs` and `xtask/src/conform.rs`.
//!
//! None of this looks at `cfg`: the code behind `cfg(kani)` or `cfg(test)`, which some build never compiles and Clippy never reads, is read like any other.
//!
//! A macro's tokens are read as the code they expand to.
//! A metavariable stands for the name it binds and a repetition for one pass through its body, and the tokens are read as a list of expressions, as statements, or as the expression, pattern and guard `matches!` takes, whichever parses first; tokens none of the three reads are opened group by group.
//! A metavariable read as a name is taken to be one, so a macro that drops or ignores a value its caller computes is not seen.
//!
//! A finding names the column its shape starts at as well as the line, so two of one shape on one line are two findings.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use proc_macro2::{Delimiter, Group, Span, TokenStream, TokenTree};
use syn::ext::IdentExt;
use syn::parse::Parser as _;
use syn::punctuated::Punctuated;
use syn::visit::Visit;

use super::Check;
use crate::lints::{Finding, Kind, Source, Tree, path_text};

/// The files that own a thread or a child process, each joining, killing or reaping what it starts.
const SPAWN_OWNERS: [&str; 2] = [
    "xtask/src/process.rs",
    "crates/jlreq-conformance/src/runner/process.rs",
];

/// The files designated to read JSON, where the reader that refuses a duplicated object key belongs.
const JSON_READERS: [&str; 2] = [
    "crates/jlreq-conformance/src/strict_json.rs",
    "xtask/src/conform.rs",
];

/// The files that hold the integer contract's named operations, the only places a value may saturate.
const SATURATION_HOMES: [&str; 3] = [
    "crates/jlreq-core/src/arith.rs",
    "crates/jlreq-core/src/axis.rs",
    "crates/jlreq/src/units.rs",
];

/// `serde_json`'s readers, which keep the last of two equal object keys.
const JSON_READER_ITEMS: [&str; 5] = [
    "from_str",
    "from_slice",
    "from_reader",
    "Deserializer",
    "StreamDeserializer",
];

/// The functions, types and modules a rule knows by name, and so whose rename could hide one from it.
const WATCHED: [&str; 11] = [
    "drop",
    "forget",
    "leak",
    "into_raw",
    "ManuallyDrop",
    "spawn",
    "channel",
    "PoisonError",
    "mem",
    "mpsc",
    "mpmc",
];

/// Operations that abandon an owner's cleanup obligation.
const OWNERSHIP_ESCAPES: [&str; 2] = ["leak", "into_raw"];

/// The pointers and the `Cow` a string can be held behind.
const HOLDERS: [&str; 4] = ["Box", "Rc", "Arc", "Cow"];

/// The methods whose error is a `PoisonError` holding the guard.
const LOCKS: [&str; 12] = [
    "lock",
    "read",
    "write",
    "try_lock",
    "try_read",
    "try_write",
    "wait",
    "wait_while",
    "wait_timeout",
    "wait_timeout_while",
    "into_inner",
    "get_mut",
];

/// What takes the guard out of a poisoned lock's error.
const RECOVERIES: [&str; 3] = ["into_inner", "get_ref", "get_mut"];

/// The fallbacks whose first argument is handed a `Result`'s error.
const FALLBACKS: [&str; 3] = ["unwrap_or_else", "or_else", "map_or_else"];

/// The combinators whose closure is handed a lock's error.
const ERROR_HANDLERS: [&str; 4] = ["unwrap_or_else", "or_else", "map_or_else", "map_err"];

/// The calls whose items are each an `io::Result`: a directory listing, and a reader's lines, bytes and connections.
const FALLIBLE_ITERATORS: [&str; 4] = ["read_dir", "lines", "bytes", "incoming"];

/// The text conversions that replace what they cannot decode.
const LOSSY: [&str; 6] = [
    "from_utf8_lossy",
    "from_utf8_lossy_owned",
    "from_utf16_lossy",
    "from_utf16le_lossy",
    "from_utf16be_lossy",
    "to_string_lossy",
];

/// The calls that start a thread or a process.
const SPAWNS: [&str; 3] = ["spawn", "spawn_scoped", "spawn_unchecked"];

/// The rules of this family.
#[derive(Debug)]
pub(super) struct Rules;

impl Check for Rules {
    const ENFORCED: &'static [Kind] = &[
        Kind::StringError,
        Kind::UnitError,
        Kind::DiscardedResult,
        Kind::DroppedComputation,
        Kind::IgnoredComputation,
        Kind::DirectJsonInput,
        Kind::ForgottenValue,
        Kind::PoisonRecovery,
        Kind::UnboundedChannel,
        Kind::UnownedSpawn,
        Kind::LossyText,
        Kind::UncheckedCast,
        Kind::UnstatedSaturation,
        Kind::WrappingCounter,
    ];

    fn check(tree: &Tree<'_>) -> io::Result<Vec<Finding>> {
        let mut found = Vec::new();
        for source in tree.sources {
            let mut reading = Reading {
                source,
                names: Names::of(&source.syntax),
                found: &mut found,
            };
            Errors {
                reading: &mut reading,
            }
            .visit_file(&source.syntax);
            Computations {
                reading: &mut reading,
                fallible: BTreeSet::new(),
            }
            .visit_file(&source.syntax);
            Runtime {
                reading: &mut reading,
            }
            .visit_file(&source.syntax);
            Numbers {
                reading: &mut reading,
            }
            .visit_file(&source.syntax);
            Json {
                reading: &mut reading,
            }
            .visit_file(&source.syntax);
        }
        Ok(found)
    }
}

/// One file as this family reads it, and where its findings go.
struct Reading<'a> {
    /// The file.
    source: &'a Source,
    /// What its own declarations make of a name.
    names: Names,
    /// Every finding of every file read so far.
    found: &'a mut Vec<Finding>,
}

impl Reading<'_> {
    /// Record `shape`, found as `kind` where `span` starts.
    fn report(&mut self, span: Span, kind: Kind, shape: &str) {
        let message = format!("{shape} at {}", column(span));
        self.found
            .push(Finding::at(self.source, span, kind, message));
    }

    /// Whether the file is one of `files`.
    fn is_one_of(&self, files: &[&str]) -> bool {
        files.contains(&self.source.path.as_str())
    }
}

/// Where on its line `span` starts, counted from one as an editor counts.
fn column(span: Span) -> String {
    let start = span.start().column;
    match start.checked_add(1) {
        Some(column) => format!("column {column}"),
        None => format!("the column after {start}"),
    }
}

/// What one file's own declarations make of a name.
#[derive(Debug)]
struct Names {
    /// The names of `Result`: its own, and each a `use` gives it.
    results: BTreeSet<String>,
    /// The names of `String` and `str`: their own, each a `use` gives them, and each alias of a string type.
    strings: BTreeSet<String>,
    /// Each alias of the unit type.
    units: BTreeSet<String>,
    /// Each name `serde_json`'s `Value` is imported under, and each alias of it.
    json_values: BTreeSet<String>,
    /// Each name a `use` gives one of the functions and types in [`WATCHED`], and the one it names.
    renamed: BTreeMap<String, String>,
}

impl Names {
    /// Read the aliases and the imports of `file`, following aliases of aliases until nothing more is learned.
    fn of(file: &syn::File) -> Self {
        let mut declared = Declared::default();
        declared.visit_file(file);
        let mut names = Self {
            results: BTreeSet::from([String::from("Result")]),
            strings: BTreeSet::from([String::from("String"), String::from("str")]),
            units: BTreeSet::new(),
            json_values: BTreeSet::new(),
            renamed: BTreeMap::new(),
        };
        for import in &declared.imports {
            names.import(import);
        }
        let mut learning = true;
        while learning {
            learning = false;
            for (name, held) in &declared.aliases {
                learning |= names.alias(name, held);
            }
        }
        names
    }

    /// Learn what `import` names: a renamed `Result`, string or watched function or type, and `serde_json`'s `Value` under any name.
    fn import(&mut self, import: &Import) {
        if import.below_json() && import.name == "Value" {
            self.json_values.insert(import.local().to_owned());
        }
        let Some((local, _)) = import.renamed() else {
            return;
        };
        match import.name.as_str() {
            "Result" => {
                self.results.insert(local.to_owned());
            },
            "String" | "str" => {
                self.strings.insert(local.to_owned());
            },
            name if WATCHED.contains(&name) => {
                self.renamed.insert(local.to_owned(), import.name.clone());
            },
            _ => {},
        }
    }

    /// Learn what the alias `name` of `held` names, and say whether that was news.
    fn alias(&mut self, name: &str, held: &syn::Type) -> bool {
        let mut learned = false;
        if self.string(held).is_some() {
            learned |= self.strings.insert(name.to_owned());
        }
        if self.unit(held).is_some() {
            learned |= self.units.insert(name.to_owned());
        }
        if self.json_value(held) {
            learned |= self.json_values.insert(name.to_owned());
        }
        learned
    }

    /// The name a watched function or type is known by here: the one a `use` renamed to `name`, or `name` itself.
    fn canonical<'n>(&'n self, name: &'n str) -> &'n str {
        self.renamed.get(name).map_or(name, String::as_str)
    }

    /// The segments of `path` without a raw identifier's `r#`, with an imported first segment read under its original name.
    fn segments(&self, path: &syn::Path) -> Vec<String> {
        path.segments
            .iter()
            .enumerate()
            .map(|(index, segment)| {
                let name = segment.ident.unraw().to_string();
                if index == 0 {
                    self.canonical(&name).to_owned()
                } else {
                    name
                }
            })
            .collect()
    }

    /// How `held` is written, if it is a string type: `String`, `str` or an alias of one, behind any number of references and holders.
    fn string(&self, held: &syn::Type) -> Option<String> {
        if let syn::Type::Reference(reference) = held {
            return self
                .string(&reference.elem)
                .map(|inner| format!("&{inner}"));
        }
        if let syn::Type::Paren(inner) = held {
            return self.string(&inner.elem);
        }
        let syn::Type::Path(path) = held else {
            return None;
        };
        let last = path.path.segments.last()?;
        let name = last.ident.unraw().to_string();
        if self.strings.contains(&name) {
            return Some(name);
        }
        if !HOLDERS.contains(&name.as_str()) {
            return None;
        }
        type_arguments(last)
            .into_iter()
            .find_map(|argument| self.string(argument))
            .map(|inner| format!("{name}<{inner}>"))
    }

    /// How `held` is written, if it is the unit type or an alias of it.
    fn unit(&self, held: &syn::Type) -> Option<String> {
        if let syn::Type::Paren(inner) = held {
            return self.unit(&inner.elem);
        }
        if let syn::Type::Tuple(tuple) = held {
            return tuple.elems.is_empty().then(|| String::from("()"));
        }
        let syn::Type::Path(path) = held else {
            return None;
        };
        path.path
            .get_ident()
            .map(|ident| ident.unraw().to_string())
            .filter(|name| self.units.contains(name))
    }

    /// Whether `held` is `serde_json`'s `Value`, by its path, by the name it was imported under, or by an alias.
    fn json_value(&self, held: &syn::Type) -> bool {
        if let syn::Type::Reference(reference) = held {
            return self.json_value(&reference.elem);
        }
        if let syn::Type::Paren(inner) = held {
            return self.json_value(&inner.elem);
        }
        let syn::Type::Path(path) = held else {
            return false;
        };
        self.json_value_path(&path.path)
    }

    /// Whether `path` names `serde_json`'s `Value` or something below it: by its full path, or by a first segment `Value` is imported or aliased as.
    fn json_value_path(&self, path: &syn::Path) -> bool {
        let segments: Vec<String> = path
            .segments
            .iter()
            .map(|segment| segment.ident.unraw().to_string())
            .collect();
        let spelled = segments.iter().any(|segment| segment == "serde_json")
            && segments.iter().any(|segment| segment == "Value");
        spelled
            || segments
                .first()
                .is_some_and(|first| self.json_values.contains(first))
    }
}

/// The aliases and the imports of one file, which [`Names`] is learned from.
#[derive(Debug, Default)]
struct Declared<'ast> {
    /// Each `type` alias: its name and the type it stands for.
    aliases: Vec<(String, &'ast syn::Type)>,
    /// Each name a `use` brings into scope.
    imports: Vec<Import>,
}

impl<'ast> Visit<'ast> for Declared<'ast> {
    fn visit_item_type(&mut self, item: &'ast syn::ItemType) {
        self.aliases
            .push((item.ident.unraw().to_string(), &item.ty));
        syn::visit::visit_item_type(self, item);
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.imports.extend(imports(&item.tree));
        syn::visit::visit_item_use(self, item);
    }
}

/// One name a `use` brings into scope.
#[derive(Debug)]
struct Import {
    /// The segments before it, each without a raw identifier's `r#`.
    path: Vec<String>,
    /// What it imports: its own name, the segment before it for `self`, and `*` for a glob.
    name: String,
    /// The name it is given and where that is written, when it is renamed.
    rename: Option<(String, Span)>,
    /// Where it is written.
    span: Span,
}

impl Import {
    /// Read the import of `ident` below `path`, renamed to `rename` if that is given.
    fn of(path: &[String], ident: &syn::Ident, rename: Option<&syn::Ident>) -> Self {
        let rename = rename.map(|renamed| (renamed.unraw().to_string(), renamed.span()));
        let name = ident.unraw().to_string();
        match path.split_last() {
            Some((last, above)) if name == "self" => Self {
                path: above.to_vec(),
                name: last.clone(),
                rename,
                span: ident.span(),
            },
            _ => Self {
                path: path.to_vec(),
                name,
                rename,
                span: ident.span(),
            },
        }
    }

    /// The name it is known by in the file.
    fn local(&self) -> &str {
        self.rename
            .as_ref()
            .map_or(self.name.as_str(), |(renamed, _)| renamed.as_str())
    }

    /// The new name and where it is written, if the import gives a name other than `_` and other than its own.
    fn renamed(&self) -> Option<(&str, Span)> {
        self.rename
            .as_ref()
            .filter(|(renamed, _)| renamed != "_" && *renamed != self.name)
            .map(|(renamed, span)| (renamed.as_str(), *span))
    }

    /// Whether it is written below `serde_json`.
    fn below_json(&self) -> bool {
        self.path.first().is_some_and(|root| root == "serde_json")
    }

    /// The import as a `use` spells it, for a message.
    fn written(&self) -> String {
        let mut segments = self.path.clone();
        segments.push(self.name.clone());
        let path = segments.join("::");
        match &self.rename {
            Some((renamed, _)) => format!("`use {path} as {renamed}`"),
            None => format!("`use {path}`"),
        }
    }
}

/// Every name the `use` tree `tree` brings into scope.
fn imports(tree: &syn::UseTree) -> Vec<Import> {
    let mut found = Vec::new();
    import_tree(tree, &mut Vec::new(), &mut found);
    found
}

/// Every name `tree` brings into scope below the segments `path`.
fn import_tree(tree: &syn::UseTree, path: &mut Vec<String>, found: &mut Vec<Import>) {
    match tree {
        syn::UseTree::Path(step) => {
            path.push(step.ident.unraw().to_string());
            import_tree(&step.tree, path, found);
            path.pop();
        },
        syn::UseTree::Group(group) => {
            for item in &group.items {
                import_tree(item, path, found);
            }
        },
        syn::UseTree::Name(name) => found.push(Import::of(path, &name.ident, None)),
        syn::UseTree::Rename(renamed) => {
            found.push(Import::of(path, &renamed.ident, Some(&renamed.rename)));
        },
        syn::UseTree::Glob(glob) => {
            let [span] = glob.star_token.spans;
            found.push(Import {
                path: path.clone(),
                name: String::from("*"),
                rename: None,
                span,
            });
        },
    }
}

/// The type arguments of `segment`, in order, without its lifetimes and constants.
fn type_arguments(segment: &syn::PathSegment) -> Vec<&syn::Type> {
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return Vec::new();
    };
    arguments
        .args
        .iter()
        .filter_map(|argument| {
            if let syn::GenericArgument::Type(held) = argument {
                Some(held)
            } else {
                None
            }
        })
        .collect()
}

/// The last segment of `path` and the one before it, each without a raw identifier's `r#` and read through the file's renames.
fn last_two(names: &Names, path: &syn::Path) -> (String, Option<String>) {
    let mut segments = names.segments(path);
    let last = segments.pop().unwrap_or_default();
    (last, segments.pop())
}

/// Walk the code `tokens`, a macro's arguments, expand to with `visitor`.
fn read_macro<V>(visitor: &mut V, tokens: &TokenStream)
where
    V: for<'ast> Visit<'ast>,
{
    read_tokens(visitor, &substituted(tokens.clone()));
}

/// Walk `tokens` with `visitor` as expressions, statements or the arguments of `matches!`, or else each group in them.
fn read_tokens<V>(visitor: &mut V, tokens: &TokenStream)
where
    V: for<'ast> Visit<'ast>,
{
    match code(tokens) {
        Code::Expressions(expressions) => {
            for expression in &expressions {
                visitor.visit_expr(expression);
            }
        },
        Code::Statements(statements) => {
            for statement in &statements {
                visitor.visit_stmt(statement);
            }
        },
        Code::Matches(arguments) => {
            let (scrutinee, pattern, guard) = &*arguments;
            visitor.visit_expr(scrutinee);
            visitor.visit_pat(pattern);
            if let Some(guard) = guard {
                visitor.visit_expr(guard);
            }
        },
        Code::Opaque => {
            for tree in tokens.clone() {
                if let TokenTree::Group(group) = tree {
                    read_tokens(visitor, &group.stream());
                }
            }
        },
    }
}

/// What a macro's tokens read as.
enum Code {
    /// A list of expressions, as `assert_eq!` and `format!` take.
    Expressions(Punctuated<syn::Expr, syn::Token![,]>),
    /// Statements and items, as a block holds them.
    Statements(Vec<syn::Stmt>),
    /// An expression, a pattern and its guard, as `matches!` takes.
    Matches(Box<(syn::Expr, syn::Pat, Option<syn::Expr>)>),
    /// None of the three.
    Opaque,
}

/// Read `tokens` as the first of expressions, statements and the arguments of `matches!` that parses.
fn code(tokens: &TokenStream) -> Code {
    if let Ok(expressions) =
        Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated.parse2(tokens.clone())
    {
        Code::Expressions(expressions)
    } else if let Ok(statements) = syn::Block::parse_within.parse2(tokens.clone()) {
        Code::Statements(statements)
    } else if let Ok(arguments) = matches_arguments.parse2(tokens.clone()) {
        Code::Matches(Box::new(arguments))
    } else {
        Code::Opaque
    }
}

/// Parse the arguments of `matches!`: an expression, a comma, a pattern, an optional guard, and an optional trailing comma.
fn matches_arguments(
    input: syn::parse::ParseStream<'_>,
) -> syn::Result<(syn::Expr, syn::Pat, Option<syn::Expr>)> {
    let scrutinee = input.parse()?;
    input.parse::<syn::Token![,]>()?;
    let pattern = syn::Pat::parse_multi_with_leading_vert(input)?;
    let guard = if input.peek(syn::Token![if]) {
        input.parse::<syn::Token![if]>()?;
        Some(input.parse()?)
    } else {
        None
    };
    input.parse::<Option<syn::Token![,]>>()?;
    Ok((scrutinee, pattern, guard))
}

/// `tokens` with each metavariable written as the name it binds, and each repetition as one pass through its body.
///
/// `$crate` becomes `crate`, `$value` becomes `value`, and `$($item),*` becomes `item`, every span kept, so the code a macro expands to can be parsed and its findings placed on the lines that wrote them.
fn substituted(tokens: TokenStream) -> TokenStream {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::new();
    let mut rest = trees.as_slice();
    loop {
        rest = match rest {
            [] => break,
            [TokenTree::Punct(dollar), TokenTree::Ident(name), tail @ ..]
                if dollar.as_char() == '$' =>
            {
                out.push(TokenTree::Ident(name.clone()));
                tail
            },
            [TokenTree::Punct(dollar), TokenTree::Group(body), tail @ ..]
                if dollar.as_char() == '$' && body.delimiter() == Delimiter::Parenthesis =>
            {
                out.extend(substituted(body.stream()));
                past_repetition(tail)
            },
            [TokenTree::Group(group), tail @ ..] => {
                let mut inner = Group::new(group.delimiter(), substituted(group.stream()));
                inner.set_span(group.span());
                out.push(TokenTree::Group(inner));
                tail
            },
            [tree, tail @ ..] => {
                out.push(tree.clone());
                tail
            },
        };
    }
    out.into_iter().collect()
}

/// What follows a repetition's body, past its operator and the separator before it, if it has one.
fn past_repetition(tail: &[TokenTree]) -> &[TokenTree] {
    let operator = |tree: &TokenTree| matches!(tree, TokenTree::Punct(punct) if matches!(punct.as_char(), '*' | '+' | '?'));
    match tail {
        [first, rest @ ..] if operator(first) => rest,
        [_, second, rest @ ..] if operator(second) => rest,
        _ => tail,
    }
}

/// `expression` without the parentheses and the `?` around it.
fn bare(expression: &syn::Expr) -> &syn::Expr {
    if let syn::Expr::Paren(inner) = expression {
        bare(&inner.expr)
    } else if let syn::Expr::Try(inner) = expression {
        bare(&inner.expr)
    } else {
        expression
    }
}

/// `expression` without the parentheses and the `?` around it, and without the `unwrap`, `expect` and `map_err` calls after it.
fn unwrapped(expression: &syn::Expr) -> &syn::Expr {
    let inside = bare(expression);
    if let syn::Expr::MethodCall(call) = inside {
        let method = call.method.unraw().to_string();
        if matches!(method.as_str(), "unwrap" | "expect" | "map_err") {
            return unwrapped(&call.receiver);
        }
    }
    inside
}

/// The name of the method `expression` calls, if it is a method call.
fn method_called(expression: &syn::Expr) -> Option<String> {
    if let syn::Expr::MethodCall(call) = expression {
        Some(call.method.unraw().to_string())
    } else {
        None
    }
}

/// The last segment of the path `expression` calls, if it calls a function by a path.
fn function_called(expression: &syn::Expr) -> Option<String> {
    let syn::Expr::Call(call) = expression else {
        return None;
    };
    let syn::Expr::Path(function) = &*call.func else {
        return None;
    };
    function
        .path
        .segments
        .last()
        .map(|segment| segment.ident.unraw().to_string())
}

/// Every name `pattern` binds.
fn bindings(pattern: &syn::Pat) -> BTreeSet<String> {
    let mut bound = Bindings::default();
    bound.visit_pat(pattern);
    bound.names
}

/// The names a pattern binds.
#[derive(Debug, Default)]
struct Bindings {
    /// Each of them, without a raw identifier's `r#`.
    names: BTreeSet<String>,
}

impl Visit<'_> for Bindings {
    fn visit_pat_ident(&mut self, pattern: &syn::PatIdent) {
        self.names.insert(pattern.ident.unraw().to_string());
        syn::visit::visit_pat_ident(self, pattern);
    }
}

/// Whether `code` reads any of `names`: as a path, in a macro's tokens, or in a format string that captures it.
fn mentions(code: &syn::Expr, names: &BTreeSet<String>) -> bool {
    let mut mentions = Mentions {
        names,
        found: false,
    };
    mentions.visit_expr(code);
    mentions.found
}

/// Whether code reads a name.
#[derive(Debug)]
struct Mentions<'a> {
    /// The names.
    names: &'a BTreeSet<String>,
    /// Whether one was read.
    found: bool,
}

impl Visit<'_> for Mentions<'_> {
    fn visit_expr_path(&mut self, path: &syn::ExprPath) {
        if path
            .path
            .get_ident()
            .is_some_and(|ident| self.names.contains(&ident.unraw().to_string()))
        {
            self.found = true;
        }
        syn::visit::visit_expr_path(self, path);
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        if tokens_mention(&invocation.tokens, self.names) {
            self.found = true;
        }
        syn::visit::visit_macro(self, invocation);
    }
}

/// Whether `tokens` name any of `names`, or hold a string literal that captures one as `{name}` or `{name:…}`.
fn tokens_mention(tokens: &TokenStream, names: &BTreeSet<String>) -> bool {
    tokens.clone().into_iter().any(|tree| match tree {
        TokenTree::Ident(ident) => names.contains(&ident.unraw().to_string()),
        TokenTree::Group(group) => tokens_mention(&group.stream(), names),
        TokenTree::Literal(literal) => {
            let text = literal.to_string();
            names.iter().any(|name| {
                text.contains(&format!("{{{name}}}")) || text.contains(&format!("{{{name}:"))
            })
        },
        TokenTree::Punct(_) => false,
    })
}

/// `string-error` and `unit-error`.
struct Errors<'r, 'a> {
    /// The file.
    reading: &'r mut Reading<'a>,
}

impl Visit<'_> for Errors<'_, '_> {
    fn visit_path(&mut self, path: &syn::Path) {
        for segment in &path.segments {
            if !self
                .reading
                .names
                .results
                .contains(&segment.ident.unraw().to_string())
            {
                continue;
            }
            let arguments = type_arguments(segment);
            let [_, error] = arguments.as_slice() else {
                continue;
            };
            let span = segment.ident.span();
            if let Some(written) = self.reading.names.string(error) {
                let shape = format!("`Result<_, {written}>`");
                self.reading.report(span, Kind::StringError, &shape);
            } else if let Some(written) = self.reading.names.unit(error) {
                let shape = format!("`Result<_, {written}>`");
                self.reading.report(span, Kind::UnitError, &shape);
            }
        }
        syn::visit::visit_path(self, path);
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        read_macro(self, &invocation.tokens);
        syn::visit::visit_macro(self, invocation);
    }
}

/// `discarded-result`, `dropped-computation` and `ignored-computation`.
struct Computations<'r, 'a> {
    /// The file.
    reading: &'r mut Reading<'a>,
    /// The names the function being read binds to a fallible iterator.
    fallible: BTreeSet<String>,
}

impl Computations<'_, '_> {
    /// Record each `let` in `condition` whose pattern names `Ok`, `construct` being the keyword the condition belongs to.
    fn ok_lets(&mut self, condition: &syn::Expr, construct: &str) {
        if let syn::Expr::Let(binding) = condition {
            if let Some(span) = names_ok(&binding.pat) {
                let shape = format!("`{construct} let Ok(…)`");
                self.reading.report(span, Kind::DiscardedResult, &shape);
            }
        } else if let syn::Expr::Binary(chain) = condition {
            if matches!(chain.op, syn::BinOp::And(_)) {
                self.ok_lets(&chain.left, construct);
                self.ok_lets(&chain.right, construct);
            }
        } else if let syn::Expr::Paren(inner) = condition {
            self.ok_lets(&inner.expr, construct);
        }
    }

    /// What `receiver` iterates, if its items are fallible: a call of one of [`FALLIBLE_ITERATORS`], or a name bound to one in this function.
    fn fallible_source(&self, receiver: &syn::Expr) -> Option<String> {
        let mut iterated = bare(receiver);
        while let syn::Expr::MethodCall(call) = iterated {
            if !matches!(
                call.method.unraw().to_string().as_str(),
                "into_iter" | "by_ref"
            ) {
                break;
            }
            iterated = bare(&call.receiver);
        }
        if let syn::Expr::Path(path) = iterated {
            return path
                .path
                .get_ident()
                .map(|ident| ident.unraw().to_string())
                .filter(|name| self.fallible.contains(name));
        }
        fallible_call(iterated)
    }

    /// Remember the names `pattern` binds, if `value` is a fallible iterator.
    fn remember(&mut self, pattern: &syn::Pat, value: &syn::Expr) {
        if fallible_call(unwrapped(value)).is_some() {
            self.fallible.extend(bindings(pattern));
        }
    }

    /// Read a function with `read`, forgetting afterwards the fallible iterators it binds.
    fn scoped(&mut self, read: impl FnOnce(&mut Self)) {
        let outer = std::mem::take(&mut self.fallible);
        read(self);
        self.fallible = outer;
    }
}

/// The call of `expression`, if it is a call of one of [`FALLIBLE_ITERATORS`], as a path or as a method.
fn fallible_call(expression: &syn::Expr) -> Option<String> {
    function_called(expression)
        .or_else(|| method_called(expression))
        .filter(|name| FALLIBLE_ITERATORS.contains(&name.as_str()))
}

/// Where `pattern` names `Ok`, as `Ok` itself or as `Result::Ok`, if it does anywhere in it.
fn names_ok(pattern: &syn::Pat) -> Option<Span> {
    let mut found = OkPattern { found: None };
    found.visit_pat(pattern);
    found.found
}

/// Where a pattern names `Ok`.
#[derive(Debug)]
struct OkPattern {
    /// The first place it does.
    found: Option<Span>,
}

impl Visit<'_> for OkPattern {
    fn visit_path(&mut self, path: &syn::Path) {
        let mut segments = path.segments.iter().rev();
        let last = segments.next().filter(|last| last.ident == "Ok");
        let ok = last.filter(|_| {
            segments
                .next()
                .is_none_or(|before| before.ident == "Result")
        });
        if self.found.is_none() {
            self.found = ok.map(|segment| segment.ident.span());
        }
        syn::visit::visit_path(self, path);
    }
}

/// Where `pattern` ignores what it is given, and how: `_` itself, `_` with a type, or an underscore-prefixed name anywhere in it.
fn ignoring(pattern: &syn::Pat) -> Option<(Span, String)> {
    if let syn::Pat::Wild(wild) = pattern {
        let [span] = wild.underscore_token.spans;
        return Some((span, String::from("_")));
    }
    if let syn::Pat::Type(typed) = pattern {
        return ignoring(&typed.pat);
    }
    let mut underscored = Underscored { found: None };
    underscored.visit_pat(pattern);
    underscored.found
}

/// The first underscore-prefixed name a pattern binds.
#[derive(Debug)]
struct Underscored {
    /// Where it is, and the name.
    found: Option<(Span, String)>,
}

impl Visit<'_> for Underscored {
    fn visit_pat_ident(&mut self, pattern: &syn::PatIdent) {
        let name = pattern.ident.unraw().to_string();
        if name.starts_with('_') && self.found.is_none() {
            self.found = Some((pattern.ident.span(), name));
        }
        syn::visit::visit_pat_ident(self, pattern);
    }
}

/// Whether `expression` computes a value: a call, a method call or a macro, or something that holds one, a tuple, an array, an `if` or a `match` of them included.
fn computes(expression: &syn::Expr) -> bool {
    if matches!(
        expression,
        syn::Expr::Call(_) | syn::Expr::MethodCall(_) | syn::Expr::Macro(_)
    ) {
        return true;
    }
    if let Some(inner) = around(expression) {
        return computes(inner);
    }
    if let syn::Expr::Block(inner) = expression {
        return block_computes(&inner.block);
    }
    if let syn::Expr::Unsafe(inner) = expression {
        return block_computes(&inner.block);
    }
    if let syn::Expr::Tuple(tuple) = expression {
        return tuple.elems.iter().any(computes);
    }
    if let syn::Expr::Array(array) = expression {
        return array.elems.iter().any(computes);
    }
    if let syn::Expr::If(branches) = expression {
        return block_computes(&branches.then_branch)
            || branches
                .else_branch
                .as_ref()
                .is_some_and(|(_, otherwise)| computes(otherwise));
    }
    if let syn::Expr::Match(arms) = expression {
        return arms.arms.iter().any(|arm| computes(&arm.body));
    }
    false
}

/// The one expression `expression` is written around, if it is an `.await`, a field, a `?`, parentheses, a reference, a cast, a unary operator or an index.
fn around(expression: &syn::Expr) -> Option<&syn::Expr> {
    if let syn::Expr::Await(inner) = expression {
        Some(&inner.base)
    } else if let syn::Expr::Field(inner) = expression {
        Some(&inner.base)
    } else if let syn::Expr::Try(inner) = expression {
        Some(&inner.expr)
    } else if let syn::Expr::Paren(inner) = expression {
        Some(&inner.expr)
    } else if let syn::Expr::Reference(inner) = expression {
        Some(&inner.expr)
    } else if let syn::Expr::Cast(inner) = expression {
        Some(&inner.expr)
    } else if let syn::Expr::Unary(inner) = expression {
        Some(&inner.expr)
    } else if let syn::Expr::Index(inner) = expression {
        Some(&inner.expr)
    } else {
        None
    }
}

/// Whether the value of `block` is a computed one.
fn block_computes(block: &syn::Block) -> bool {
    matches!(block.stmts.last(), Some(syn::Stmt::Expr(value, None)) if computes(value))
}

/// Whether `argument`, a fallback's first argument, is a closure of one input it never reads.
fn ignores_its_input(argument: &syn::Expr) -> bool {
    let syn::Expr::Closure(closure) = argument else {
        return false;
    };
    let inputs: Vec<&syn::Pat> = closure.inputs.iter().collect();
    let [input] = inputs.as_slice() else {
        return false;
    };
    let bound = bindings(input);
    bound.iter().all(|name| name.starts_with('_')) || !mentions(&closure.body, &bound)
}

impl Visit<'_> for Computations<'_, '_> {
    fn visit_expr_method_call(&mut self, call: &syn::ExprMethodCall) {
        let method = call.method.unraw().to_string();
        let span = call.method.span();
        if matches!(method.as_str(), "ok" | "err") && call.args.is_empty() {
            let shape = format!("`.{method}()`");
            self.reading.report(span, Kind::DiscardedResult, &shape);
        } else if FALLBACKS.contains(&method.as_str())
            && call.args.first().is_some_and(ignores_its_input)
        {
            let shape = format!("`.{method}(|_| …)`");
            self.reading.report(span, Kind::DiscardedResult, &shape);
        } else if method == "flatten" && call.args.is_empty() {
            if let Some(source) = self.fallible_source(&call.receiver) {
                let shape = format!("`.flatten()` over `{source}`");
                self.reading.report(span, Kind::DiscardedResult, &shape);
            }
        }
        syn::visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_path(&mut self, path: &syn::ExprPath) {
        let segments: Vec<&syn::PathSegment> = path.path.segments.iter().collect();
        if let [.., owner, method] = segments.as_slice() {
            let owner = owner.ident.unraw().to_string();
            let name = method.ident.unraw().to_string();
            if self.reading.names.results.contains(&owner)
                && matches!(name.as_str(), "ok" | "err" | "into_iter")
            {
                let shape = format!("`Result::{name}`");
                self.reading
                    .report(method.ident.span(), Kind::DiscardedResult, &shape);
            }
        }
        syn::visit::visit_expr_path(self, path);
    }

    fn visit_expr_if(&mut self, expression: &syn::ExprIf) {
        if expression.else_branch.is_none() {
            self.ok_lets(&expression.cond, "if");
        }
        syn::visit::visit_expr_if(self, expression);
    }

    fn visit_expr_while(&mut self, expression: &syn::ExprWhile) {
        self.ok_lets(&expression.cond, "while");
        syn::visit::visit_expr_while(self, expression);
    }

    fn visit_expr_call(&mut self, call: &syn::ExprCall) {
        if let syn::Expr::Path(function) = &*call.func {
            let (last, before) = last_two(&self.reading.names, &function.path);
            let drops = last == "drop" && before.is_none_or(|before| before == "mem");
            let arguments: Vec<&syn::Expr> = call.args.iter().collect();
            let computed = matches!(arguments.as_slice(), [argument] if computes(argument));
            if drops && computed {
                let span = function
                    .path
                    .segments
                    .last()
                    .map_or_else(Span::call_site, |segment| segment.ident.span());
                self.reading.report(
                    span,
                    Kind::DroppedComputation,
                    "`drop(…)` of a computed value",
                );
            }
        }
        syn::visit::visit_expr_call(self, call);
    }

    fn visit_local(&mut self, local: &syn::Local) {
        if let Some(init) = &local.init {
            let ignored = ignoring(&local.pat).filter(|_| computes(&init.expr));
            if let Some((span, name)) = ignored {
                let shape = format!("`let {name} = …`");
                self.reading.report(span, Kind::IgnoredComputation, &shape);
            }
            self.remember(&local.pat, &init.expr);
        }
        syn::visit::visit_local(self, local);
    }

    fn visit_expr_let(&mut self, binding: &syn::ExprLet) {
        self.remember(&binding.pat, &binding.expr);
        syn::visit::visit_expr_let(self, binding);
    }

    fn visit_expr_assign(&mut self, assignment: &syn::ExprAssign) {
        if let syn::Expr::Infer(underscore) = &*assignment.left {
            if computes(&assignment.right) {
                let [span] = underscore.underscore_token.spans;
                self.reading
                    .report(span, Kind::IgnoredComputation, "`_ = …`");
            }
        }
        syn::visit::visit_expr_assign(self, assignment);
    }

    fn visit_item_use(&mut self, item: &syn::ItemUse) {
        for import in imports(&item.tree) {
            if let Some((_, span)) = import.renamed().filter(|_| import.name == "drop") {
                self.reading
                    .report(span, Kind::DroppedComputation, &import.written());
            }
        }
        syn::visit::visit_item_use(self, item);
    }

    fn visit_item_fn(&mut self, item: &syn::ItemFn) {
        self.scoped(|walk| syn::visit::visit_item_fn(walk, item));
    }

    fn visit_impl_item_fn(&mut self, item: &syn::ImplItemFn) {
        self.scoped(|walk| syn::visit::visit_impl_item_fn(walk, item));
    }

    fn visit_trait_item_fn(&mut self, item: &syn::TraitItemFn) {
        self.scoped(|walk| syn::visit::visit_trait_item_fn(walk, item));
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        read_macro(self, &invocation.tokens);
        syn::visit::visit_macro(self, invocation);
    }
}

/// `forgotten-value`, `poison-recovery`, `unbounded-channel`, `unowned-spawn` and `lossy-text`.
struct Runtime<'r, 'a> {
    /// The file.
    reading: &'r mut Reading<'a>,
}

impl Runtime<'_, '_> {
    /// Whether the file may start a thread or a process.
    fn owns_spawns(&self) -> bool {
        self.reading.is_one_of(&SPAWN_OWNERS)
    }

    /// Record every mention of `ManuallyDrop` in `path`.
    fn manually_drop(&mut self, path: &syn::Path) {
        for segment in &path.segments {
            let name = segment.ident.unraw().to_string();
            if self.reading.names.canonical(&name) == "ManuallyDrop" {
                self.reading
                    .report(segment.ident.span(), Kind::ForgottenValue, "`ManuallyDrop`");
            }
        }
    }

    /// Record what an expression's canonical `segments` name.
    fn expression(&mut self, span: Span, written: &str, segments: &[String]) {
        let Some((last, prefix)) = segments.split_last() else {
            return;
        };
        let before = prefix.last().map(String::as_str);
        let kind = if (last == "forget" && before.is_none_or(|before| before == "mem"))
            || OWNERSHIP_ESCAPES.contains(&last.as_str())
        {
            Some(Kind::ForgottenValue)
        } else if last == "clear_poison"
            || (RECOVERIES.contains(&last.as_str())
                && segments.iter().any(|segment| segment == "PoisonError"))
        {
            Some(Kind::PoisonRecovery)
        } else if last == "channel"
            && (before.is_none()
                || segments
                    .iter()
                    .any(|segment| segment == "mpsc" || segment == "mpmc"))
        {
            Some(Kind::UnboundedChannel)
        } else if SPAWNS.contains(&last.as_str()) && !self.owns_spawns() {
            Some(Kind::UnownedSpawn)
        } else if LOSSY.contains(&last.as_str()) {
            Some(Kind::LossyText)
        } else {
            None
        };
        if let Some(kind) = kind {
            let shape = format!("`{written}`");
            self.reading.report(span, kind, &shape);
        }
    }

    /// Record what the expression path `path` names.
    fn expression_path(&mut self, path: &syn::Path) {
        let span = path
            .segments
            .last()
            .map_or_else(Span::call_site, |segment| segment.ident.span());
        let written = path_text(path);
        let segments = self.reading.names.segments(path);
        self.expression(span, &written, &segments);
    }

    /// Record what a called identifier names.
    fn expression_ident(&mut self, ident: &syn::Ident) {
        let written = ident.unraw().to_string();
        let canonical = self.reading.names.canonical(&written).to_owned();
        self.expression(ident.span(), &written, &[canonical]);
    }

    /// Record every guard `visit` finds taken out of a lock's error bound to one of `errors`.
    fn recoveries(&mut self, errors: &BTreeSet<String>, visit: impl FnOnce(&mut Recovered<'_>)) {
        let mut recovered = Recovered {
            errors,
            found: Vec::new(),
        };
        visit(&mut recovered);
        for (span, method) in recovered.found {
            self.reading
                .report(span, Kind::PoisonRecovery, &recovery(&method));
        }
    }
}

/// How taking the guard out of a lock's error with `method` is written, for a message.
fn recovery(method: &str) -> String {
    format!("`.{method}()` of a poisoned lock's error")
}

/// Whether `expression` is a call that fails with a lock's error.
fn locks(expression: &syn::Expr) -> bool {
    if let syn::Expr::Paren(inner) = expression {
        return locks(&inner.expr);
    }
    method_called(expression).is_some_and(|method| LOCKS.contains(&method.as_str()))
}

/// The names `pattern` binds a `Result`'s error to, if it matches `Err`.
fn error_bindings(pattern: &syn::Pat) -> Option<BTreeSet<String>> {
    if let syn::Pat::TupleStruct(tuple) = pattern {
        let named = tuple
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "Err");
        return named.then(|| bindings(pattern));
    }
    if let syn::Pat::Paren(inner) = pattern {
        return error_bindings(&inner.pat);
    }
    let syn::Pat::Or(alternatives) = pattern else {
        return None;
    };
    let bound: BTreeSet<String> = alternatives
        .cases
        .iter()
        .filter_map(error_bindings)
        .flatten()
        .collect();
    (!bound.is_empty()).then_some(bound)
}

/// Whether `expression` names something poisoned: a name or a field whose name says so.
fn names_poison(expression: &syn::Expr) -> bool {
    let says = |name: String| name.to_ascii_lowercase().contains("poison");
    if let syn::Expr::Paren(inner) = expression {
        names_poison(&inner.expr)
    } else if let syn::Expr::Reference(inner) = expression {
        names_poison(&inner.expr)
    } else if let syn::Expr::Path(path) = expression {
        path.path
            .segments
            .last()
            .is_some_and(|segment| says(segment.ident.unraw().to_string()))
    } else if let syn::Expr::Field(field) = expression {
        match &field.member {
            syn::Member::Named(member) => {
                says(member.unraw().to_string()) || names_poison(&field.base)
            },
            syn::Member::Unnamed(_) => names_poison(&field.base),
        }
    } else {
        false
    }
}

/// Every guard taken out of a lock's error bound to one of a set of names.
#[derive(Debug)]
struct Recovered<'a> {
    /// The names the error is bound to.
    errors: &'a BTreeSet<String>,
    /// Where each recovery is, and the method it calls.
    found: Vec<(Span, String)>,
}

impl Visit<'_> for Recovered<'_> {
    fn visit_expr_method_call(&mut self, call: &syn::ExprMethodCall) {
        let method = call.method.unraw().to_string();
        let on_error = if let syn::Expr::Path(path) = bare(&call.receiver) {
            path.path
                .get_ident()
                .is_some_and(|ident| self.errors.contains(&ident.unraw().to_string()))
        } else {
            false
        };
        if on_error && RECOVERIES.contains(&method.as_str()) {
            self.found.push((call.method.span(), method));
        }
        syn::visit::visit_expr_method_call(self, call);
    }
}

impl Visit<'_> for Runtime<'_, '_> {
    fn visit_expr_path(&mut self, path: &syn::ExprPath) {
        if path.path.segments.len() > 1 {
            self.expression_path(&path.path);
        }
        self.manually_drop(&path.path);
        syn::visit::visit_expr_path(self, path);
    }

    fn visit_expr_call(&mut self, call: &syn::ExprCall) {
        if let syn::Expr::Path(function) = &*call.func {
            if let Some(ident) = function.path.get_ident() {
                self.expression_ident(ident);
            }
        }
        syn::visit::visit_expr_call(self, call);
    }

    fn visit_type_path(&mut self, path: &syn::TypePath) {
        self.manually_drop(&path.path);
        syn::visit::visit_type_path(self, path);
    }

    fn visit_expr_method_call(&mut self, call: &syn::ExprMethodCall) {
        let method = call.method.unraw().to_string();
        let span = call.method.span();
        if OWNERSHIP_ESCAPES.contains(&method.as_str()) {
            let shape = format!("`.{method}()`");
            self.reading.report(span, Kind::ForgottenValue, &shape);
        }
        if SPAWNS.contains(&method.as_str()) && !self.owns_spawns() {
            let shape = format!("`.{method}(…)`");
            self.reading.report(span, Kind::UnownedSpawn, &shape);
        }
        if method == "clear_poison" {
            self.reading
                .report(span, Kind::PoisonRecovery, "`.clear_poison()`");
        }
        if RECOVERIES.contains(&method.as_str()) && names_poison(&call.receiver) {
            self.reading
                .report(span, Kind::PoisonRecovery, &recovery(&method));
        }
        if LOSSY.contains(&method.as_str()) {
            let shape = format!("`.{method}()`");
            self.reading.report(span, Kind::LossyText, &shape);
        }
        let handler = call
            .args
            .first()
            .filter(|_| ERROR_HANDLERS.contains(&method.as_str()) && locks(&call.receiver));
        if let Some(syn::Expr::Closure(handler)) = handler {
            let errors: BTreeSet<String> = handler.inputs.iter().flat_map(bindings).collect();
            self.recoveries(&errors, |recovered| recovered.visit_expr(&handler.body));
        }
        syn::visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_match(&mut self, expression: &syn::ExprMatch) {
        if locks(&expression.expr) {
            for arm in &expression.arms {
                if let Some(errors) = error_bindings(&arm.pat) {
                    self.recoveries(&errors, |recovered| recovered.visit_expr(&arm.body));
                }
            }
        }
        syn::visit::visit_expr_match(self, expression);
    }

    fn visit_expr_if(&mut self, expression: &syn::ExprIf) {
        let errors = if let syn::Expr::Let(binding) = &*expression.cond {
            locks(&binding.expr)
                .then(|| error_bindings(&binding.pat))
                .flatten()
        } else {
            None
        };
        if let Some(errors) = errors {
            self.recoveries(&errors, |recovered| {
                recovered.visit_block(&expression.then_branch);
            });
        }
        syn::visit::visit_expr_if(self, expression);
    }

    fn visit_item_use(&mut self, item: &syn::ItemUse) {
        for import in imports(&item.tree) {
            let Some((_, span)) = import.renamed() else {
                continue;
            };
            let kind = match import.name.as_str() {
                "forget" | "leak" | "into_raw" | "ManuallyDrop" => Some(Kind::ForgottenValue),
                "PoisonError" => Some(Kind::PoisonRecovery),
                "channel" => Some(Kind::UnboundedChannel),
                "spawn" if !self.owns_spawns() => Some(Kind::UnownedSpawn),
                _ => None,
            };
            if let Some(kind) = kind {
                self.reading.report(span, kind, &import.written());
            }
        }
        syn::visit::visit_item_use(self, item);
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        read_macro(self, &invocation.tokens);
        syn::visit::visit_macro(self, invocation);
    }
}

/// `unchecked-cast`, `unstated-saturation` and `wrapping-counter`.
struct Numbers<'r, 'a> {
    /// The file.
    reading: &'r mut Reading<'a>,
}

impl Numbers<'_, '_> {
    /// Whether a value may saturate where the walk is: in a home of the integer contract.
    fn may_saturate(&self) -> bool {
        self.reading.is_one_of(&SATURATION_HOMES)
    }

    /// Record `name`, written as `shape` at `span`, if it is a saturating or a wrapping operation.
    fn operation(&mut self, name: &str, span: Span, shape: &str) {
        if name.starts_with("saturating_") && !self.may_saturate() {
            self.reading.report(span, Kind::UnstatedSaturation, shape);
        }
        let wraps = name.starts_with("wrapping_") || name == "fetch_add" || name == "fetch_sub";
        if wraps {
            self.reading.report(span, Kind::WrappingCounter, shape);
        }
    }

    /// Record every mention in `path` of `std::num`'s `Saturating` or `Wrapping`.
    fn number_types(&mut self, path: &syn::Path) {
        let mut before: Option<String> = None;
        for segment in &path.segments {
            let name = segment.ident.unraw().to_string();
            let from_num = before.as_deref().is_none_or(|before| before == "num");
            let span = segment.ident.span();
            if from_num && name == "Saturating" && !self.may_saturate() {
                self.reading
                    .report(span, Kind::UnstatedSaturation, "`Saturating`");
            }
            if from_num && name == "Wrapping" {
                self.reading
                    .report(span, Kind::WrappingCounter, "`Wrapping`");
            }
            before = Some(name);
        }
    }
}

/// How the `as` to `target` is written, if it is a numeric or pointer cast: to a named type other than `char`, to a raw pointer, or to `_`.
fn cast_target(target: &syn::Type) -> Option<String> {
    if let syn::Type::Paren(inner) = target {
        return cast_target(&inner.elem);
    }
    if matches!(target, syn::Type::Ptr(_)) {
        return Some(String::from("`as` a raw pointer"));
    }
    if matches!(target, syn::Type::Infer(_)) {
        return Some(String::from("`as _`"));
    }
    let syn::Type::Path(path) = target else {
        return None;
    };
    let last = path.path.segments.last()?;
    let name = last.ident.unraw().to_string();
    (last.arguments.is_empty() && name != "char").then(|| format!("`as {name}`"))
}

/// How `call` is written, if it answers a failed conversion or checked operation with a bound: `try_from(…).unwrap_or(u32::MAX)`, say, or the same bound as the default of `map_or` or `map_or_else`.
fn saturated_fallback(call: &syn::ExprMethodCall) -> Option<String> {
    let method = call.method.unraw().to_string();
    let fallback = match (method.as_str(), call.args.first()) {
        ("unwrap_or" | "map_or", Some(value)) => value,
        ("unwrap_or_else" | "map_or_else", Some(syn::Expr::Closure(closure))) => &closure.body,
        _ => return None,
    };
    let bound = bound(fallback)?;
    let receiver = bare(&call.receiver);
    let source = match method_called(receiver) {
        Some(checked) if checked == "try_into" || checked.starts_with("checked_") => {
            format!(".{checked}")
        },
        _ => function_called(receiver).filter(|name| name == "try_from")?,
    };
    Some(format!("`{source}(…).{method}({bound})`"))
}

/// How `expression` is written, if it is a type's `MAX` or `MIN`, or a block or an `if` whose every value is one.
fn bound(expression: &syn::Expr) -> Option<String> {
    if let syn::Expr::Paren(inner) = expression {
        bound(&inner.expr)
    } else if let syn::Expr::Cast(inner) = expression {
        bound(&inner.expr)
    } else if let syn::Expr::Block(inner) = expression {
        block_bound(&inner.block)
    } else if let syn::Expr::If(branches) = expression {
        let (_, otherwise) = branches.else_branch.as_ref()?;
        let then = block_bound(&branches.then_branch)?;
        let otherwise = bound(otherwise)?;
        Some(format!("{then} or {otherwise}"))
    } else if let syn::Expr::Path(path) = expression {
        path.path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "MAX" || segment.ident == "MIN")
            .then(|| path_text(&path.path))
    } else {
        None
    }
}

/// How the value of `block` is written, if it is a type's `MAX` or `MIN`.
fn block_bound(block: &syn::Block) -> Option<String> {
    if let Some(syn::Stmt::Expr(value, None)) = block.stmts.last() {
        bound(value)
    } else {
        None
    }
}

impl Visit<'_> for Numbers<'_, '_> {
    fn visit_expr_cast(&mut self, cast: &syn::ExprCast) {
        if let Some(shape) = cast_target(&cast.ty) {
            self.reading
                .report(cast.as_token.span, Kind::UncheckedCast, &shape);
        }
        syn::visit::visit_expr_cast(self, cast);
    }

    fn visit_expr_method_call(&mut self, call: &syn::ExprMethodCall) {
        let method = call.method.unraw().to_string();
        let span = call.method.span();
        self.operation(&method, span, &format!("`.{method}(…)`"));
        let fallback = saturated_fallback(call).filter(|_| !self.may_saturate());
        if let Some(shape) = fallback {
            self.reading.report(span, Kind::UnstatedSaturation, &shape);
        }
        syn::visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_path(&mut self, path: &syn::ExprPath) {
        if let Some(last) = path.path.segments.last() {
            let shape = format!("`{}`", path_text(&path.path));
            self.operation(&last.ident.unraw().to_string(), last.ident.span(), &shape);
        }
        self.number_types(&path.path);
        syn::visit::visit_expr_path(self, path);
    }

    fn visit_type_path(&mut self, path: &syn::TypePath) {
        self.number_types(&path.path);
        syn::visit::visit_type_path(self, path);
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        read_macro(self, &invocation.tokens);
        syn::visit::visit_macro(self, invocation);
    }
}

/// `direct-json-input`.
struct Json<'r, 'a> {
    /// The file.
    reading: &'r mut Reading<'a>,
}

impl Json<'_, '_> {
    /// Whether the file is one of the designated JSON readers.
    fn reads_json(&self) -> bool {
        self.reading.is_one_of(&JSON_READERS)
    }

    /// Where `path` names a `serde_json` reader, if it does: a reader below `serde_json`, or `from_str` below its `Value`.
    fn reader(&self, path: &syn::Path) -> Option<Span> {
        let below_json = path
            .segments
            .iter()
            .any(|segment| segment.ident == "serde_json");
        let reads_value = self.reading.names.json_value_path(path);
        path.segments
            .iter()
            .find(|segment| {
                let name = segment.ident.unraw().to_string();
                (below_json && JSON_READER_ITEMS.contains(&name.as_str()))
                    || (reads_value && name == "from_str")
            })
            .map(|segment| segment.ident.span())
    }

    /// Record a `.parse()` at `span` that reads JSON.
    fn parse(&mut self, span: Span) {
        self.reading.report(
            span,
            Kind::DirectJsonInput,
            "`.parse()` into `serde_json`'s `Value`",
        );
    }
}

impl Visit<'_> for Json<'_, '_> {
    fn visit_path(&mut self, path: &syn::Path) {
        let reader = self.reader(path).filter(|_| !self.reads_json());
        if let Some(span) = reader {
            let shape = format!("`{}`", path_text(path));
            self.reading.report(span, Kind::DirectJsonInput, &shape);
        }
        syn::visit::visit_path(self, path);
    }

    fn visit_expr_method_call(&mut self, call: &syn::ExprMethodCall) {
        let into_value = call.turbofish.as_ref().is_some_and(|arguments| {
            arguments.args.iter().any(|argument| {
                matches!(argument, syn::GenericArgument::Type(held) if self.reading.names.json_value(held))
            })
        });
        if call.method == "parse" && into_value && !self.reads_json() {
            self.parse(call.method.span());
        }
        syn::visit::visit_expr_method_call(self, call);
    }

    fn visit_local(&mut self, local: &syn::Local) {
        let typed = if let syn::Pat::Type(typed) = &local.pat {
            self.reading.names.json_value(&typed.ty)
        } else {
            false
        };
        let parsed = local.init.as_ref().and_then(|init| {
            if let syn::Expr::MethodCall(call) = unwrapped(&init.expr) {
                let bare_parse = call.method == "parse" && call.turbofish.is_none();
                bare_parse.then(|| call.method.span())
            } else {
                None
            }
        });
        let read = parsed.filter(|_| typed && !self.reads_json());
        if let Some(span) = read {
            self.parse(span);
        }
        syn::visit::visit_local(self, local);
    }

    fn visit_item_use(&mut self, item: &syn::ItemUse) {
        for import in imports(&item.tree) {
            let reader = import.below_json()
                && (JSON_READER_ITEMS.contains(&import.name.as_str())
                    || import.name == "de"
                    || import.name == "*");
            let renamed_crate =
                import.path.is_empty() && import.name == "serde_json" && import.renamed().is_some();
            if (reader || renamed_crate) && !self.reads_json() {
                let span = import.renamed().map_or(import.span, |(_, span)| span);
                self.reading
                    .report(span, Kind::DirectJsonInput, &import.written());
            }
        }
        syn::visit::visit_item_use(self, item);
    }

    fn visit_item_extern_crate(&mut self, item: &syn::ItemExternCrate) {
        let renamed = item
            .rename
            .as_ref()
            .filter(|_| item.ident == "serde_json" && !self.reads_json());
        if let Some((_, renamed)) = renamed {
            let shape = format!("`extern crate serde_json as {renamed}`");
            self.reading
                .report(renamed.span(), Kind::DirectJsonInput, &shape);
        }
        syn::visit::visit_item_extern_crate(self, item);
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        read_macro(self, &invocation.tokens);
        syn::visit::visit_macro(self, invocation);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::lints::{Kind, scan_source};

    /// `lines`, one line of a Rust file each, joined into the file.
    fn file(lines: &[&str]) -> String {
        let mut text = lines.join("\n");
        text.push('\n');
        text
    }

    /// Every finding of `kind` in the Rust file of `lines`, read as the file at `path`, as its line and message.
    fn found_at(path: &str, kind: Kind, lines: &[&str]) -> Vec<(usize, String)> {
        scan_source(Path::new("."), path, &file(lines))
            .expect("the source parses")
            .findings
            .into_iter()
            .filter(|finding| finding.kind == kind)
            .map(|finding| (finding.line, finding.message))
            .collect()
    }

    /// Every finding of `kind` in the Rust file of `lines`, read as a library source.
    fn found(kind: Kind, lines: &[&str]) -> Vec<(usize, String)> {
        found_at("crates/x/src/lib.rs", kind, lines)
    }

    /// The line of every finding of `kind` in the Rust file of `lines`, read as the file at `path`.
    fn lines_at(path: &str, kind: Kind, lines: &[&str]) -> Vec<usize> {
        found_at(path, kind, lines)
            .into_iter()
            .map(|(line, _)| line)
            .collect()
    }

    /// The line of every finding of `kind` in the Rust file of `lines`, read as a library source.
    fn lines(kind: Kind, lines: &[&str]) -> Vec<usize> {
        lines_at("crates/x/src/lib.rs", kind, lines)
    }

    #[test]
    fn a_result_whose_error_is_a_string_is_refused_however_the_string_is_held() {
        let text = [
            "fn a() -> Result<(), String> { todo!() }",
            "fn b() -> Result<u8, &'static str> { todo!() }",
            "fn c() -> std::result::Result<u8, Box<str>> { todo!() }",
            "fn d(held: Result<u8, Cow<'_, str>>) {}",
            "fn e() -> io::Result<u8> { todo!() }",
            "fn f() -> Result<u8, Error> { todo!() }",
            "fn g() { let all: Vec<Result<u8, (String)>> = Vec::new(); }",
            "fn h() { let one = Result::<u8, String>::Ok(1); }",
            "fn i() -> Result<Option<String>, Error> { todo!() }",
            "fn j() -> Result<u8, Vec<String>> { todo!() }",
            "fn k() -> Result<u8, Arc<Rc<&str>>> { todo!() }",
        ];
        assert_eq!(lines(Kind::StringError, &text), [1, 2, 3, 4, 7, 8, 11]);
        let found = found(Kind::StringError, &text);
        assert_eq!(found[0].1, "`Result<_, String>` at column 11");
        assert_eq!(found[1].1, "`Result<_, &str>` at column 11");
        assert_eq!(found[2].1, "`Result<_, Box<str>>` at column 24");
        assert_eq!(found[3].1, "`Result<_, Cow<str>>` at column 12");
        assert_eq!(found[6].1, "`Result<_, Arc<Rc<&str>>>` at column 11");
    }

    #[test]
    fn a_result_whose_error_is_the_unit_type_is_refused_and_one_whose_value_is_not() {
        let text = [
            "fn a() -> Result<u8, ()> { todo!() }",
            "fn b() -> Result<(), ()> { todo!() }",
            "type Nothing = ();",
            "fn c() -> Result<u8, Nothing> { todo!() }",
            "fn d() -> Result<(), Error> { todo!() }",
            "fn e() -> Result<u8, ((), ())> { todo!() }",
            "fn f() -> Result<u8, (Nothing)> { todo!() }",
        ];
        let found = found(Kind::UnitError, &text);
        assert_eq!(
            found,
            [
                (1, "`Result<_, ()>` at column 11".to_owned()),
                (2, "`Result<_, ()>` at column 11".to_owned()),
                (4, "`Result<_, Nothing>` at column 11".to_owned()),
                (7, "`Result<_, Nothing>` at column 11".to_owned()),
            ]
        );
        assert!(lines(Kind::StringError, &text).is_empty());
    }

    #[test]
    fn an_alias_and_a_rename_are_followed_within_the_file_in_any_order() {
        let text = [
            "use std::string::String as Text;",
            "use std::result::Result as Outcome;",
            "type Held = Box<Message>;",
            "type Message = Text;",
            "fn a() -> Outcome<u8, Held> { todo!() }",
            "fn b() -> Result<u8, Message> { todo!() }",
            "use std::primitive::{str as Chars, u8 as _};",
            "fn c() -> Result<u8, &'static Chars> { todo!() }",
            "use other::String as String;",
            "fn d() -> Outcome<u8, Error> { todo!() }",
        ];
        let found = found(Kind::StringError, &text);
        assert_eq!(
            found,
            [
                (5, "`Result<_, Held>` at column 11".to_owned()),
                (6, "`Result<_, Message>` at column 11".to_owned()),
                (8, "`Result<_, &Chars>` at column 11".to_owned()),
            ]
        );
    }

    #[test]
    fn a_result_turned_into_an_option_or_an_iterator_is_refused() {
        let text = [
            "fn a() { let value = parse().ok(); }",
            "fn b() { let error = parse().err(); }",
            "fn c() { let all: Vec<u8> = read().filter_map(Result::ok).collect(); }",
            "fn d() { let all = read().flat_map(std::result::Result::into_iter); }",
            "fn e() { let failures = read().filter_map(Result::err); }",
            "fn f() { let some = value.ok_or(Error::Missing)?; let right = parse().is_ok(); }",
            "fn g() { let odd = value.ok(1); let path = Option::ok; }",
        ];
        let found = found(Kind::DiscardedResult, &text);
        assert_eq!(
            found,
            [
                (1, "`.ok()` at column 30".to_owned()),
                (2, "`.err()` at column 30".to_owned()),
                (3, "`Result::ok` at column 55".to_owned()),
                (4, "`Result::into_iter` at column 57".to_owned()),
                (5, "`Result::err` at column 51".to_owned()),
            ]
        );
    }

    #[test]
    fn an_if_let_ok_without_an_else_and_a_while_let_ok_are_refused() {
        let text = [
            "fn a() {",
            "    if let Ok(value) = parse() { use_it(value); }",
            "    if let Ok(value) = parse() { use_it(value); } else { report(); }",
            "    if let Some(Ok(value)) = next() { use_it(value); }",
            "    if let Result::Ok(value) = parse() {}",
            "    if ready && let Ok(value) = parse() {}",
            "    if (let Ok(value) = parse()) {}",
            "    while let Ok(line) = read() { use_it(line); }",
            "    if let Status::Ok = status {}",
            "    if let Err(error) = parse() { report(error); }",
            "    let Ok(value) = parse() else { return };",
            "    if let Ok(first) = parse() {} else if let Ok(second) = parse() {}",
            "    if let Some(value) = parse() {}",
            "    if let Ok(Some(value)) = parse() {}",
            "}",
        ];
        assert_eq!(
            lines(Kind::DiscardedResult, &text),
            [2, 4, 5, 6, 7, 8, 12, 14]
        );
        let found = found(Kind::DiscardedResult, &text);
        assert_eq!(found[0].1, "`if let Ok(…)` at column 12");
        assert_eq!(found[5].1, "`while let Ok(…)` at column 15");
        assert_eq!(found[6].1, "`if let Ok(…)` at column 47");
    }

    #[test]
    fn a_fallback_that_never_reads_the_error_it_is_handed_is_refused() {
        let text = [
            "fn a() {",
            "    let a = parse().unwrap_or_else(|_| 0);",
            "    let b = parse().or_else(|_error| retry());",
            "    let c = parse().map_or_else(|error| 0, |value| value);",
            "    let d = parse().unwrap_or_else(|(first, second)| 0);",
            "    let e = parse().unwrap_or_else(|error| error.len());",
            "    let f = parse().unwrap_or_else(|error| format!(\"{error}\"));",
            "    let g = parse().unwrap_or_else(|error| panic!(\"{}\", error));",
            concat!(
                "    let h = parse().unwrap_or_else(|error| format!(\"{",
                "error:?}\"));"
            ),
            "    let i = maybe().unwrap_or_else(|| 0);",
            "    let j = parse().unwrap_or_else(recover);",
            "    let k = parse().map_or_else(|error, other| 0, |value| value);",
            "    let l = parse().unwrap_or_else(|error| Report { error });",
            "    let m = parse().unwrap_or_else(|error| panic!(\"{}\", describe(error)));",
            "}",
        ];
        let found = found(Kind::DiscardedResult, &text);
        assert_eq!(
            found,
            [
                (2, "`.unwrap_or_else(|_| …)` at column 21".to_owned()),
                (3, "`.or_else(|_| …)` at column 21".to_owned()),
                (4, "`.map_or_else(|_| …)` at column 21".to_owned()),
                (5, "`.unwrap_or_else(|_| …)` at column 21".to_owned()),
            ]
        );
    }

    #[test]
    fn a_flatten_over_a_listing_or_a_reader_is_refused_and_one_over_options_is_not() {
        let text = [
            "fn a(path: &Path) -> io::Result<()> {",
            "    for entry in fs::read_dir(path)?.flatten() {}",
            "    for line in reader.lines().flatten() {}",
            "    let entries = fs::read_dir(path)?;",
            "    for entry in entries.flatten() {}",
            "    let Ok(listing) = path.read_dir() else { return Ok(()) };",
            "    for entry in listing.into_iter().by_ref().flatten() {}",
            "    let bytes = file.bytes().collect::<Vec<_>>();",
            "    Ok(())",
            "}",
            "fn b(entries: Vec<Option<u8>>) {",
            "    for entry in entries.iter().flatten() {}",
            "    for entry in entries.flatten() {}",
            "    let nested = maybe().flatten();",
            "    let pairs = (fs::read_dir(p), 1).flatten();",
            "}",
            "fn c() { for line in stdin().lock().lines().flatten() {} }",
            "trait Listing { fn d(&self) { let entries = fs::read_dir(\".\"); } }",
            "fn e(entries: Vec<Option<u8>>) { for entry in entries.into_iter().flatten() {} }",
        ];
        let found = found(Kind::DiscardedResult, &text);
        assert_eq!(
            found,
            [
                (2, "`.flatten()` over `read_dir` at column 38".to_owned()),
                (3, "`.flatten()` over `lines` at column 32".to_owned()),
                (5, "`.flatten()` over `entries` at column 26".to_owned()),
                (7, "`.flatten()` over `listing` at column 47".to_owned()),
                (17, "`.flatten()` over `lines` at column 45".to_owned()),
            ]
        );
    }

    #[test]
    fn a_drop_of_a_computed_value_is_refused_and_a_drop_that_ends_a_lifetime_is_not() {
        let text = [
            "use std::mem::drop as release;",
            "fn a() {",
            "    drop(write());",
            "    mem::drop(lock.lock());",
            "    std::mem::drop(parse()?);",
            "    drop(&compute());",
            "    drop((first(), second));",
            "    drop({ compute() });",
            "    release(write());",
            "    drop(guard);",
            "    drop(self.handle);",
            "    drop(first, second);",
            "    other::drop(write());",
            "    handle.drop();",
            "    drop(compute().field);",
            "    drop(!compute());",
            "    drop(table[index()]);",
            "    drop(compute() as u8);",
            "    drop(async_work().await);",
            "    factory()(write());",
            "}",
        ];
        assert_eq!(
            lines(Kind::DroppedComputation, &text),
            [1, 3, 4, 5, 6, 7, 8, 9, 15, 16, 18, 19]
        );
        let found = found(Kind::DroppedComputation, &text);
        assert_eq!(found[0].1, "`use std::mem::drop as release` at column 23");
        assert_eq!(found[1].1, "`drop(…)` of a computed value at column 5");
    }

    #[test]
    fn a_computed_value_bound_to_nothing_is_refused() {
        let text = [
            "fn a() {",
            "    let _ = write();",
            "    let _: u8 = parse()?;",
            "    let _guard = lock.lock();",
            "    let (_first, second) = pair();",
            "    _ = write();",
            "    let _ = (resource.family(), resource.metrics());",
            "    let _ = [compute()];",
            "    let _ = { compute() };",
            "    let _ = unsafe { compute() };",
            "    let _ = format!(\"{value}\");",
            "    let _ = value;",
            "    let _ = cell.field;",
            "    let (_, second) = pair();",
            "    let _ = { compute(); };",
            "    let named = write();",
            "    first = write();",
            "    let _unused = 5;",
            "    let _ = pending.await;",
            "    let _ = compute().await;",
            "    let _ = (write());",
            "    let later;",
            "    let _ = if ready { write() } else { value };",
            "    let _ = if ready { value } else if other { write() } else { value };",
            "    let _ = if ready { value } else { value };",
            "    let _ = match ready { true => write(), false => value };",
            "    let _ = match ready { true => value, false => value };",
            "    let _ = if ready { value };",
            "}",
        ];
        assert_eq!(
            lines(Kind::IgnoredComputation, &text),
            [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 20, 21, 23, 24, 26]
        );
        let found = found(Kind::IgnoredComputation, &text);
        assert_eq!(found[0].1, "`let _ = …` at column 9");
        assert_eq!(found[2].1, "`let _guard = …` at column 9");
        assert_eq!(found[3].1, "`let _first = …` at column 10");
        assert_eq!(found[4].1, "`_ = …` at column 5");
    }

    #[test]
    fn a_forgotten_value_is_refused_behind_any_name_and_any_cfg() {
        let text = [
            "use std::mem::ManuallyDrop as Held;",
            "use std::mem::forget as leak;",
            "use std::boxed::Box::leak as strand;",
            "use std::boxed::Box::into_raw as raw;",
            "use std::boxed::Box::{self, leak as grouped};",
            "fn a(value: Value, text: String) {",
            "    mem::forget(value);",
            "    std::mem::forget(value);",
            "    forget(value);",
            "    leak(value);",
            "    let kept = ManuallyDrop::new(value);",
            "    let typed: ManuallyDrop<u8> = Held::new(1);",
            "    Box::leak(text.into_boxed_str());",
            "    std::boxed::Box::into_raw(Box::new(value));",
            "    strand(Box::new(value));",
            "    raw(Box::new(value));",
            "    grouped(Box::new(value));",
            "    text.leak();",
            "    value.into_raw();",
            "    let forget = 1;",
            "    let later = forget;",
            "    cache.forget(key);",
            "    other::forget(value);",
            "}",
            "#[cfg(kani)]",
            "mod proofs { fn f() { core::mem::forget(1) } }",
            "use std::mem::ManuallyDrop;",
            "use std::{mem as memory};",
            "fn b(value: Value) { memory::forget(value); }",
        ];
        assert_eq!(
            lines(Kind::ForgottenValue, &text),
            [
                1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 12, 12, 13, 14, 15, 16, 17, 18, 19, 26, 29
            ]
        );
        let found = found(Kind::ForgottenValue, &text);
        assert_eq!(
            found[0].1,
            "`use std::mem::ManuallyDrop as Held` at column 31"
        );
        assert_eq!(found[5].1, "`mem::forget` at column 10");
        assert_eq!(found[9].1, "`ManuallyDrop` at column 16");
        assert_eq!(found[12].1, "`Box::leak` at column 10");
        assert_eq!(found[18].1, "`.into_raw()` at column 11");
    }

    #[test]
    fn a_guard_taken_out_of_a_poisoned_lock_is_refused() {
        let text = [
            "use std::sync::PoisonError as Poisoned;",
            "fn a(lock: &Mutex<u8>) {",
            "    lock.clear_poison();",
            "    let guard = lock.lock().unwrap_or_else(PoisonError::into_inner);",
            "    let guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());",
            "    let guard = lock.lock().unwrap_or_else(|error| error.into_inner());",
            "    let guard = match lock.lock() { Ok(guard) => guard, Err(error) => error.into_inner() };",
            "    if let Err(error) = lock.write() { error.get_ref(); }",
            "    let guard = lock.read().unwrap_or_else(Poisoned::get_mut);",
            "    let inner = self.poisoned.get_mut();",
            "    let inner = (&poison).get_ref();",
            "    let guard = match (lock.try_lock()) { Err(error) | Err(error) => error.into_inner(), (Err(other)) => other.get_mut() };",
            "    let inner = cell.into_inner();",
            "    let text = lock.lock().map_err(|error| error.to_string());",
            "    let guard = match lock.lock() { Ok(guard) => guard, Err(error) => panic!() };",
            "    let value = match parse() { Err(error) => error.into_inner() };",
            "    if let Err(error) = parse() { error.into_inner(); }",
            "    if let Ok(guard) = lock.lock() { guard.into_inner(); } else {}",
            "    let guard = lock.lock().unwrap_or_else(recover);",
            "    let inner = self.state.0.into_inner();",
            "    let inner = self.poisoned.0.get_ref();",
            "    let inner = make().into_inner();",
            "    let guard = lock.lock().unwrap_or_else(|error| make().into_inner());",
            "    let made = factory()(lock);",
            "    let held = match lock.lock() { result => result };",
            "    let error = PoisonError::new(value);",
            "    let inner = Cell::into_inner(cell);",
            "}",
        ];
        assert_eq!(
            lines(Kind::PoisonRecovery, &text),
            [1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 12, 21]
        );
        let found = found(Kind::PoisonRecovery, &text);
        assert_eq!(
            found[0].1,
            "`use std::sync::PoisonError as Poisoned` at column 31"
        );
        assert_eq!(found[1].1, "`.clear_poison()` at column 10");
        assert_eq!(found[2].1, "`PoisonError::into_inner` at column 57");
        assert_eq!(
            found[3].1,
            "`.into_inner()` of a poisoned lock's error at column 64"
        );
        assert_eq!(found[7].1, "`Poisoned::get_mut` at column 54");
    }

    #[test]
    fn an_unbounded_channel_is_refused_and_a_bounded_one_is_not() {
        let text = [
            "use std::sync::mpsc::channel as make;",
            "fn a() {",
            "    let (sender, receiver) = mpsc::channel();",
            "    let pair = std::sync::mpsc::channel::<u8>();",
            "    let pair = channel();",
            "    let pair = make();",
            "    let pair = std::sync::mpmc::channel::<u8>();",
            "    let bounded = mpsc::sync_channel(1);",
            "    let channel = 1;",
            "    let named = channel;",
            "    let other = crossbeam::channel::bounded(1);",
            "    let foreign = other::channel();",
            "}",
            "use std::sync::{mpsc::{self as queue}};",
            "fn b() { let pair = queue::channel::<u8>(); }",
        ];
        assert_eq!(lines(Kind::UnboundedChannel, &text), [1, 3, 4, 5, 6, 7, 15]);
        assert_eq!(
            found(Kind::UnboundedChannel, &text)[1].1,
            "`mpsc::channel` at column 36"
        );
    }

    #[test]
    fn a_spawn_outside_the_two_process_owners_is_refused() {
        let text = [
            "use std::thread::spawn as start;",
            "fn a() {",
            "    let worker = thread::spawn(|| work());",
            "    let worker = std::thread::spawn(work);",
            "    let child = Command::new(\"engine\").spawn()?;",
            "    let worker = thread::Builder::new().spawn(work)?;",
            "    thread::scope(|scope| { scope.spawn(|| work()); });",
            "    let worker = spawn(work);",
            "    let worker = start(work);",
            "    let spawn = 1;",
            "    let named = spawn;",
            "    let output = Command::new(\"engine\").output()?;",
            "}",
        ];
        assert_eq!(lines(Kind::UnownedSpawn, &text), [1, 3, 4, 5, 6, 7, 8, 9]);
        let found = found(Kind::UnownedSpawn, &text);
        assert_eq!(found[1].1, "`thread::spawn` at column 26");
        assert_eq!(found[3].1, "`.spawn(…)` at column 40");
        for owner in [
            "xtask/src/process.rs",
            "crates/jlreq-conformance/src/runner/process.rs",
        ] {
            assert!(
                lines_at(owner, Kind::UnownedSpawn, &text).is_empty(),
                "{owner}"
            );
        }
    }

    #[test]
    fn a_lossy_decoding_is_refused_and_an_exact_one_is_not() {
        let text = [
            "fn a() {",
            "    let text = String::from_utf8_lossy(&bytes);",
            "    let text = path.to_string_lossy();",
            "    let text = String::from_utf16_lossy(&units);",
            "    let decode = String::from_utf8_lossy;",
            "    let text = String::from_utf8(bytes)?;",
            "    let text = path.to_str();",
            "}",
        ];
        let found = found(Kind::LossyText, &text);
        assert_eq!(
            found,
            [
                (2, "`String::from_utf8_lossy` at column 24".to_owned()),
                (3, "`.to_string_lossy()` at column 21".to_owned()),
                (4, "`String::from_utf16_lossy` at column 24".to_owned()),
                (5, "`String::from_utf8_lossy` at column 26".to_owned()),
            ]
        );
    }

    #[test]
    fn a_numeric_or_pointer_cast_is_refused_and_a_coercion_is_not() {
        let text = [
            "fn a() {",
            "    let wide = narrow as u64;",
            "    let index = value as usize;",
            "    let raw = pointer as *const u8;",
            "    let guess = value as _;",
            "    let em = value as Em720;",
            "    let bracketed = value as (u8);",
            "    let letter = byte as char;",
            "    let shown = &value as &dyn Debug;",
            "    let function = handler as fn();",
            "    let boxed = Box::new(value) as Box<dyn Error>;",
            "    let slice = &array as &[u8];",
            "}",
            "#[cfg(kani)]",
            "mod proofs { fn f(x: f32) -> i32 { x as i32 } }",
        ];
        let found = found(Kind::UncheckedCast, &text);
        assert_eq!(
            found,
            [
                (2, "`as u64` at column 23".to_owned()),
                (3, "`as usize` at column 23".to_owned()),
                (4, "`as` a raw pointer at column 23".to_owned()),
                (5, "`as _` at column 23".to_owned()),
                (6, "`as Em720` at column 20".to_owned()),
                (7, "`as u8` at column 27".to_owned()),
                (15, "`as i32` at column 38".to_owned()),
            ]
        );
    }

    #[test]
    fn a_saturation_outside_the_integer_contract_is_refused() {
        let text = [
            "fn a() {",
            "    let sum = first.saturating_add(second);",
            "    let difference = u32::saturating_sub(first, second);",
            "    let total = values.iter().fold(0, u32::saturating_add);",
            "    let clamped = Saturating(5_u8);",
            "    let typed: std::num::Saturating<u8> = held;",
            "    let line = u32::try_from(index).unwrap_or(u32::MAX);",
            "    let small: u8 = (value.try_into()).unwrap_or(u8::MAX);",
            "    let product = first.checked_mul(second).unwrap_or(u64::MAX);",
            "    let least = i64::try_from(value).unwrap_or_else(|_| i64::MIN);",
            "    let widened = i64::try_from(value).unwrap_or((i32::MAX as i64));",
            "    let sentinel = values.get(0).copied().unwrap_or(usize::MAX);",
            "    let zero = u32::try_from(index).unwrap_or(0);",
            "    let refused = first.checked_add(second).ok_or(Overflow)?;",
            "    let other = Mode::Saturating;",
            "    let bounded = u32::try_from(index).unwrap_or_else(recover);",
            "    let named = u32::try_from(index).unwrap_or(LIMIT);",
            "    let made = factory()(index).unwrap_or(u32::MAX);",
            "    let clamped = i32::try_from(value).unwrap_or_else(|_| if value < 0 { i32::MIN } else { { i32::MAX } });",
            "    let half = i32::try_from(value).unwrap_or_else(|_| if value < 0 { i32::MIN } else { 0 });",
            "    let open = i32::try_from(value).unwrap_or_else(|_| if value < 0 { i32::MIN });",
            "    let early = i32::try_from(value).unwrap_or_else(|_| { i32::MAX; });",
            "    let mapped = u8::try_from(value).map_or(u8::MAX, |narrow| narrow);",
            "    let lazy = u8::try_from(value).map_or_else(|_| u8::MIN, |narrow| narrow);",
            "}",
        ];
        assert_eq!(
            lines(Kind::UnstatedSaturation, &text),
            [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 19, 23, 24]
        );
        let found = found(Kind::UnstatedSaturation, &text);
        assert_eq!(found[0].1, "`.saturating_add(…)` at column 21");
        assert_eq!(found[1].1, "`u32::saturating_sub` at column 27");
        assert_eq!(found[3].1, "`Saturating` at column 19");
        assert_eq!(found[5].1, "`try_from(…).unwrap_or(u32::MAX)` at column 37");
        assert_eq!(found[6].1, "`.try_into(…).unwrap_or(u8::MAX)` at column 40");
        assert_eq!(
            found[7].1,
            "`.checked_mul(…).unwrap_or(u64::MAX)` at column 45"
        );
        assert_eq!(
            found[8].1,
            "`try_from(…).unwrap_or_else(i64::MIN)` at column 38"
        );
        assert_eq!(
            found[10].1,
            "`try_from(…).unwrap_or_else(i32::MIN or i32::MAX)` at column 40"
        );
        for home in [
            "crates/jlreq-core/src/arith.rs",
            "crates/jlreq-core/src/axis.rs",
            "crates/jlreq/src/units.rs",
        ] {
            assert!(
                lines_at(home, Kind::UnstatedSaturation, &text).is_empty(),
                "{home}"
            );
        }
    }

    #[test]
    fn every_wrapping_operation_is_refused() {
        let text = [
            "fn a() {",
            "    let next = counter.wrapping_add(1);",
            "    let product = u32::wrapping_mul(first, second);",
            "    let nonce = NEXT.fetch_add(1, Ordering::Relaxed);",
            "    let before = remaining.fetch_sub(1, Ordering::Relaxed);",
            "    let wrapped = std::num::Wrapping(3_u8);",
            "    let typed: Wrapping<u8> = wrapped;",
            "    let mode = Mode::Wrapping;",
            "    let updated = counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed, next);",
            "}",
            "mod sha256 {",
            "    fn add(first: u32, second: u32) -> u32 { first.wrapping_add(second) }",
            "    mod rounds { fn shift(word: u32) -> u32 { word.wrapping_shr(3) } }",
            "}",
            "fn b(word: u32) -> u32 { word.wrapping_neg() }",
        ];
        let expected = [2, 3, 4, 5, 6, 7, 12, 13, 15];
        assert_eq!(lines(Kind::WrappingCounter, &text), expected);
        let found = found(Kind::WrappingCounter, &text);
        assert_eq!(found[0].1, "`.wrapping_add(…)` at column 24");
        assert_eq!(found[4].1, "`Wrapping` at column 29");
        for implementation in ["crates/x/src/sha256.rs", "crates/x/src/sha256/rounds.rs"] {
            assert_eq!(
                lines_at(implementation, Kind::WrappingCounter, &text),
                expected,
                "{implementation}"
            );
        }
    }

    #[test]
    fn json_read_outside_the_designated_readers_is_refused() {
        let text = [
            "use serde_json::from_str;",
            "use serde_json::{de, Map, Value};",
            "use serde_json::*;",
            "use serde_json as json;",
            "use serde_json::{self as protocol};",
            "extern crate serde_json as wire;",
            "type Document = serde_json::Value;",
            "fn a(text: &str) -> Result<(), Error> {",
            "    let value: Value = serde_json::from_str(text)?;",
            "    let value = serde_json::from_slice::<Value>(bytes)?;",
            "    let value: Value = serde_json::from_reader(reader)?;",
            "    let stream = serde_json::Deserializer::from_str(text);",
            "    let typed: serde_json::StreamDeserializer<'_, Read, Value> = stream;",
            "    let value = text.parse::<Value>()?;",
            "    let value = text.parse::<serde_json::Value>()?;",
            "    let value: Value = text.parse()?;",
            "    let value = Value::from_str(text)?;",
            "    let value = text.parse::<Document>().unwrap();",
            "    let text = serde_json::to_string(&value)?;",
            "    let typed: Case = serde_json::from_value(value)?;",
            "    let number = text.parse::<u32>()?;",
            "    let number: u32 = text.parse()?;",
            "    let number = u32::from_str(text)?;",
            "    let null = serde_json::Value::Null;",
            "    Ok(())",
            "}",
            "extern crate serde_json;",
            "use serde_json::Value as Json;",
            "fn b(text: &str) { let value: Json = text.parse().expect(\"JSON\"); }",
            "type Borrowed<'a> = &'a (Json);",
            "fn c(text: &str) { let value = text.parse::<Borrowed>().unwrap(); }",
        ];
        assert_eq!(
            lines(Kind::DirectJsonInput, &text),
            [
                1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 29, 31
            ]
        );
        let found = found(Kind::DirectJsonInput, &text);
        assert_eq!(found[0].1, "`use serde_json::from_str` at column 17");
        assert_eq!(found[1].1, "`use serde_json::de` at column 18");
        assert_eq!(found[2].1, "`use serde_json::*` at column 17");
        assert_eq!(found[3].1, "`use serde_json as json` at column 19");
        assert_eq!(found[4].1, "`use serde_json as protocol` at column 26");
        assert_eq!(found[5].1, "`extern crate serde_json as wire` at column 28");
        assert_eq!(found[6].1, "`serde_json::from_str` at column 36");
        assert_eq!(
            found[13].1,
            "`.parse()` into `serde_json`'s `Value` at column 29"
        );
        for reader in [
            "crates/jlreq-conformance/src/strict_json.rs",
            "xtask/src/conform.rs",
        ] {
            assert!(
                lines_at(reader, Kind::DirectJsonInput, &text).is_empty(),
                "{reader}"
            );
        }
    }

    #[test]
    fn a_macro_is_read_as_the_code_it_expands_to() {
        let text = [
            "macro_rules! each {",
            "    ($($value:expr),* ; $target:ty) => { $(let _ = $value as $target;)* };",
            "    ($value:expr) => { $crate::report($value.ok()) };",
            "    ($($item:tt)+) => { vec![$($item)+ as u8; 4] };",
            "    ($name:ident?) => { $($name.err())? };",
            "}",
            "fn a() {",
            "    assert_eq!(parse().ok(), None, \"{}\", value as u32);",
            "    let table = vec![0_u8; length as usize];",
            "    let all = matches!(character as u32, 0x2e80..=0x2fff | 0x3000..=0x30ff);",
            "    let guarded = matches!(parse(), Ok(value) if value.err().is_none());",
            "    quiet!(=> { let _ = write(); });",
            "    json!({ \"key\": value as u64 });",
            "}",
        ];
        assert_eq!(lines(Kind::UncheckedCast, &text), [2, 4, 8, 9, 10]);
        assert_eq!(lines(Kind::DiscardedResult, &text), [3, 5, 8, 11]);
        assert_eq!(lines(Kind::IgnoredComputation, &text), [12]);
    }

    /// `text` lexed, with its metavariables and repetitions written out, as `proc-macro2` prints it.
    fn substituted(text: &str) -> String {
        let tokens: proc_macro2::TokenStream = text.parse().expect("the tokens lex");
        super::substituted(tokens).to_string()
    }

    #[test]
    fn a_metavariable_is_its_name_and_a_repetition_one_pass_through_its_body() {
        assert_eq!(substituted("$crate::f($value)"), "crate :: f (value)");
        assert_eq!(substituted("$($item),* ; next"), "item ; next");
        assert_eq!(substituted("$($item)* next"), "item next");
        assert_eq!(substituted("[$($item);+]"), "[item]");
        assert_eq!(substituted("$($item)?"), "item");
        assert_eq!(substituted("$($item)"), "item");
        assert_eq!(substituted("$ 1 $"), "$ 1 $");
    }

    #[test]
    fn a_string_error_written_in_a_macro_is_refused_where_it_will_expand() {
        let text = [
            "macro_rules! fallible {",
            "    ($name:ident, $held:ty) => {",
            "        fn $name() -> Result<$held, String> { todo!() }",
            "    };",
            "}",
            "fn f() { assert!(matches!(g(), Ok::<u8, ()>(_) | Err(_))); }",
        ];
        assert_eq!(lines(Kind::StringError, &text), [3]);
        assert!(lines(Kind::UnitError, &text).is_empty());
    }
}
