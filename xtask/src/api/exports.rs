// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compare each public module with its entry in the contract.

use std::collections::BTreeSet;

use syn::{Attribute, Ident, Item, TypeParamBound, UseTree, Visibility};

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

/// Report each name that only the module or only its entry holds.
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
    unlisted.chain(absent).collect()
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
    use super::compare;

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
