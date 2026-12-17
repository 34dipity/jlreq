// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Derive the public members of both libraries, including their private implementation modules.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
};

use super::{
    AllowedModule,
    source::{Sources, verification},
};

const FILE: &str = "docs/design/public-operations.tsv";

type Members = BTreeMap<String, BTreeSet<String>>;

const fn public(vis: &syn::Visibility) -> bool {
    matches!(vis, syn::Visibility::Public(_))
}

fn methods(items: &syn::ItemImpl, members: &mut Members) {
    let syn::Type::Path(receiver) = &*items.self_ty else {
        return;
    };
    let Some(name) = receiver.path.segments.last() else {
        return;
    };
    if items.trait_.is_some() || verification(&items.attrs) {
        return;
    }
    let entries = members.entry(name.ident.to_string()).or_default();
    for item in &items.items {
        if let syn::ImplItem::Fn(method) = item {
            if public(&method.vis) && !verification(&method.attrs) {
                entries.insert(method.sig.ident.to_string());
            }
        } else if let syn::ImplItem::Const(value) = item {
            if public(&value.vis) && !verification(&value.attrs) {
                entries.insert(value.ident.to_string());
            }
        }
    }
}

fn inspect(item: &syn::Item, members: &mut Members) {
    if let syn::Item::Impl(items) = item {
        methods(items, members);
    } else if let syn::Item::Enum(choices) = item {
        if public(&choices.vis) && !verification(&choices.attrs) {
            let target = members.entry(choices.ident.to_string()).or_default();
            for variant in &choices.variants {
                target.insert(variant.ident.to_string());
            }
        }
    } else if let syn::Item::Struct(shape) = item {
        if public(&shape.vis) && !verification(&shape.attrs) {
            let target = members.entry(shape.ident.to_string()).or_default();
            for field in &shape.fields {
                if public(&field.vis) {
                    if let Some(name) = &field.ident {
                        target.insert(name.to_string());
                    }
                }
            }
        }
    }
}

fn operations(sources: &Sources, modules: &[AllowedModule]) -> io::Result<BTreeSet<String>> {
    let mut required = BTreeSet::new();
    for package in ["jlreq", "jlreq_core"] {
        let mut members = Members::new();
        sources.visit(package, &mut |item| inspect(item, &mut members))?;
        for module in modules {
            if module.path.split("::").next() != Some(package) {
                continue;
            }
            for name in &module.items {
                if let Some(items) = members.get(name) {
                    for operation in items {
                        required.insert(format!("{}::{name}::{operation}", module.path));
                    }
                }
            }
        }
    }
    Ok(required)
}

pub(super) fn check(
    root: &Path,
    sources: &Sources,
    modules: &[AllowedModule],
) -> io::Result<Vec<String>> {
    let mut required = operations(sources, modules)?;
    let mut problems = Vec::new();
    let source = match fs::read_to_string(root.join(FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    for row in source.lines().filter(|row| !row.starts_with('#')) {
        let Some((path, members)) = row.split_once('\t') else {
            problems.push(format!("invalid operation group: {row}"));
            continue;
        };
        for member in members.split_whitespace() {
            let name = format!("{path}::{member}");
            if !required.remove(&name) {
                problems.push(format!("unknown or repeated operation {name}"));
            }
        }
    }
    problems.extend(
        required
            .into_iter()
            .map(|member| format!("untested operation {member}")),
    );
    Ok(problems)
}
