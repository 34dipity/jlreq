// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compare each public module with its entry in the contract.

use std::collections::BTreeSet;

use proc_macro2::{TokenStream, TokenTree};
use syn::{Attribute, Ident, Item, ItemMacro, TypeParamBound, UseTree, Visibility};

use super::contract::FILE;
use super::operations::public;
use super::source::verification;

/// The names that a `use` tree brings into its module.
fn imported(tree: &UseTree) -> Vec<String> {
    match tree {
        UseTree::Path(path) => imported(&path.tree),
        UseTree::Name(name) => vec![name.ident.to_string()],
        UseTree::Rename(name) => vec![name.rename.to_string()],
        UseTree::Glob(_) => vec!["*".to_owned()],
        UseTree::Group(group) => group.items.iter().flat_map(imported).collect(),
    }
}

/// The attributes, the visibility, and the name of an item that declares one name.
fn named(item: &Item) -> Option<(&[Attribute], &Visibility, &Ident)> {
    Some(if let Item::Const(item) = item {
        (&item.attrs, &item.vis, &item.ident)
    } else if let Item::Enum(item) = item {
        (&item.attrs, &item.vis, &item.ident)
    } else if let Item::ExternCrate(item) = item {
        let name = item.rename.as_ref().map_or(&item.ident, |(_, name)| name);
        (&item.attrs, &item.vis, name)
    } else if let Item::Fn(item) = item {
        (&item.attrs, &item.vis, &item.sig.ident)
    } else if let Item::Mod(item) = item {
        (&item.attrs, &item.vis, &item.ident)
    } else if let Item::Static(item) = item {
        (&item.attrs, &item.vis, &item.ident)
    } else if let Item::Struct(item) = item {
        (&item.attrs, &item.vis, &item.ident)
    } else if let Item::Trait(item) = item {
        (&item.attrs, &item.vis, &item.ident)
    } else if let Item::Type(item) = item {
        (&item.attrs, &item.vis, &item.ident)
    } else if let Item::Union(item) = item {
        (&item.attrs, &item.vis, &item.ident)
    } else {
        return None;
    })
}

/// The names that an item gives its module, with the attributes and visibility that qualify them.
fn declared(item: &Item) -> Option<(&[Attribute], &Visibility, Vec<String>)> {
    if let Item::Use(item) = item {
        return Some((&item.attrs, &item.vis, imported(&item.tree)));
    }
    let (attributes, visibility, name) = named(item)?;
    Some((attributes, visibility, vec![name.to_string()]))
}

/// Whether tokens hold neither `pub` nor another invocation.
///
/// A macro can take `pub(crate)` apart, so a restricted visibility counts as `pub`.
fn closed(tokens: &TokenStream) -> bool {
    tokens.clone().into_iter().all(|token| match token {
        TokenTree::Group(group) => closed(&group.stream()),
        TokenTree::Ident(name) => name != "pub",
        TokenTree::Punct(mark) => mark.as_char() != '!',
        TokenTree::Literal(_) => true,
    })
}

/// Whether an item carries an attribute, or can carry it under a condition.
fn carries(attributes: &[Attribute], name: &str) -> bool {
    attributes
        .iter()
        .any(|attribute| attribute.path().is_ident(name) || attribute.path().is_ident("cfg_attr"))
}

/// Whether the module defines the macro before its invocation, and nothing in either can export a name.
///
/// A module that defines the macro under a condition can still invoke a macro from elsewhere.
/// So can one that takes the macros of a child module.
fn silent(call: &ItemMacro, earlier: &[Item]) -> bool {
    let definitions: Vec<_> = earlier
        .iter()
        .filter_map(|item| {
            let Item::Macro(definition) = item else {
                return None;
            };
            let name = definition.ident.as_ref()?;
            call.mac.path.is_ident(name).then_some(definition)
        })
        .collect();
    let conditional = |attribute: &Attribute| attribute.path().is_ident("cfg");
    let mut bodies = definitions.iter().map(|definition| &definition.mac.tokens);
    definitions
        .iter()
        .any(|definition| !definition.attrs.iter().any(conditional))
        && !earlier
            .iter()
            .any(|item| matches!(item, Item::Mod(child) if carries(&child.attrs, "macro_use")))
        && bodies.all(closed)
        && closed(&call.mac.tokens)
}

/// Name an item that can export a name which the source of its module doesn't show.
fn hidden(item: &Item, earlier: &[Item]) -> Option<String> {
    let Item::Macro(call) = item else {
        let shown = declared(item).is_some() || matches!(item, Item::Impl(_));
        let kind = if matches!(item, Item::ForeignMod(_)) {
            "a foreign block"
        } else {
            "an item of an unknown kind"
        };
        return (!shown).then(|| kind.to_owned());
    };
    let (name, shown) = if let Some(name) = &call.ident {
        (name.to_string(), !carries(&call.attrs, "macro_export"))
    } else {
        let path = call.mac.path.segments.iter();
        let names: Vec<_> = path.map(|segment| segment.ident.to_string()).collect();
        (names.join("::"), silent(call, earlier))
    };
    (!shown && !verification(&call.attrs)).then(|| format!("`{name}!`"))
}

/// Report each name that only the module or only its entry holds, and each item that can hide a name.
pub(super) fn compare(path: &str, items: &BTreeSet<String>, file: &syn::File) -> Vec<String> {
    let exported: BTreeSet<String> = file
        .items
        .iter()
        .filter_map(declared)
        .filter(|(attributes, visibility, _)| public(visibility) && !verification(attributes))
        .flat_map(|(_, _, names)| names)
        .collect();
    if exported.contains("*") {
        return vec![format!(
            "`{path}` re-exports `*`, so its names aren't in its source"
        )];
    }
    let unlisted = exported
        .difference(items)
        .map(|name| format!("`{path}::{name}` is public, but {FILE} doesn't list it"));
    let absent = items
        .difference(&exported)
        .map(|name| format!("{FILE} lists `{path}::{name}`, but the module doesn't export it"));
    let hidden = file
        .items
        .iter()
        .enumerate()
        .filter_map(|(at, item)| hidden(item, file.items.get(..at).unwrap_or_default()))
        .map(|item| format!("`{path}` holds {item}, whose names this gate doesn't read"));
    unlisted.chain(absent).chain(hidden).collect()
}

/// Whether the module keeps the trait or module that starts a supertrait's path to itself.
fn private(bound: &TypeParamBound, items: &[Item]) -> bool {
    let TypeParamBound::Trait(bound) = bound else {
        return false;
    };
    let first = bound.path.segments.first().map(|first| &first.ident);
    items
        .iter()
        .filter(|item| matches!(item, Item::Mod(_) | Item::Trait(_)))
        .filter_map(named)
        .any(|(_, visibility, name)| Some(name) == first && !public(visibility))
}

/// Report a trait of the module that an adopter can implement.
pub(super) fn unsealed(path: &str, file: &syn::File) -> Option<String> {
    let sealed = file.items.iter().any(|item| {
        matches!(item, Item::Trait(item)
            if path.ends_with(&format!("::{}", item.ident))
                && public(&item.vis)
                && item.supertraits.iter().any(|bound| private(bound, &file.items)))
    });
    (!sealed).then(|| format!("{FILE} seals `{path}`, which has no private supertrait"))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::compare;

    #[test]
    fn the_core_exports_a_must_use_predicate_and_keeps_the_range_table_private() {
        let root = syn::parse_file(include_str!("../../../crates/jlreq-core/src/lib.rs"))
            .expect("the core crate root");
        let names: BTreeSet<_> = root
            .items
            .iter()
            .filter_map(super::declared)
            .filter(|(_, visibility, _)| super::public(visibility))
            .flat_map(|(_, _, names)| names)
            .collect();
        assert!(names.contains("is_unified_ideograph"));
        assert!(!names.contains("generated"));
        assert!(!names.contains("spec"));

        let spec = syn::parse_file(include_str!("../../../crates/jlreq-core/src/spec.rs"))
            .expect("the scalar lookup");
        let (attributes, _, _) = spec
            .items
            .iter()
            .filter_map(super::named)
            .find(|(_, visibility, name)| super::public(visibility) && *name == "is_ideograph")
            .expect("the public predicate");
        assert!(
            attributes
                .iter()
                .any(|attr| attr.path().is_ident("must_use"))
        );
    }

    #[test]
    fn a_module_exports_exactly_the_names_of_its_entry() {
        let items = ["Style", "compose", "trace"].map(str::to_owned).into();
        let compare = |source: &str| {
            let file = syn::parse_str(source).expect("a module");
            compare("jlreq", &items, &file)
        };
        let exact = "mod detail; pub mod trace; pub use detail::{Layout as Style, compose};";
        assert_eq!(compare(exact), [""; 0]);
        assert_eq!(
            compare(&format!("{exact} #[cfg(kani)] pub fn law() {{}}")),
            [""; 0]
        );
        assert_eq!(
            compare("pub struct Style; pub struct Rule; pub(crate) fn compose() {} pub mod trace;"),
            [
                "`jlreq::Rule` is public, but docs/public-api.toml doesn't list it",
                "docs/public-api.toml lists `jlreq::compose`, but the module doesn't export it",
            ]
        );
        assert_eq!(
            compare(&format!("{exact} pub use detail::*;")),
            ["`jlreq` re-exports `*`, so its names aren't in its source"]
        );
        assert_eq!(
            compare(&format!("{exact} pub extern crate alloc as heap;")),
            ["`jlreq::heap` is public, but docs/public-api.toml doesn't list it"]
        );
    }

    #[test]
    fn an_item_that_can_hide_an_export_is_refused() {
        let compare = |source: &str| {
            let file = syn::parse_str(source).expect("a module");
            compare("jlreq", &BTreeSet::new(), &file)
        };
        let table = "macro_rules! table { ($name:ident) => { struct $name; } }";
        let open = "macro_rules! table { () => { pub struct Rule; } }";
        let split = "macro_rules! table { ($a:tt $b:tt) => { $a struct Rule; } }";
        for shown in [
            "impl Style {}",
            table,
            &format!("{table} table!(Rule); {open}"),
            "#[cfg(kani)] laws!();",
        ] {
            assert_eq!(compare(shown), [""; 0], "{shown}");
        }
        for (source, hidden) in [
            ("laws!();", "`laws!`"),
            ("crate::laws!();", "`crate::laws!`"),
            (&format!("{split} table!(pub(crate));"), "`table!`"),
            (&format!("{open} table!(); {table}"), "`table!`"),
            (&format!("table!(Rule); {table}"), "`table!`"),
            (
                &format!("#[cfg(unix)] {open} #[cfg(windows)] {table} table!();"),
                "`table!`",
            ),
            (&format!("#[cfg(unix)] {table} table!(Rule);"), "`table!`"),
            (
                &format!("#[cfg_attr(unix, cfg(unix))] {table} table!(Rule);"),
                "`table!`",
            ),
            (
                &format!("{table} #[macro_use] mod inner {{ {open} }} table!(Rule);"),
                "`table!`",
            ),
            (
                "macro_rules! open { () => { laws!(); } } open!();",
                "`open!`",
            ),
            (&format!("#[macro_export] {table}"), "`table!`"),
            (
                &format!("#[cfg_attr(unix, macro_export)] {table}"),
                "`table!`",
            ),
            ("unsafe extern \"C\" { pub fn law(); }", "a foreign block"),
            ("pub macro open() {}", "an item of an unknown kind"),
        ] {
            let violation = format!("`jlreq` holds {hidden}, whose names this gate doesn't read");
            assert_eq!(compare(source), [violation], "{source}");
        }
    }

    #[test]
    fn a_sealed_trait_is_public_and_has_a_private_supertrait() {
        let unsealed = |source: &str| {
            let file = syn::parse_str(source).expect("a module");
            super::unsealed("jlreq_core::axis::Axis", &file)
        };
        for closed in [
            "mod private { pub trait Sealed {} } pub trait Axis: Copy + private::Sealed {}",
            "trait Sealed {} pub trait Axis: Sealed {}",
        ] {
            assert_eq!(unsealed(closed), None, "{closed}");
        }
        for open in [
            "pub trait Axis {}",
            "use core::marker::Copy; pub trait Axis: Copy {}",
            "pub mod open { pub trait Sealed {} } pub trait Axis: open::Sealed {}",
            "trait Sealed {} trait Axis: Sealed {}",
            "trait Sealed {} pub struct Axis;",
        ] {
            assert!(unsealed(open).is_some(), "{open}");
        }
    }
}
