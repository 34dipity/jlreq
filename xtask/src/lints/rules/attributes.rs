// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Attributes and redirects: what a file tells the compiler about how to read it.
//!
//! This family owns `allow-attribute`, `broad-expectation`, `vacuous-cfg`, `include-redirect` and `opaque-macro-syntax`.
//! All five are enforced.
//!
//! Every rule reads an attribute wherever rustc will apply one: `#[…]` and `#![…]`, one a `cfg_attr` applies however deeply nested, and one written inside a macro's tokens, where `syn` sees only tokens and the attribute is read as rustc will read it once the macro expands.
//! A name is read without a raw identifier's `r#`, because rustc reads `r#allow` and `allow` as the same attribute.
//!
//! `allow-attribute` refuses every `allow` a file writes: `#[allow(…)]`, `#![allow(…)]`, one inside a `cfg_attr`, and one in a macro's tokens.
//! An attribute whose name is a metavariable, such as `#[$lint(dead_code)]` in a macro invoked as `m!(allow)`, is an `allow` only after expansion, and no reading of the source finds it; `opaque-macro-syntax` is the kind that refuses it.
//!
//! The rules after it read a `macro_rules!` definition's expansions and not its matchers, because a matcher is a pattern the macro's input is held to and applies nothing.
//!
//! `broad-expectation` refuses an `expect` on a module or a crate: `#![expect(…)]` among a file's own attributes, which apply to the module or the crate the file is, and `#[expect(…)]` or `#![expect(…)]` on a `mod`, written in the file or in a macro's tokens.
//! Every lint counts, not only `dead_code` and `unsafe_code`, because whatever an expectation over a module names, the first hit fulfills it and it permits every later one.
//!
//! `vacuous-cfg` refuses a `cfg` condition that is the same in every build, or holds a part that is: `any()`, which is always false, `all()`, which is always true, the literals `true` and `false`, and whatever `all`, `any` and `not` make of them.
//! It reads the condition of `#[cfg(…)]`, of `#[cfg_attr(…)]` and of `cfg!(…)`, written in the file or in a macro's tokens, and a `cfg` a `cfg_attr` applies.
//! A condition is read as tokens rather than as `syn`'s attribute syntax, which has no place for `true` and `false`.
//!
//! `opaque-macro-syntax` refuses what no reading of the source can know before the source is compiled.
//! In a macro's tokens, that is an attribute a metavariable names or is part of the name of, `#[$lint(dead_code)]`, `#[$meta]` or `#[clippy::$lint]`, one a `cfg_attr` applies included, and a derive list or a `cfg` condition a metavariable is part of.
//! `$crate` is no metavariable, because it names this crate whatever the caller wrote.
//! Anywhere, it is an `include!` or a `#[path]` whose file is not one string literal, and a `use` that renames `include` or `cfg`, which hides the macro from the rules that find it by name; a rename inside a macro's tokens is not read.
//! A matcher's `#[$meta:meta]` is a pattern and is not refused, and neither is `#[doc = $text]`, whose name the macro writes.
//!
//! `include-redirect` refuses an `include!` and a `#[path]` whose file is one string literal, unless `docs/strictness/redirects.toml` lists the pair: the file that writes it, and the repository path of the file it reaches.
//! `include!` reaches a path relative to the directory of the file that writes it, and so does a `#[path]` on an item of the file itself, one no inline module or function encloses.
//! Any other `#[path]` resolves against the modules around it, and one in a macro's tokens against wherever the macro expands, so no row can name what they reach and each is always a finding.
//! `include_str!` and `include_bytes!` read data rather than code, and are not redirects.
//! A file another splices in with `include!` is read as a file of its own, so a `#[path]` in it is resolved from its own directory, where rustc resolves it from the includer's; the splice is itself a redirect the allowlist has to list.
//!
//! The allowlist is written by hand and read as it is: a `[[redirect]]` table per pair, with a `file` and a `target`, each a repository path in quotes.
//! `xtask/ceilings/redirects.txt` holds the number of rows, so a pair added is a number changing in a file of its own.
//! A row whose file makes no such redirect, or no longer exists, a line the reader does not understand, and a ceiling that is not the number of rows stop the gate, because until the allowlist is true no redirect can be judged by it.
//! A missing allowlist allows nothing, and a missing ceiling is zero.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;

use std::path::Path;

use proc_macro2::{Delimiter, Group, Span, TokenStream, TokenTree};
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::visit::Visit;

use super::Check;
use crate::lints::{Finding, Kind, Source, Tree, path_text};
use crate::shared;

const INNER_ATTRIBUTE_HASH_LOOKBEHIND: usize = 2;
const ATTRIBUTE_INVOCATION_TOKEN_WINDOW: usize = 2;
const FAT_ARROW_END_OFFSET: usize = 2;
const MACRO_DEFINITION_BANG_LOOKBEHIND: usize = 2;
const MACRO_DEFINITION_KEYWORD_LOOKBEHIND: usize = 3;
const MACRO_CALL_NAME_LOOKBEHIND: usize = 2;
const MODULE_KEYWORD_LOOKBEHIND: usize = 2;
const METAVARIABLE_MODULE_KEYWORD_LOOKBEHIND: usize = 3;
const OUTER_ATTRIBUTE_TOKENS: usize = 2;
const METAVARIABLE_TOKENS: usize = 2;
const RESTRICTED_VISIBILITY_TOKENS: usize = 2;

/// The redirects the tree may make, as a repository path.
const REDIRECTS: &str = "docs/strictness/redirects.toml";

/// The number of rows the allowlist holds, as a repository path.
const REDIRECT_CEILING: &str = "xtask/ceilings/redirects.txt";

/// The header of a table of the allowlist.
const REDIRECT_TABLE: &str = "[[redirect]]";

/// The macros a rule of this family finds by name, which a `use` may not rename.
const NAMED: [&str; 2] = ["cfg", "include"];

/// The rules of this family.
#[derive(Debug)]
pub(super) struct Rules;

impl Check for Rules {
    const ENFORCED: &'static [Kind] = &[
        Kind::AllowAttribute,
        Kind::BroadExpectation,
        Kind::VacuousCfg,
        Kind::IncludeRedirect,
        Kind::OpaqueMacroSyntax,
    ];

    fn check(tree: &Tree<'_>) -> io::Result<Vec<Finding>> {
        let allowlist = Allowlist::read(tree.root)?;
        let mut found = Vec::new();
        let mut redirects = Vec::new();
        for source in tree.sources {
            Allows {
                source,
                found: &mut found,
            }
            .visit_file(&source.syntax);
            read_attributes(source, &mut found, &mut redirects);
        }
        found.extend(allowlist.admit(tree, redirects)?);
        Ok(found)
    }
}

fn read_attributes(source: &Source, found: &mut Vec<Finding>, redirects: &mut Vec<Redirect>) {
    Reader {
        source,
        found,
        redirects,
        depth: Depth::File,
    }
    .visit_file(&source.syntax);
}

/// The runner cannot redirect source files, even through a redirect on the general allowlist.
pub(crate) fn has_redirect_or_opaque_macro(source: &Source) -> bool {
    let mut found = Vec::new();
    let mut redirects = Vec::new();
    read_attributes(source, &mut found, &mut redirects);
    !redirects.is_empty()
        || found.iter().any(|finding| {
            matches!(
                finding.kind,
                Kind::IncludeRedirect | Kind::OpaqueMacroSyntax
            )
        })
}

/// Where an attribute was written, for the message that quotes it.
#[derive(Debug, Clone, Copy)]
enum Written {
    /// `#[…]`.
    Outer,
    /// `#![…]`.
    Inner,
    /// Inside a `cfg_attr`, applied when its condition holds.
    Conditional,
    /// Inside a macro's tokens, applied once the macro expands.
    InMacro,
}

/// Every `allow` in one file.
struct Allows<'a> {
    /// The file.
    source: &'a Source,
    /// Where each one found is put.
    found: &'a mut Vec<Finding>,
}

impl Allows<'_> {
    /// Record `meta` if it is an `allow`, and look inside it if it is a `cfg_attr`.
    fn meta(&mut self, meta: &syn::Meta, written: Written) {
        let path = meta.path();
        if names(path, "allow") {
            let lints = match meta {
                syn::Meta::List(list) => {
                    match list
                        .parse_args_with(Punctuated::<syn::Path, syn::Token![,]>::parse_terminated)
                    {
                        Ok(paths) => paths.iter().map(path_text).collect::<Vec<_>>().join(", "),
                        Err(_) => list.tokens.to_string(),
                    }
                },
                syn::Meta::Path(_) | syn::Meta::NameValue(_) => String::new(),
            };
            let message = match written {
                Written::Outer => format!("`#[allow({lints})]`"),
                Written::Inner => format!("`#![allow({lints})]`"),
                Written::Conditional => format!("`allow({lints})` inside a `cfg_attr`"),
                Written::InMacro => format!("`allow({lints})` written in a macro's tokens"),
            };
            self.found.push(Finding::at(
                self.source,
                name_span(path),
                Kind::AllowAttribute,
                message,
            ));
            return;
        }
        let syn::Meta::List(list) = meta else {
            return;
        };
        if !names(path, "cfg_attr") {
            return;
        }
        let nested = if matches!(written, Written::InMacro) {
            Written::InMacro
        } else {
            Written::Conditional
        };
        match list.parse_args_with(Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated) {
            Ok(arguments) => {
                for argument in arguments.iter().skip(1) {
                    self.meta(argument, nested);
                }
            },
            Err(_) => self.loose(&list.tokens, nested),
        }
    }

    /// Record every attribute written in `tokens`, a stream `syn` left unparsed.
    ///
    /// An attribute there is a `#`, an optional `!`, and a bracketed group, and the group is read the way rustc will read it once the tokens are expanded.
    fn tokens(&mut self, tokens: &TokenStream) {
        let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
        for (index, tree) in trees.iter().enumerate() {
            let TokenTree::Group(group) = tree else {
                continue;
            };
            let back = |steps: usize| index.checked_sub(steps).and_then(|at| trees.get(at));
            let attribute = group.delimiter() == Delimiter::Bracket
                && (punct(back(1), '#')
                    || (punct(back(1), '!') && punct(back(INNER_ATTRIBUTE_HASH_LOOKBEHIND), '#')));
            if attribute {
                match syn::parse2::<syn::Meta>(group.stream()) {
                    Ok(meta) => self.meta(&meta, Written::InMacro),
                    Err(_) => self.tokens(&group.stream()),
                }
                continue;
            }
            self.tokens(&group.stream());
        }
    }

    /// Record every `allow(…)` among the arguments of a `cfg_attr` that did not parse as attributes.
    fn loose(&mut self, tokens: &TokenStream, written: Written) {
        let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
        for pair in trees.windows(ATTRIBUTE_INVOCATION_TOKEN_WINDOW) {
            let [TokenTree::Ident(name), TokenTree::Group(group)] = pair else {
                continue;
            };
            if name.unraw() != "allow" || group.delimiter() != Delimiter::Parenthesis {
                continue;
            }
            let written_out: TokenStream = pair.iter().cloned().collect();
            let Ok(meta) = syn::parse2::<syn::Meta>(written_out) else {
                continue;
            };
            self.meta(&meta, written);
        }
    }
}

impl Visit<'_> for Allows<'_> {
    fn visit_attribute(&mut self, attribute: &syn::Attribute) {
        let written = match attribute.style {
            syn::AttrStyle::Outer => Written::Outer,
            syn::AttrStyle::Inner(_) => Written::Inner,
        };
        self.meta(&attribute.meta, written);
        syn::visit::visit_attribute(self, attribute);
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        self.tokens(&invocation.tokens);
        syn::visit::visit_macro(self, invocation);
    }
}

/// What an attribute applies to, as far as the rules after `allow-attribute` ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    /// The module or the crate a file is, for one of the file's own `#![…]`.
    File,
    /// A `mod`, written in the file or in a macro's tokens.
    Module,
    /// Anything else: an item, a statement, an expression, a field.
    Other,
}

/// Where one attribute was found.
#[derive(Debug, Clone, Copy)]
struct Place {
    /// What it applies to.
    owner: Owner,
    /// Whether a `cfg_attr` applies it, rather than the source directly.
    conditional: bool,
    /// Whether it is written in a macro's tokens, and applies wherever the macro expands.
    in_macro: bool,
}

impl Place {
    /// An attribute the source applies to `owner` directly, written in a macro's tokens if `in_macro`.
    const fn direct(owner: Owner, in_macro: bool) -> Self {
        Self {
            owner,
            conditional: false,
            in_macro,
        }
    }

    /// The words a message ends with, saying how the attribute was written.
    const fn written(self) -> &'static str {
        match (self.conditional, self.in_macro) {
            (false, false) => "",
            (true, false) => ", inside a `cfg_attr`",
            (false, true) => ", written in a macro's tokens",
            (true, true) => ", inside a `cfg_attr` written in a macro's tokens",
        }
    }
}

/// A redirect whose file is one string literal, which is a finding unless the allowlist lists it.
#[derive(Debug)]
struct Redirect {
    /// The file it reaches, as a repository path.
    target: String,
    /// The finding it is.
    finding: Finding,
}

/// A redirect as the source writes it.
#[derive(Debug)]
struct Reach {
    /// Its words, for the message that quotes it.
    form: String,
    /// The file it names, as written.
    file: String,
    /// Where its name starts.
    span: Span,
}

/// A `cfg` condition as the source writes it.
#[derive(Debug, Clone, Copy)]
struct Condition<'a> {
    /// Its predicate.
    tokens: &'a TokenStream,
    /// What it is the condition of.
    site: Site,
    /// Where the name that introduces it starts.
    span: Span,
}

/// Every finding of the rules after `allow-attribute` in one file.
struct Reader<'a> {
    /// The file.
    source: &'a Source,
    /// Where each one found is put.
    found: &'a mut Vec<Finding>,
    /// Where each redirect whose file the allowlist could name is put.
    redirects: &'a mut Vec<Redirect>,
    /// How many items enclose what is being read: one inside an item of the file itself.
    depth: Depth,
}

/// How many items enclose what is being read, as far as a rule asks: none, one, or more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Depth {
    /// None: the file's own attributes.
    File,
    /// One: inside an item of the file itself.
    Item,
    /// More than one: inside an item another item holds.
    Nested,
}

impl Depth {
    /// The depth one item further in.
    const fn inner(self) -> Self {
        match self {
            Self::File => Self::Item,
            Self::Item | Self::Nested => Self::Nested,
        }
    }
}

impl Reader<'_> {
    /// Record a finding of `kind` at `span`.
    fn note(&mut self, span: Span, kind: Kind, message: String) {
        self.found
            .push(Finding::at(self.source, span, kind, message));
    }

    /// Read `attribute`, which applies to `owner`, and every macro its arguments invoke.
    fn attribute(&mut self, attribute: &syn::Attribute, owner: Owner) {
        self.meta(&attribute.meta, Place::direct(owner, false));
        syn::visit::visit_attribute(self, attribute);
    }

    /// Read one attribute written as `meta`.
    fn meta(&mut self, meta: &syn::Meta, place: Place) {
        let path = meta.path();
        let span = name_span(path);
        if names(path, "expect") {
            let lints = match meta {
                syn::Meta::List(list) => lints(list),
                syn::Meta::Path(_) | syn::Meta::NameValue(_) => String::new(),
            };
            self.expectation(span, &lints, place);
        } else if names(path, "path") {
            match literal(meta) {
                Some(file) => {
                    let reach = Reach {
                        form: format!("path = {file:?}"),
                        file,
                        span,
                    };
                    self.redirect(&reach, place, !place.in_macro && self.depth == Depth::Item);
                },
                None => self.computed_path(span, place),
            }
        } else if let syn::Meta::List(list) = meta {
            if names(path, "cfg") {
                let condition = Condition {
                    tokens: &list.tokens,
                    site: Site::Cfg,
                    span,
                };
                self.condition(&condition, place);
            } else if names(path, "cfg_attr") {
                self.conditional(&list.tokens, span, place);
            } else if names(path, "derive") && metavariable(&list.tokens) {
                self.note(
                    span,
                    Kind::OpaqueMacroSyntax,
                    format!(
                        "`derive({derived})`: a derive list a metavariable is part of{written}",
                        derived = written(&list.tokens),
                        written = place.written()
                    ),
                );
            }
        }
    }

    /// Record a `#[path]`, named at `span`, whose file is not one string literal.
    fn computed_path(&mut self, span: Span, place: Place) {
        self.note(
            span,
            Kind::OpaqueMacroSyntax,
            format!(
                "`path` whose file is not one string literal{}",
                place.written()
            ),
        );
    }

    /// Read the arguments of the `cfg_attr` named at `span`: its condition, then every attribute it applies.
    fn conditional(&mut self, tokens: &TokenStream, span: Span, place: Place) {
        let arguments = arguments(tokens);
        if let Some(first) = arguments.first() {
            let condition = Condition {
                tokens: first,
                site: Site::CfgAttr,
                span,
            };
            self.condition(&condition, place);
        }
        let applied = Place {
            conditional: true,
            ..place
        };
        for argument in arguments.iter().skip(1) {
            match syn::parse2::<syn::Meta>(argument.clone()) {
                Ok(meta) => self.meta(&meta, applied),
                Err(_) => self.unparsed(argument, applied),
            }
        }
    }

    /// Read an attribute whose tokens do not parse as one, by its name: the tokens before its arguments or its value.
    fn unparsed(&mut self, tokens: &TokenStream, place: Place) {
        let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
        let end = trees
            .iter()
            .position(|tree| matches!(tree, TokenTree::Group(_)) || punct(Some(tree), '='))
            .unwrap_or(trees.len());
        let head: TokenStream = trees
            .get(..end)
            .unwrap_or_default()
            .iter()
            .cloned()
            .collect();
        if metavariable(&head) {
            let span = trees.first().map_or_else(Span::call_site, TokenTree::span);
            self.note(
                span,
                Kind::OpaqueMacroSyntax,
                format!(
                    "`{attribute}`: an attribute a metavariable names{written}",
                    attribute = written(tokens),
                    written = place.written()
                ),
            );
            return;
        }
        match trees.first() {
            Some(TokenTree::Ident(name)) if name.unraw() == "expect" => {
                let lints = match trees.get(1) {
                    Some(TokenTree::Group(group)) => written(&group.stream()),
                    _ => String::new(),
                };
                self.expectation(name.span(), &lints, place);
            },
            Some(TokenTree::Ident(name)) if name.unraw() == "path" => {
                self.computed_path(name.span(), place);
            },
            Some(_) | None => {},
        }
    }

    /// Record an `expect` of `lints`, named at `span`, if it applies to a whole module or crate.
    fn expectation(&mut self, span: Span, lints: &str, place: Place) {
        let on = match place.owner {
            Owner::File => "the module or the crate this file is",
            Owner::Module => "a `mod`",
            Owner::Other => return,
        };
        self.note(
            span,
            Kind::BroadExpectation,
            format!("`expect({lints})` on {on}{}", place.written()),
        );
    }

    /// Record `condition` if it or a part of it is the same in every build.
    fn condition(&mut self, condition: &Condition<'_>, place: Place) {
        let Condition { tokens, site, span } = *condition;
        if metavariable(tokens) {
            self.note(
                span,
                Kind::OpaqueMacroSyntax,
                format!(
                    "{quoted}: a condition a metavariable is part of{written}",
                    quoted = site.quote(&written(tokens)),
                    written = place.written()
                ),
            );
            return;
        }
        let reading = predicate(tokens);
        let Some((part, truth)) = reading.constant else {
            return;
        };
        let quoted = site.quote(&written(tokens));
        let message = if reading.truth == Truth::Depends {
            format!(
                "{quoted} holds `{part}`, which is always {truth}{written}",
                truth = truth.word(),
                written = place.written()
            )
        } else {
            format!(
                "{quoted} is always {truth}{written}",
                truth = truth.word(),
                written = place.written()
            )
        };
        self.note(span, Kind::VacuousCfg, message);
    }

    /// Read what `invocation`'s tokens hold, and the invocation itself.
    fn invocation(&mut self, invocation: &syn::Macro) {
        let Some(name) = invocation.path.segments.last() else {
            return;
        };
        let name = &name.ident;
        if name.unraw() == "macro_rules" {
            self.rules(&invocation.tokens);
            return;
        }
        self.invoked(name, &invocation.tokens, false);
        self.tokens(&invocation.tokens, false);
    }

    /// Read the invocation of the macro `name`, whose arguments are `tokens`, written in a macro's tokens if `in_macro`.
    fn invoked(&mut self, name: &proc_macro2::Ident, tokens: &TokenStream, in_macro: bool) {
        let place = Place::direct(Owner::Other, in_macro);
        let span = name.span();
        let called = name.unraw().to_string();
        if called == "cfg" {
            let condition = Condition {
                tokens,
                site: Site::Macro,
                span,
            };
            self.condition(&condition, place);
        } else if called == "include" {
            match syn::parse2::<syn::LitStr>(tokens.clone()) {
                Ok(literal) => {
                    let file = literal.value();
                    let reach = Reach {
                        form: format!("include!({file:?})"),
                        file,
                        span,
                    };
                    self.redirect(&reach, place, !in_macro);
                },
                Err(_) => self.note(
                    span,
                    Kind::OpaqueMacroSyntax,
                    format!(
                        "`include!({file})`, whose file is not one string literal{written}",
                        file = written(tokens),
                        written = place.written()
                    ),
                ),
            }
        }
    }

    /// Record the redirect `reach`, whose file `resolved` says is relative to the directory of the file being read.
    fn redirect(&mut self, reach: &Reach, place: Place, resolved: bool) {
        let Reach { form, file, span } = reach;
        let span = *span;
        let written = place.written();
        if !resolved {
            self.note(
                span,
                Kind::IncludeRedirect,
                format!(
                    "`{form}`{written}, which resolves where no row of {REDIRECTS} can name what it \
                     reaches"
                ),
            );
            return;
        }
        let target = normalize(&join(parent(&self.source.path), file));
        let finding = Finding::at(
            self.source,
            span,
            Kind::IncludeRedirect,
            format!("`{form}` reaches {target}{written}, and {REDIRECTS} does not list that pair"),
        );
        self.redirects.push(Redirect { target, finding });
    }

    /// Record every rename in the `use` tree `tree` that gives a macro a rule finds by name another name.
    fn renames(&mut self, tree: &syn::UseTree) {
        match tree {
            syn::UseTree::Path(step) => self.renames(&step.tree),
            syn::UseTree::Group(group) => {
                for item in &group.items {
                    self.renames(item);
                }
            },
            syn::UseTree::Rename(renamed) => {
                let name = renamed.ident.unraw().to_string();
                let to = renamed.rename.unraw().to_string();
                if NAMED.contains(&name.as_str()) && name != to {
                    self.note(
                        renamed.rename.span(),
                        Kind::OpaqueMacroSyntax,
                        format!("`{name} as {to}`: a rename hides `{name}!` from the rules that find it by name"),
                    );
                }
            },
            syn::UseTree::Name(_) | syn::UseTree::Glob(_) => {},
        }
    }

    /// Read the expansions of the `macro_rules!` definition whose body is `tokens`, and not its matchers.
    ///
    /// A rule is a matcher, `=>` and an expansion, so a group that `=>` follows is a matcher.
    fn rules(&mut self, tokens: &TokenStream) {
        let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
        for (index, tree) in trees.iter().enumerate() {
            let TokenTree::Group(group) = tree else {
                continue;
            };
            let next = |steps: usize| index.checked_add(steps).and_then(|at| trees.get(at));
            if !(punct(next(1), '=') && punct(next(FAT_ARROW_END_OFFSET), '>')) {
                self.tokens(&group.stream(), false);
            }
        }
    }

    /// Read every attribute and invocation in `tokens`, a stream `syn` left unparsed.
    ///
    /// `body` says whether the stream is the body of a `mod`, to which its `#![…]` apply.
    /// An outer attribute applies to a `mod` when the tokens after it, past further attributes and a visibility, are `mod`.
    fn tokens(&mut self, tokens: &TokenStream, body: bool) {
        let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
        for (index, tree) in trees.iter().enumerate() {
            let TokenTree::Group(group) = tree else {
                continue;
            };
            let back = |steps: usize| index.checked_sub(steps).and_then(|at| trees.get(at));
            if group.delimiter() == Delimiter::Bracket && punct(back(1), '#') {
                let rest = index
                    .checked_add(1)
                    .and_then(|after| trees.get(after..))
                    .unwrap_or_default();
                let owner = if declares_module(rest) {
                    Owner::Module
                } else {
                    Owner::Other
                };
                self.token_attribute(group, owner);
            } else if group.delimiter() == Delimiter::Bracket
                && punct(back(1), '!')
                && punct(back(INNER_ATTRIBUTE_HASH_LOOKBEHIND), '#')
            {
                let owner = if body { Owner::Module } else { Owner::Other };
                self.token_attribute(group, owner);
            } else if punct(back(MACRO_DEFINITION_BANG_LOOKBEHIND), '!')
                && word(back(MACRO_DEFINITION_KEYWORD_LOOKBEHIND), "macro_rules")
            {
                self.rules(&group.stream());
                continue;
            } else if let (true, Some(TokenTree::Ident(name))) =
                (punct(back(1), '!'), back(MACRO_CALL_NAME_LOOKBEHIND))
            {
                self.invoked(name, &group.stream(), true);
            }
            let module = group.delimiter() == Delimiter::Brace
                && matches!(back(1), Some(TokenTree::Ident(_)))
                && (word(back(MODULE_KEYWORD_LOOKBEHIND), "mod")
                    || (punct(back(MODULE_KEYWORD_LOOKBEHIND), '$')
                        && word(back(METAVARIABLE_MODULE_KEYWORD_LOOKBEHIND), "mod")));
            self.tokens(&group.stream(), module);
        }
    }

    /// Read the attribute whose bracketed group is `group`, written in a macro's tokens and applying to `owner`.
    fn token_attribute(&mut self, group: &Group, owner: Owner) {
        let place = Place::direct(owner, true);
        match syn::parse2::<syn::Meta>(group.stream()) {
            Ok(meta) => self.meta(&meta, place),
            Err(_) => self.unparsed(&group.stream(), place),
        }
    }
}

impl Visit<'_> for Reader<'_> {
    fn visit_file(&mut self, file: &syn::File) {
        for attribute in &file.attrs {
            self.attribute(attribute, Owner::File);
        }
        for item in &file.items {
            self.visit_item(item);
        }
    }

    fn visit_item(&mut self, item: &syn::Item) {
        let outer = self.depth;
        self.depth = outer.inner();
        syn::visit::visit_item(self, item);
        self.depth = outer;
    }

    fn visit_item_mod(&mut self, module: &syn::ItemMod) {
        for attribute in &module.attrs {
            self.attribute(attribute, Owner::Module);
        }
        if let Some((_, items)) = &module.content {
            for item in items {
                self.visit_item(item);
            }
        }
    }

    fn visit_attribute(&mut self, attribute: &syn::Attribute) {
        self.attribute(attribute, Owner::Other);
    }

    fn visit_item_use(&mut self, item: &syn::ItemUse) {
        self.renames(&item.tree);
        syn::visit::visit_item_use(self, item);
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        self.invocation(invocation);
        syn::visit::visit_macro(self, invocation);
    }
}

/// One pair the allowlist lists: a file, and a file it may reach through `include!` or `#[path]`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Pair {
    /// The file that writes the redirect, as a repository path.
    file: String,
    /// The file it reaches, as a repository path.
    target: String,
}

/// One `[[redirect]]` table of the allowlist, as far as it has been read.
#[derive(Debug)]
struct Row {
    /// The line its header is on.
    line: usize,
    /// Its `file`, once read.
    file: Option<String>,
    /// Its `target`, once read.
    target: Option<String>,
}

/// The allowlist of redirects: every pair it lists, and the line of the table listing it.
#[derive(Debug, Default)]
struct Allowlist {
    /// Every pair, and the line of its table's header.
    pairs: BTreeMap<Pair, usize>,
}

impl Allowlist {
    /// Read the allowlist and its ceiling from the repository at `root`.
    ///
    /// # Errors
    ///
    /// Either file cannot be read, holds a line the reader does not understand, or the ceiling is not the number of rows.
    fn read(root: &Path) -> io::Result<Self> {
        let text = match fs::read_to_string(root.join(REDIRECTS)) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error),
        };
        let ceiling = match fs::read_to_string(root.join(REDIRECT_CEILING)) {
            Ok(counted) => ceiling(&counted),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
            Err(error) => return Err(error),
        };
        let problems = match (Self::parse(&text), ceiling) {
            (Ok(allowlist), Ok(value)) if value == allowlist.pairs.len() => return Ok(allowlist),
            (Ok(allowlist), Ok(value)) => vec![format!(
                "{REDIRECT_CEILING}: holds {value}, and {REDIRECTS} lists {rows} pair(s); the two \
                 move together, in the change that adds or removes a row",
                rows = allowlist.pairs.len()
            )],
            (parsed, ceiling) => {
                let mut problems = match parsed {
                    Ok(_) => Vec::new(),
                    Err(errors) => errors,
                };
                if let Err(refusal) = ceiling {
                    problems.push(refusal.to_string());
                }
                problems
            },
        };
        Err(io::Error::other(problems.join("\n")))
    }

    /// Read the allowlist `text`, refusing every line the reader does not understand.
    fn parse(text: &str) -> Result<Self, Vec<String>> {
        let mut allowlist = Self::default();
        let mut errors = Vec::new();
        let mut open: Option<Row> = None;
        for (number, raw) in (1_usize..).zip(text.lines()) {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line == REDIRECT_TABLE {
                if let Some(row) = open.take() {
                    allowlist.close(row, &mut errors);
                }
                open = Some(Row {
                    line: number,
                    file: None,
                    target: None,
                });
                continue;
            }
            let at = format!("{REDIRECTS}:{number}");
            let Some(row) = open.as_mut() else {
                errors.push(format!(
                    "{at}: outside any `{REDIRECT_TABLE}` table: {line}"
                ));
                continue;
            };
            let Some((key, value)) = line.split_once('=') else {
                errors.push(format!(
                    "{at}: is neither a comment, `{REDIRECT_TABLE}`, nor `key = \"path\"`: {line}"
                ));
                continue;
            };
            let slot = match key.trim() {
                "file" => &mut row.file,
                "target" => &mut row.target,
                other => {
                    errors.push(format!("{at}: `{other}` is not `file` or `target`"));
                    continue;
                },
            };
            match shared::basic_string(value).filter(|path| repository_path(path)) {
                Some(_) if slot.is_some() => {
                    errors.push(format!(
                        "{at}: `{key}` is written a second time",
                        key = key.trim()
                    ));
                },
                Some(path) => *slot = Some(path.to_owned()),
                None => errors.push(format!(
                    "{at}: `{key}` is not a repository path in quotes, with forward slashes and no \
                     `.` or `..`",
                    key = key.trim()
                )),
            }
        }
        if let Some(row) = open {
            allowlist.close(row, &mut errors);
        }
        if errors.is_empty() {
            Ok(allowlist)
        } else {
            Err(errors)
        }
    }

    /// Add the pair `row` lists, or say why it lists none.
    fn close(&mut self, row: Row, errors: &mut Vec<String>) {
        let at = format!("{REDIRECTS}:{line}", line = row.line);
        match (row.file, row.target) {
            (Some(file), Some(target)) => {
                let pair = Pair { file, target };
                if self.pairs.insert(pair.clone(), row.line).is_some() {
                    errors.push(format!(
                        "{at}: lists {file} and {target} a second time",
                        file = pair.file,
                        target = pair.target
                    ));
                }
            },
            _ => errors.push(format!(
                "{at}: a `{REDIRECT_TABLE}` table has one `file` and one `target`"
            )),
        }
    }

    /// The findings among `redirects` this allowlist does not list, once every row is held to `tree`.
    ///
    /// A row is held only where the tree can answer for it: its file is one the tree read, or no longer exists at all; a row for a file that exists and was not read, as when a fixture is read on its own, is passed over.
    ///
    /// # Errors
    ///
    /// A row names a file that makes no such redirect or does not exist.
    fn admit(&self, tree: &Tree<'_>, redirects: Vec<Redirect>) -> io::Result<Vec<Finding>> {
        let mut made = BTreeSet::new();
        let mut found = Vec::new();
        for redirect in redirects {
            let pair = Pair {
                file: redirect.finding.file.clone(),
                target: redirect.target,
            };
            if self.pairs.contains_key(&pair) {
                made.insert(pair);
            } else {
                found.push(redirect.finding);
            }
        }
        let read: BTreeSet<&str> = tree
            .sources
            .iter()
            .map(|source| source.path.as_str())
            .collect();
        let mut stale = Vec::new();
        for (pair, line) in &self.pairs {
            if made.contains(pair) {
                continue;
            }
            let (file, target) = (&pair.file, &pair.target);
            let exists = match fs::metadata(tree.root.join(file)) {
                Ok(_) => true,
                Err(error) if error.kind() == io::ErrorKind::NotFound => false,
                Err(error) => return Err(error),
            };
            let why = if !exists {
                "does not exist"
            } else if read.contains(file.as_str()) {
                "makes no such redirect"
            } else {
                continue;
            };
            stale.push(format!(
                "{REDIRECTS}:{line}: lists {file} reaching {target}, and {file} {why}; remove the \
                 row and lower {REDIRECT_CEILING} with it"
            ));
        }
        if stale.is_empty() {
            Ok(found)
        } else {
            Err(io::Error::other(stale.join("\n")))
        }
    }
}

/// Why the ceiling does not hold the one number it should.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NotOneNumber {
    /// A line that is neither a comment nor the first number, as it is written.
    Stray(String),
    /// No line holds a number.
    Missing,
}

impl fmt::Display for NotOneNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stray(line) => write!(
                formatter,
                "{REDIRECT_CEILING}: holds comment lines and one number, and `{line}` is not that"
            ),
            Self::Missing => write!(formatter, "{REDIRECT_CEILING}: holds no number"),
        }
    }
}

/// The number the ceiling `text` holds among its comment lines.
fn ceiling(text: &str) -> Result<usize, NotOneNumber> {
    let mut value = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match (value, line.parse::<usize>()) {
            (None, Ok(number)) => value = Some(number),
            _ => return Err(NotOneNumber::Stray(line.to_owned())),
        }
    }
    value.ok_or(NotOneNumber::Missing)
}

/// Whether `path` is written as a repository path: forward slashes between names, none of them empty, `.` or `..`, and no escape.
fn repository_path(path: &str) -> bool {
    !path.contains('\\')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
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

/// A repository path with its empty, `.` and `..` components folded away; a `..` above the root is kept.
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

/// Where a `cfg` condition is written.
#[derive(Debug, Clone, Copy)]
enum Site {
    /// `#[cfg(…)]`, and `#![cfg(…)]`.
    Cfg,
    /// The first argument of a `cfg_attr`.
    CfgAttr,
    /// `cfg!(…)`.
    Macro,
}

impl Site {
    /// The condition written out as `condition`, quoted where it was written.
    fn quote(self, condition: &str) -> String {
        match self {
            Self::Cfg => format!("`cfg({condition})`"),
            Self::CfgAttr => format!("`cfg_attr({condition}, …)`"),
            Self::Macro => format!("`cfg!({condition})`"),
        }
    }
}

/// What a `cfg` condition is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Truth {
    /// True in every build.
    Always,
    /// False in every build.
    Never,
    /// Decided by the build.
    Depends,
}

impl Truth {
    /// The word a message says a constant condition always is.
    const fn word(self) -> &'static str {
        match self {
            Self::Always => "true",
            Self::Never => "false",
            Self::Depends => "decided by the build",
        }
    }
}

/// What a `cfg` condition is, and its outermost part that is the same in every build.
#[derive(Debug)]
struct Reading {
    /// What the whole condition is.
    truth: Truth,
    /// The outermost part that is a constant, written out, and what it always is; the whole condition when that is one.
    constant: Option<(String, Truth)>,
}

/// Read the `cfg` predicate `tokens`.
///
/// `true` and `false` are constants, written plainly: `r#true` is an option named `true`, which a build may set.
/// `all(…)` is false when an operand is and true when every one is, `all()` included; `any(…)` is true when an operand is and false when every one is, `any()` included; `not(…)` of one operand is its opposite.
/// Anything else, `unix` or `feature = "x"` or a malformed operator, is decided by the build.
fn predicate(tokens: &TokenStream) -> Reading {
    let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
    let truth = match trees.as_slice() {
        [TokenTree::Ident(literal)] if literal == "true" => Truth::Always,
        [TokenTree::Ident(literal)] if literal == "false" => Truth::Never,
        [TokenTree::Ident(operator), TokenTree::Group(group)]
            if group.delimiter() == Delimiter::Parenthesis =>
        {
            let operands: Vec<Reading> = arguments(&group.stream()).iter().map(predicate).collect();
            let truths = operands.iter().map(|operand| operand.truth);
            let truth = match (operator.unraw().to_string().as_str(), operands.as_slice()) {
                ("all", _) => combined(truths, Truth::Never, Truth::Always),
                ("any", _) => combined(truths, Truth::Always, Truth::Never),
                ("not", [operand]) => match operand.truth {
                    Truth::Always => Truth::Never,
                    Truth::Never => Truth::Always,
                    Truth::Depends => Truth::Depends,
                },
                _ => {
                    return Reading {
                        truth: Truth::Depends,
                        constant: None,
                    };
                },
            };
            if truth == Truth::Depends {
                return Reading {
                    truth,
                    constant: operands.into_iter().find_map(|operand| operand.constant),
                };
            }
            truth
        },
        _ => Truth::Depends,
    };
    Reading {
        truth,
        constant: (truth != Truth::Depends).then(|| (written(tokens), truth)),
    }
}

/// What `all` or `any` makes of the truths of its operands: `decisive` when one operand is, `otherwise` when every one is the other constant, and decided by the build when neither holds.
fn combined(truths: impl Iterator<Item = Truth>, decisive: Truth, otherwise: Truth) -> Truth {
    let mut result = otherwise;
    for truth in truths {
        if truth == decisive {
            return decisive;
        }
        if truth == Truth::Depends {
            result = Truth::Depends;
        }
    }
    result
}

/// Whether `path` is the single identifier `name`, written plainly or as the raw identifier `r#name`, which rustc reads as the same attribute.
fn names(path: &syn::Path, name: &str) -> bool {
    path.get_ident().is_some_and(|ident| ident.unraw() == name)
}

/// Where the name of an attribute written as `path` starts.
fn name_span(path: &syn::Path) -> Span {
    path.segments
        .first()
        .map_or_else(Span::call_site, |segment| segment.ident.span())
}

/// Whether `tree` is the punctuation `character`.
fn punct(tree: Option<&TokenTree>, character: char) -> bool {
    matches!(tree, Some(TokenTree::Punct(found)) if found.as_char() == character)
}

/// Whether `tree` is the identifier or keyword `name`.
fn word(tree: Option<&TokenTree>, name: &str) -> bool {
    matches!(tree, Some(TokenTree::Ident(found)) if found == name)
}

/// Whether the tokens `rest`, which follow an outer attribute, declare a `mod`: past further outer attributes and a visibility, the next word is `mod`.
fn declares_module(mut rest: &[TokenTree]) -> bool {
    loop {
        let next = rest.get(1);
        let step = match rest.first() {
            Some(TokenTree::Punct(found)) if found.as_char() == '#' => {
                if !matches!(next, Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Bracket)
                {
                    return false;
                }
                OUTER_ATTRIBUTE_TOKENS
            },
            Some(TokenTree::Punct(found)) if found.as_char() == '$' => {
                if !matches!(next, Some(TokenTree::Ident(_))) {
                    return false;
                }
                METAVARIABLE_TOKENS
            },
            Some(TokenTree::Ident(found)) if found == "pub" => {
                let restricted = matches!(next, Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Parenthesis);
                if restricted {
                    RESTRICTED_VISIBILITY_TOKENS
                } else {
                    1
                }
            },
            Some(TokenTree::Ident(found)) => return found == "mod",
            Some(TokenTree::Punct(_) | TokenTree::Group(_) | TokenTree::Literal(_)) | None => {
                return false;
            },
        };
        rest = rest.get(step..).unwrap_or_default();
    }
}

/// Whether `tokens` hold a metavariable: a `$` that `crate` does not follow, which a macro replaces with what its caller wrote.
fn metavariable(tokens: &TokenStream) -> bool {
    let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
    trees.iter().enumerate().any(|(index, tree)| match tree {
        TokenTree::Punct(found) => {
            found.as_char() == '$'
                && !word(
                    index.checked_add(1).and_then(|after| trees.get(after)),
                    "crate",
                )
        },
        TokenTree::Group(group) => metavariable(&group.stream()),
        TokenTree::Ident(_) | TokenTree::Literal(_) => false,
    })
}

/// The comma-separated arguments of an attribute's list, each its own stream, without the empty one a trailing comma leaves.
fn arguments(tokens: &TokenStream) -> Vec<TokenStream> {
    let mut arguments = vec![TokenStream::new()];
    for tree in tokens.clone() {
        if matches!(&tree, TokenTree::Punct(found) if found.as_char() == ',') {
            arguments.push(TokenStream::new());
        } else if let Some(last) = arguments.last_mut() {
            last.extend([tree]);
        }
    }
    if arguments.last().is_some_and(TokenStream::is_empty) {
        arguments.pop();
    }
    arguments
}

/// The lints an `expect` or an `allow` names, without its `reason`.
fn lints(list: &syn::MetaList) -> String {
    match list.parse_args_with(Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated) {
        Ok(metas) => metas
            .iter()
            .filter_map(|meta| match meta {
                syn::Meta::Path(path) => Some(path_text(path)),
                syn::Meta::List(_) | syn::Meta::NameValue(_) => None,
            })
            .collect::<Vec<_>>()
            .join(", "),
        Err(_) => written(&list.tokens),
    }
}

/// The file a `#[path = "…"]` written as `meta` names, when it is one string literal.
fn literal(meta: &syn::Meta) -> Option<String> {
    let syn::Meta::NameValue(pair) = meta else {
        return None;
    };
    let syn::Expr::Lit(syn::ExprLit {
        lit: syn::Lit::Str(file),
        ..
    }) = &pair.value
    else {
        return None;
    };
    Some(file.value())
}

/// `tokens` as a person writes them: no space inside a path or a group's delimiters, one after a comma, and one on each side of a lone `=`.
fn written(tokens: &TokenStream) -> String {
    let mut text = String::new();
    let mut after_word = false;
    for tree in tokens.clone() {
        match tree {
            TokenTree::Ident(ident) => {
                if after_word {
                    text.push(' ');
                }
                text.push_str(&ident.to_string());
                after_word = true;
            },
            TokenTree::Literal(literal) => {
                if after_word {
                    text.push(' ');
                }
                text.push_str(&literal.to_string());
                after_word = true;
            },
            TokenTree::Punct(found) => {
                match found.as_char() {
                    ',' => text.push_str(", "),
                    '=' if found.spacing() == proc_macro2::Spacing::Alone => text.push_str(" = "),
                    other => text.push(other),
                }
                after_word = false;
            },
            TokenTree::Group(group) => {
                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::Brace => ("{ ", " }"),
                    Delimiter::None => ("", ""),
                };
                text.push_str(open);
                text.push_str(written(&group.stream()).trim_end_matches(", "));
                text.push_str(close);
                after_word = false;
            },
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::Path;

    use super::Allowlist;
    use crate::lints::{Kind, Source, Tree, scan, scan_source};
    use crate::write::Scratch;

    /// Every finding of the kind labeled `label` in `text`, as its line and message.
    fn found(label: &str, text: &str) -> Vec<(usize, String)> {
        scan_source(Path::new("."), "crates/x/src/lib.rs", text)
            .expect("the source parses")
            .findings
            .into_iter()
            .filter(|finding| finding.kind.label() == label)
            .map(|finding| (finding.line, finding.message))
            .collect()
    }

    /// Every `allow-attribute` finding in `text`, as its line and message.
    fn allows(text: &str) -> Vec<(usize, String)> {
        found("allow-attribute", text)
    }

    /// The line of every `broad-expectation` finding in `text`.
    fn broad(text: &str) -> Vec<usize> {
        found("broad-expectation", text)
            .into_iter()
            .map(|(line, _)| line)
            .collect()
    }

    #[test]
    fn an_allow_in_either_style_is_refused_and_names_its_lints() {
        assert_eq!(
            allows("#![allow(dead_code, clippy::unwrap_used)]\n#[allow(unused)]\nfn f() {}\n"),
            [
                (1, "`#![allow(dead_code, clippy::unwrap_used)]`".to_owned()),
                (2, "`#[allow(unused)]`".to_owned()),
            ]
        );
    }

    #[test]
    fn an_allow_on_any_item_statement_expression_or_field_is_refused() {
        let text = "struct S {\n    #[allow(dead_code)]\n    field: u8,\n}\nfn f() {\n    #[allow(unused_variables)]\n    let x = 1;\n    let y = #[allow(unused_parens)] (x);\n    match y { #[allow(unreachable_patterns)] _ => {} }\n}\nimpl S {\n    #[allow(clippy::unused_self)]\n    fn g(&self) {}\n}\n";
        let lines: Vec<usize> = allows(text).into_iter().map(|(line, _)| line).collect();
        assert_eq!(lines, [2, 6, 8, 9, 12]);
    }

    #[test]
    fn an_allow_inside_a_cfg_attr_however_nested_is_refused() {
        let found = allows(
            "#[cfg_attr(test, allow(dead_code))]\nfn f() {}\n#[cfg_attr(unix, cfg_attr(test, expect(x), allow(y)))]\nfn g() {}\n",
        );
        assert_eq!(
            found,
            [
                (1, "`allow(dead_code)` inside a `cfg_attr`".to_owned()),
                (3, "`allow(y)` inside a `cfg_attr`".to_owned()),
            ]
        );
    }

    #[test]
    fn an_allow_written_in_a_macro_is_refused_where_it_will_expand() {
        let text = "macro_rules! m {\n    () => {\n        #[allow(dead_code)]\n        fn f() {}\n        mod inner { #![allow(unused)] }\n        #[cfg_attr(test, allow(x))]\n        fn g() {}\n    };\n}\nfn h() { quiet!(#[allow(unused)] let x = 1;); }\n";
        let found = allows(text);
        let lines: Vec<usize> = found.iter().map(|(line, _)| *line).collect();
        assert_eq!(lines, [3, 5, 6, 10], "{found:?}");
        assert!(
            found
                .iter()
                .all(|(_, message)| message.ends_with("written in a macro's tokens"))
        );
    }

    #[test]
    fn an_allow_written_as_a_raw_identifier_is_refused() {
        let text = "#[r#allow(dead_code)]\nfn f() {}\n#[cfg_attr(test, r#allow(x))]\nfn g() {}\n#[r#cfg_attr(test, allow(y))]\nfn h() {}\n#[cfg_attr(test, r#allow(z) extra)]\nfn i() {}\nmacro_rules! m { () => { #![r#allow(w)] }; }\n";
        let found = allows(text);
        assert_eq!(
            found,
            [
                (1, "`#[allow(dead_code)]`".to_owned()),
                (3, "`allow(x)` inside a `cfg_attr`".to_owned()),
                (5, "`allow(y)` inside a `cfg_attr`".to_owned()),
                (7, "`allow(z)` inside a `cfg_attr`".to_owned()),
                (9, "`allow(w)` written in a macro's tokens".to_owned()),
            ]
        );
    }

    #[test]
    fn an_expectation_a_tool_attribute_and_the_word_in_text_are_not_allows() {
        let text = "#![expect(dead_code, reason = \"r\")]\n#[rustfmt::skip]\n#[doc = \"#[allow(x)]\"]\nfn f() { let allow = \"#[allow(x)]\"; call!(allow, [x]); }\n#[cfg_attr(test, expect(x))]\nfn g() {}\n#[tool::allow(x)]\n#[r#allowed(x)]\nfn h() {}\n";
        assert!(allows(text).is_empty(), "{:?}", allows(text));
    }

    #[test]
    fn an_allow_that_is_not_a_list_or_whose_lints_do_not_parse_is_still_refused() {
        let found = allows(
            "#[allow]\nfn f() {}\n#[allow(1 + 2)]\nfn g() {}\n#[cfg_attr(test, allow(x) extra)]\nfn h() {}\n",
        );
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(found[0], (1, "`#[allow()]`".to_owned()));
        assert_eq!(found[1].0, 3);
        assert_eq!(found[2].0, 5);
    }

    #[test]
    fn an_expectation_on_the_file_or_a_module_is_refused_whatever_it_names() {
        let text = "#![expect(dead_code, reason = \"r\")]\n#[expect(unsafe_code)]\nmod a;\npub(crate) mod b {\n    #![expect(clippy::too_many_lines, reason = \"r\")]\n    mod c {\n        #![r#expect(missing_docs)]\n    }\n}\n";
        assert_eq!(
            found("broad-expectation", text),
            [
                (
                    1,
                    "`expect(dead_code)` on the module or the crate this file is".to_owned()
                ),
                (2, "`expect(unsafe_code)` on a `mod`".to_owned()),
                (5, "`expect(clippy::too_many_lines)` on a `mod`".to_owned()),
                (7, "`expect(missing_docs)` on a `mod`".to_owned()),
            ]
        );
    }

    #[test]
    fn an_expectation_a_cfg_attr_applies_to_a_module_is_refused() {
        let text = "#![cfg_attr(test, expect(dead_code))]\n#[cfg_attr(unix, cfg_attr(test, allow(x), expect(y)))]\nmod a {}\n#[cfg_attr(test, expect(z) extra)]\nmod b {}\n";
        let found = found("broad-expectation", text);
        assert_eq!(
            found,
            [
                (
                    1,
                    "`expect(dead_code)` on the module or the crate this file is, inside a \
                     `cfg_attr`"
                        .to_owned()
                ),
                (2, "`expect(y)` on a `mod`, inside a `cfg_attr`".to_owned()),
                (4, "`expect(z)` on a `mod`, inside a `cfg_attr`".to_owned()),
            ]
        );
    }

    #[test]
    fn an_expectation_on_an_item_a_statement_or_an_expression_is_accepted() {
        let text = "#[expect(dead_code, reason = \"r\")]\nfn f() {\n    #![expect(unused)]\n    #[expect(unused_variables)]\n    let x = 1;\n}\n#[expect(clippy::x)]\nimpl S {\n    #[expect(y)]\n    fn g(&self) {}\n}\nmod m {\n    #[expect(z)]\n    fn h() {}\n}\n#[cfg_attr(test, expect(w))]\nstruct T;\n#[expect]\nfn i() {}\n";
        assert!(broad(text).is_empty(), "{:?}", broad(text));
    }

    #[test]
    fn an_expectation_written_in_a_macro_is_refused_where_it_applies_to_a_module() {
        let text = "macro_rules! m {\n    ($vis:vis $name:ident) => {\n        #[expect(dead_code)]\n        #[doc = \"d\"]\n        pub(crate) mod a {}\n        #[expect(unused)] $vis mod $name {}\n        mod b { #![expect(x)] fn f() {} }\n        mod $name { #![cfg_attr(test, expect(y))] }\n        #[expect(z)] fn g() { #![expect(w)] }\n        #[expect(v)] pub struct S;\n        #[expect(u)] #\n    };\n}\nquiet! { #[expect(t)] mod c {} }\n";
        let found = found("broad-expectation", text);
        let lines: Vec<usize> = found.iter().map(|(line, _)| *line).collect();
        assert_eq!(lines, [3, 6, 7, 8, 14], "{found:?}");
        assert!(
            found
                .iter()
                .all(|(_, message)| message.ends_with("written in a macro's tokens")),
            "{found:?}"
        );
    }

    #[test]
    fn a_matcher_is_a_pattern_and_applies_nothing() {
        let text = "macro_rules! m {\n    (#[expect($lint:path)] mod $name:ident) => {};\n    ($x:tt) => { macro_rules! inner { (mod m { #![expect(x)] }) => {}; } };\n}\n";
        assert!(broad(text).is_empty(), "{:?}", broad(text));
    }

    /// Every `vacuous-cfg` finding in `text`, as its line and message.
    fn vacuous(text: &str) -> Vec<(usize, String)> {
        found("vacuous-cfg", text)
    }

    #[test]
    fn a_condition_that_is_the_same_in_every_build_is_refused() {
        let text = "#![cfg(true)]\n#[cfg(any())]\nfn a() {}\n#[cfg(all())]\nfn b() {}\n#[cfg(not(any()))]\nfn c() {}\n#[cfg(not(all()))]\nfn d() {}\n#[cfg(false)]\nfn e() {}\n#[cfg(all(unix, any()))]\nfn f() {}\n#[cfg(any(unix, r#all()))]\nfn g() {}\n#[r#cfg(all(not(false), true,))]\nfn h() {}\n";
        assert_eq!(
            vacuous(text),
            [
                (1, "`cfg(true)` is always true".to_owned()),
                (2, "`cfg(any())` is always false".to_owned()),
                (4, "`cfg(all())` is always true".to_owned()),
                (6, "`cfg(not(any()))` is always true".to_owned()),
                (8, "`cfg(not(all()))` is always false".to_owned()),
                (10, "`cfg(false)` is always false".to_owned()),
                (12, "`cfg(all(unix, any()))` is always false".to_owned()),
                (14, "`cfg(any(unix, r#all()))` is always true".to_owned()),
                (16, "`cfg(all(not(false), true))` is always true".to_owned()),
            ]
        );
    }

    #[test]
    fn a_condition_that_holds_a_constant_part_is_refused_by_its_outermost_one() {
        let text = "#[cfg(any(unix, any()))]\nfn a() {}\n#[cfg(all(unix, not(false)))]\nfn b() {}\n#[cfg(all(unix, any(windows, not(any(test, all())))))]\nfn c() {}\n";
        assert_eq!(
            vacuous(text),
            [
                (
                    1,
                    "`cfg(any(unix, any()))` holds `any()`, which is always false".to_owned()
                ),
                (
                    3,
                    "`cfg(all(unix, not(false)))` holds `not(false)`, which is always true"
                        .to_owned()
                ),
                (
                    5,
                    "`cfg(all(unix, any(windows, not(any(test, all())))))` holds \
                     `not(any(test, all()))`, which is always false"
                        .to_owned()
                ),
            ]
        );
    }

    #[test]
    fn a_condition_the_build_decides_is_accepted() {
        let text = "#[cfg(test)]\nfn a() {}\n#[cfg(all(unix, feature = \"x\"))]\nfn b() {}\n#[cfg(not(test))]\nfn c() {}\n#[cfg(any(unix, windows))]\nfn d() {}\n#[cfg(r#true)]\nfn e() {}\n#[cfg(not(any(), all()))]\nfn f() {}\n#[cfg(feature(any()))]\nfn g() {}\n#[cfg(true false)]\nfn h() {}\n#[cfg]\n#[cfg = \"x\"]\n#[doc(cfg(any()))]\n#[doc = \"#[cfg(any())]\"]\nfn i() -> bool { cfg!(debug_assertions) && not_cfg!(any()) }\n";
        assert!(vacuous(text).is_empty(), "{:?}", vacuous(text));
    }

    #[test]
    fn a_constant_in_a_cfg_attr_or_a_cfg_macro_is_refused() {
        let text = "#[cfg_attr(any(), derive(Debug))]\nstruct A;\n#[cfg_attr(unix, cfg(all()), cfg_attr(false, derive(Clone)))]\nfn b() {}\nfn c() -> bool {\n    cfg!(any()) || core::cfg!(not(any()))\n}\n";
        assert_eq!(
            vacuous(text),
            [
                (1, "`cfg_attr(any(), …)` is always false".to_owned()),
                (
                    3,
                    "`cfg(all())` is always true, inside a `cfg_attr`".to_owned()
                ),
                (
                    3,
                    "`cfg_attr(false, …)` is always false, inside a `cfg_attr`".to_owned()
                ),
                (6, "`cfg!(any())` is always false".to_owned()),
                (6, "`cfg!(not(any()))` is always true".to_owned()),
            ]
        );
    }

    #[test]
    fn a_constant_written_in_a_macro_is_refused_where_it_will_expand() {
        let text = "macro_rules! m {\n    (#[cfg(any())] $i:item) => {\n        #[cfg(any())]\n        fn g() {}\n        fn h() -> bool { cfg!(all()) }\n        #[cfg_attr(not(all()), derive(Debug))]\n        struct S;\n    };\n}\nfn f() { quiet!(if cfg!(true) {}); }\n";
        let found = vacuous(text);
        let lines: Vec<usize> = found.iter().map(|(line, _)| *line).collect();
        assert_eq!(lines, [3, 5, 6, 10], "{found:?}");
        assert!(
            found
                .iter()
                .all(|(_, message)| message.ends_with("written in a macro's tokens")),
            "{found:?}"
        );
    }

    /// Every `opaque-macro-syntax` finding in `text`, as its line and message.
    fn opaque(text: &str) -> Vec<(usize, String)> {
        found("opaque-macro-syntax", text)
    }

    #[test]
    fn an_attribute_a_derive_list_or_a_condition_a_metavariable_supplies_is_refused() {
        let text = "macro_rules! m {\n    ($lint:ident, $meta:meta, $d:path, $c:meta, $a:meta) => {\n        #[$lint(dead_code)]\n        fn f() {}\n        #[$meta]\n        fn g() {}\n        #[derive(Debug, $d)]\n        struct S;\n        #[cfg($c)]\n        fn h() {}\n        #[cfg_attr(test, $a)]\n        fn i() {}\n        #[cfg_attr(feature = $c, derive(Debug))]\n        struct T;\n        mod m { #![$lint] }\n        fn j() -> bool { cfg!(any($c)) }\n        #[clippy::$lint]\n        fn k() {}\n    };\n}\n";
        assert_eq!(
            opaque(text),
            [
                (
                    3,
                    "`$lint(dead_code)`: an attribute a metavariable names, written in a macro's \
                     tokens"
                        .to_owned()
                ),
                (
                    5,
                    "`$meta`: an attribute a metavariable names, written in a macro's tokens"
                        .to_owned()
                ),
                (
                    7,
                    "`derive(Debug, $d)`: a derive list a metavariable is part of, written in a \
                     macro's tokens"
                        .to_owned()
                ),
                (
                    9,
                    "`cfg($c)`: a condition a metavariable is part of, written in a macro's tokens"
                        .to_owned()
                ),
                (
                    11,
                    "`$a`: an attribute a metavariable names, inside a `cfg_attr` written in a \
                     macro's tokens"
                        .to_owned()
                ),
                (
                    13,
                    "`cfg_attr(feature = $c, …)`: a condition a metavariable is part of, written \
                     in a macro's tokens"
                        .to_owned()
                ),
                (
                    15,
                    "`$lint`: an attribute a metavariable names, written in a macro's tokens"
                        .to_owned()
                ),
                (
                    16,
                    "`cfg!(any($c))`: a condition a metavariable is part of, written in a macro's \
                     tokens"
                        .to_owned()
                ),
                (
                    17,
                    "`clippy::$lint`: an attribute a metavariable names, written in a macro's tokens"
                        .to_owned()
                ),
            ]
        );
    }

    #[test]
    fn a_name_the_macro_writes_and_crate_are_accepted() {
        let text = "macro_rules! m {\n    ($(#[$meta:meta])* $name:ident, $doc:literal) => {\n        #[doc = $doc]\n        #[doc = concat!(\"x\", $doc)]\n        #[derive(Debug, $crate::Named)]\n        #[$crate::marker]\n        #[cfg(feature = \"x\")]\n        #[path = \"x.rs\"]\n        mod $name {}\n        const T: &str = include_str!($doc);\n    };\n}\nuse std::include;\nuse core::cfg as cfg;\nuse a::{b as c, include_bytes as bytes};\n#[path = \"a.rs\"]\nmod a;\n";
        assert!(opaque(text).is_empty(), "{:?}", opaque(text));
    }

    #[test]
    fn a_redirect_whose_file_is_not_one_literal_is_refused() {
        let text = "include!(concat!(env!(\"OUT_DIR\"), \"/x.rs\"));\n#[path = concat!(\"a\", \".rs\")]\nmod a;\n#[cfg_attr(unix, path = PATH)]\nmod b;\nmacro_rules! m {\n    ($file:literal) => {\n        include!($file);\n        #[path = $file]\n        mod c;\n    };\n}\nfn f() -> &'static str { std::include!(\"a\" \"b\") }\n#[path]\nmod d;\n";
        assert_eq!(
            opaque(text),
            [
                (
                    1,
                    "`include!(concat!(env!(\"OUT_DIR\"), \"/x.rs\"))`, whose file is not one \
                     string literal"
                        .to_owned()
                ),
                (2, "`path` whose file is not one string literal".to_owned()),
                (
                    4,
                    "`path` whose file is not one string literal, inside a `cfg_attr`".to_owned()
                ),
                (
                    8,
                    "`include!($file)`, whose file is not one string literal, written in a macro's \
                     tokens"
                        .to_owned()
                ),
                (
                    9,
                    "`path` whose file is not one string literal, written in a macro's tokens"
                        .to_owned()
                ),
                (
                    13,
                    "`include!(\"a\" \"b\")`, whose file is not one string literal".to_owned()
                ),
                (14, "`path` whose file is not one string literal".to_owned()),
            ]
        );
    }

    #[test]
    fn a_rename_of_include_or_cfg_is_refused() {
        let text = "use std::include as splice;\nuse core::{cfg as when, include_str as text, cfg};\nuse std::r#include as include;\nfn f() {\n    use std::cfg as r#c;\n}\n";
        assert_eq!(
            opaque(text),
            [
                (
                    1,
                    "`include as splice`: a rename hides `include!` from the rules that find it by \
                     name"
                        .to_owned()
                ),
                (
                    2,
                    "`cfg as when`: a rename hides `cfg!` from the rules that find it by name"
                        .to_owned()
                ),
                (
                    5,
                    "`cfg as c`: a rename hides `cfg!` from the rules that find it by name"
                        .to_owned()
                ),
            ]
        );
    }

    /// Every `include-redirect` finding in `text`, as its line and message.
    fn redirects(text: &str) -> Vec<(usize, String)> {
        found("include-redirect", text)
    }

    #[test]
    fn a_redirect_to_a_literal_file_reaches_a_path_beside_its_file_and_is_refused_unless_listed() {
        let text = "include!(\"part.rs\");\n#[path = \"../other/x.rs\"]\nmod x;\n#[cfg_attr(unix, r#path = \"./unix.rs\")]\nmod os;\nfn f() -> &'static str { std::include!(\"value.rs\") }\n#[doc = include_str!(\"README.md\")]\nconst T: &[u8] = include_bytes!(\"t.bin\");\nmod declared;\n";
        let unlisted = "and docs/strictness/redirects.toml does not list that pair";
        assert_eq!(
            redirects(text),
            [
                (
                    1,
                    format!("`include!(\"part.rs\")` reaches crates/x/src/part.rs, {unlisted}")
                ),
                (
                    2,
                    format!("`path = \"../other/x.rs\"` reaches crates/x/other/x.rs, {unlisted}")
                ),
                (
                    4,
                    format!(
                        "`path = \"./unix.rs\"` reaches crates/x/src/unix.rs, inside a `cfg_attr`, \
                         {unlisted}"
                    )
                ),
                (
                    6,
                    format!("`include!(\"value.rs\")` reaches crates/x/src/value.rs, {unlisted}")
                ),
            ]
        );
    }

    #[test]
    fn a_redirect_that_resolves_against_what_surrounds_it_is_always_refused() {
        let text = "#![path = \"crate.rs\"]\nmod outer {\n    #[path = \"inner.rs\"]\n    mod inner;\n}\nfn f() {\n    #[path = \"g.rs\"]\n    mod g;\n}\nmacro_rules! m {\n    () => {\n        include!(\"x.rs\");\n        #[path = \"y.rs\"]\n        mod y;\n    };\n}\n";
        let nowhere = "which resolves where no row of docs/strictness/redirects.toml can name what it reaches";
        assert_eq!(
            redirects(text),
            [
                (1, format!("`path = \"crate.rs\"`, {nowhere}")),
                (3, format!("`path = \"inner.rs\"`, {nowhere}")),
                (7, format!("`path = \"g.rs\"`, {nowhere}")),
                (
                    12,
                    format!("`include!(\"x.rs\")`, written in a macro's tokens, {nowhere}")
                ),
                (
                    13,
                    format!("`path = \"y.rs\"`, written in a macro's tokens, {nowhere}")
                ),
            ]
        );
    }

    /// A scratch repository named for `label`, holding the allowlist `allowlist`, the ceiling `ceiling`, and `files`.
    fn repository(label: &str, allowlist: &str, ceiling: &str, files: &[(&str, &str)]) -> Scratch {
        let mut written = vec![
            ("docs/strictness/redirects.toml", allowlist),
            ("xtask/ceilings/redirects.txt", ceiling),
        ];
        written.extend_from_slice(files);
        Scratch::new(label, &written).expect("a scratch directory")
    }

    /// Scan the files of `scratch` that `read` names, each holding the text given.
    fn scan_files(scratch: &Scratch, read: &[(&str, &str)]) -> io::Result<Vec<(String, usize)>> {
        let sources: Vec<Source> = read
            .iter()
            .map(|(path, text)| Source::parse(path, (*text).to_owned()).expect("parses"))
            .collect();
        let scanned = scan(&Tree {
            root: scratch.path(),
            sources: &sources,
        })?;
        Ok(scanned
            .findings
            .into_iter()
            .filter(|finding| finding.kind == Kind::IncludeRedirect)
            .map(|finding| (finding.file, finding.line))
            .collect())
    }

    const PAIRS: &str = "# Pairs.\n\n[[redirect]]\nfile = \"c/tests/t.rs\"\ntarget = \"c/src/shared.rs\"\n\n[[redirect]]\n# The order of the keys is free.\ntarget = \"c/src/shared.rs\"\nfile = \"c/src/bin.rs\"\n";
    const BIN: &str = "include!(\"shared.rs\");\n";
    const TEST: &str =
        "#[path = \"../src/shared.rs\"]\nmod shared;\n#[path = \"other.rs\"]\nmod other;\n";

    #[test]
    fn a_pair_the_allowlist_lists_is_admitted_and_every_other_redirect_is_refused() {
        let scratch = repository(
            "attributes-admitted",
            PAIRS,
            "# Rows.\n2\n",
            &[("c/src/bin.rs", BIN), ("c/tests/t.rs", TEST)],
        );
        let found = scan_files(&scratch, &[("c/src/bin.rs", BIN), ("c/tests/t.rs", TEST)])
            .expect("the allowlist holds");
        assert_eq!(found, [("c/tests/t.rs".to_owned(), 3)]);
        let alone = scan_files(
            &scratch,
            &[("c/fixture.rs", "include!(\"src/shared.rs\");\n")],
        )
        .expect("a row for a file not read is passed over");
        assert_eq!(alone, [("c/fixture.rs".to_owned(), 1)]);
    }

    #[test]
    fn a_row_the_tree_does_not_make_stops_the_gate() {
        let scratch = repository(
            "attributes-stale",
            PAIRS,
            "2\n",
            &[("c/src/bin.rs", "fn main() {}\n"), ("c/tests/t.rs", TEST)],
        );
        let stale = scan_files(
            &scratch,
            &[("c/src/bin.rs", "fn main() {}\n"), ("c/tests/t.rs", TEST)],
        )
        .expect_err("a stale row");
        assert_eq!(
            stale.to_string(),
            "docs/strictness/redirects.toml:7: lists c/src/bin.rs reaching c/src/shared.rs, and \
             c/src/bin.rs makes no such redirect; remove the row and lower \
             xtask/ceilings/redirects.txt with it"
        );
        let gone = repository("attributes-gone", PAIRS, "2\n", &[("c/tests/t.rs", TEST)]);
        let vanished = scan_files(&gone, &[("c/tests/t.rs", TEST)]).expect_err("a row for no file");
        assert!(
            vanished.to_string().contains("c/src/bin.rs does not exist"),
            "{vanished}"
        );
    }

    #[test]
    fn a_ceiling_that_is_not_the_number_of_rows_stops_the_gate_and_missing_files_allow_nothing() {
        let scratch = repository("attributes-ceiling", PAIRS, "# Rows.\n3\n", &[]);
        let above = scan_files(&scratch, &[]).expect_err("a ceiling above the rows");
        assert!(
            above
                .to_string()
                .starts_with("xtask/ceilings/redirects.txt: holds 3, and"),
            "{above}"
        );
        let empty = Scratch::new("attributes-no-allowlist", &[("c/src/bin.rs", BIN)])
            .expect("a scratch directory");
        let found = scan_files(&empty, &[("c/src/bin.rs", BIN)]).expect("nothing is listed");
        assert_eq!(found, [("c/src/bin.rs".to_owned(), 1)]);
        let rows_without_ceiling = Scratch::new(
            "attributes-no-ceiling",
            &[("docs/strictness/redirects.toml", PAIRS)],
        )
        .expect("a scratch directory");
        let unbounded =
            scan_files(&rows_without_ceiling, &[]).expect_err("a missing ceiling is zero");
        assert!(unbounded.to_string().contains("holds 0"), "{unbounded}");
    }

    #[test]
    fn every_line_the_allowlist_reader_does_not_understand_is_refused() {
        let text = "file = \"a.rs\"\n[[redirect]]\nfile = \"a.rs\"\nfile = \"b.rs\"\nsource = \"c.rs\"\ntarget = \"../d.rs\"\nloose\n[[redirect]]\nfile = \"a/./b.rs\"\ntarget = a.rs\n[[redirect]]\nfile = \"x.rs\"\ntarget = \"y\\\\z.rs\"\n[[redirect]]\nfile = \"p.rs\"\ntarget = \"q.rs\"\n[[redirect]]\nfile = \"p.rs\"\ntarget = \"q.rs\"\n";
        let errors = Allowlist::parse(text).expect_err("refused");
        assert_eq!(
            errors,
            [
                "docs/strictness/redirects.toml:1: outside any `[[redirect]]` table: file = \"a.rs\"",
                "docs/strictness/redirects.toml:4: `file` is written a second time",
                "docs/strictness/redirects.toml:5: `source` is not `file` or `target`",
                "docs/strictness/redirects.toml:6: `target` is not a repository path in quotes, \
                 with forward slashes and no `.` or `..`",
                "docs/strictness/redirects.toml:7: is neither a comment, `[[redirect]]`, nor `key \
                 = \"path\"`: loose",
                "docs/strictness/redirects.toml:2: a `[[redirect]]` table has one `file` and one \
                 `target`",
                "docs/strictness/redirects.toml:9: `file` is not a repository path in quotes, \
                 with forward slashes and no `.` or `..`",
                "docs/strictness/redirects.toml:10: `target` is not a repository path in quotes, \
                 with forward slashes and no `.` or `..`",
                "docs/strictness/redirects.toml:8: a `[[redirect]]` table has one `file` and one \
                 `target`",
                "docs/strictness/redirects.toml:13: `target` is not a repository path in quotes, \
                 with forward slashes and no `.` or `..`",
                "docs/strictness/redirects.toml:11: a `[[redirect]]` table has one `file` and one \
                 `target`",
                "docs/strictness/redirects.toml:17: lists p.rs and q.rs a second time",
            ]
        );
        assert!(Allowlist::parse("# Only comments.\n\n").is_ok_and(|read| read.pairs.is_empty()));
    }

    #[test]
    fn a_ceiling_is_one_number_among_comments() {
        let read = |text: &str| super::ceiling(text).map_err(|refusal| refusal.to_string());
        assert_eq!(read("# SPDX\n\n# Rows.\n4\n"), Ok(4));
        let refused = |line: &str| {
            format!(
                "xtask/ceilings/redirects.txt: holds comment lines and one number, and `{line}` is \
                 not that"
            )
        };
        assert_eq!(
            read("# nothing\n"),
            Err("xtask/ceilings/redirects.txt: holds no number".to_owned())
        );
        assert_eq!(read("1\n2\n"), Err(refused("2")));
        assert_eq!(read("four\n"), Err(refused("four")));
    }

    #[test]
    fn a_repository_path_is_folded_and_held_to_being_one() {
        assert_eq!(super::normalize("a/./b/../c.rs"), "a/c.rs");
        assert_eq!(super::normalize("../../x.rs"), "../../x.rs");
        assert_eq!(super::join(super::parent("top.rs"), "x.rs"), "x.rs");
        assert!(super::repository_path("crates/a/src/b.rs"));
        assert!(!super::repository_path("crates//b.rs"));
        assert!(!super::repository_path("/abs.rs"));
    }

    #[test]
    fn tokens_are_written_back_the_way_a_person_writes_them() {
        let tokens: proc_macro2::TokenStream =
            "all(unix, feature = \"x\", not(any()), $crate::a, [b], { c }, d e,)"
                .parse()
                .expect("tokens");
        assert_eq!(
            super::written(&tokens),
            "all(unix, feature = \"x\", not(any()), $crate::a, [b], { c }, d e)"
        );
    }
}
