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
    checks::Checks,
    source::{Sources, verification},
};

const FILE: &str = "docs/design/public-operations.tsv";
pub(super) const WHOLE_ITEM: &str = "-";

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

#[derive(Default)]
struct Library {
    members: Members,
    targets: BTreeMap<String, String>,
}

impl Library {
    fn read(sources: &Sources, name: &str, core: Option<&Self>) -> io::Result<Self> {
        let mut library = Self::default();
        sources.visit(name, &mut |item| {
            inspect(item, &mut library.members);
            if let syn::Item::Type(alias) = item {
                if !public(&alias.vis) || verification(&alias.attrs) {
                    return;
                }
                if let syn::Type::Path(target) = &*alias.ty {
                    if let Some(segment) = target.path.segments.last() {
                        library
                            .targets
                            .insert(alias.ident.to_string(), segment.ident.to_string());
                    }
                }
            } else if let (Some(core), syn::Item::Use(import)) = (core, item) {
                if let syn::UseTree::Path(path) = &import.tree {
                    if public(&import.vis)
                        && path.ident == "jlreq_core"
                        && !verification(&import.attrs)
                    {
                        library.import(core, &path.tree);
                    }
                }
            }
        })?;
        Ok(library)
    }

    fn import(&mut self, core: &Self, tree: &syn::UseTree) {
        if let syn::UseTree::Group(group) = tree {
            for entry in &group.items {
                self.import(core, entry);
            }
        } else if let syn::UseTree::Name(name) = tree {
            let key = name.ident.to_string();
            if let Some(members) = core.get(&key) {
                self.members.insert(key, members.clone());
            }
        }
    }

    fn link_aliases(&self, checks: &mut Checks) {
        let mut aliases = BTreeMap::<&str, BTreeSet<String>>::new();
        for name in self.targets.keys() {
            if let Some(receiver) = self.receiver(name) {
                let names = aliases.entry(receiver).or_default();
                names.insert(receiver.to_owned());
                names.insert(name.clone());
            }
        }
        for names in aliases.values() {
            checks.aliases(names);
        }
    }

    fn get(&self, name: &str) -> Option<&BTreeSet<String>> {
        self.members.get(self.receiver(name)?)
    }

    fn receiver<'a>(&'a self, name: &'a str) -> Option<&'a str> {
        let mut current = name;
        for _ in 0..=self.targets.len() {
            if let Some(target) = self.targets.get(current) {
                current = target;
            } else {
                return Some(current);
            }
        }
        None
    }
}

fn operations(
    sources: &Sources,
    modules: &[AllowedModule],
    checks: &mut Checks,
) -> io::Result<BTreeSet<(String, String)>> {
    let mut required = BTreeSet::new();
    let core = Library::read(sources, "jlreq_core", None)?;
    let facade = Library::read(sources, "jlreq", Some(&core))?;
    for (package, members) in [("jlreq", facade), ("jlreq_core", core)] {
        members.link_aliases(checks);
        for module in modules {
            if module.path.split("::").next() != Some(package) {
                continue;
            }
            for name in &module.items {
                let path = format!("{}::{name}", module.path);
                if let Some(items) = members.get(name).filter(|items| !items.is_empty()) {
                    for operation in items {
                        required.insert((path.clone(), operation.clone()));
                    }
                } else {
                    required.insert((path, WHOLE_ITEM.to_owned()));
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
    let mut checks = Checks::read(sources)?;
    let mut required = operations(sources, modules, &mut checks)?;
    let count = required.len();
    let mut tests = BTreeSet::new();

    let mut problems = Vec::new();
    let source = match fs::read_to_string(root.join(FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    for row in source.lines().filter(|row| !row.starts_with('#')) {
        let fields: Vec<_> = row.split('\t').collect();
        let &[paths, members, test] = fields.as_slice() else {
            problems.push(format!("invalid operation group: {row}"));
            continue;
        };
        tests.insert(test);
        for path in paths.split_whitespace() {
            for member in members.split_whitespace() {
                let name = label(path, member);
                if !required.remove(&(path.to_owned(), member.to_owned())) {
                    problems.push(format!("unknown or repeated operation {name}"));
                }
                if !checks.observes(test, path, member) {
                    problems.push(format!("no active check for {name} in {test}"));
                }
            }
        }
    }
    problems.extend(
        required
            .into_iter()
            .map(|(path, member)| format!("untested operation {}", label(&path, &member))),
    );
    if problems.is_empty() {
        println!(
            "api: {FILE} links {count} public items and members to {} active Rust tests",
            tests.len()
        );
    }
    Ok(problems)
}

fn label(path: &str, member: &str) -> String {
    if member == WHOLE_ITEM {
        path.to_owned()
    } else {
        format!("{path}::{member}")
    }
}
