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
    checks::Checks,
    contract::Modules,
    source::{Sources, verification},
};

const FILE: &str = "docs/design/public-operations.tsv";
pub(super) const WHOLE_ITEM: &str = "-";

type Members = BTreeMap<String, BTreeSet<String>>;

/// The path of each public item with each member that a test must observe.
type Required = BTreeSet<(String, String)>;

pub(super) const fn public(vis: &syn::Visibility) -> bool {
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
        } else if let syn::ImplItem::Const(value) = item
            && public(&value.vis)
            && !verification(&value.attrs)
        {
            entries.insert(value.ident.to_string());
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
    } else if let syn::Item::Struct(shape) = item
        && public(&shape.vis)
        && !verification(&shape.attrs)
    {
        let target = members.entry(shape.ident.to_string()).or_default();
        for field in &shape.fields {
            if public(&field.vis)
                && let Some(name) = &field.ident
            {
                target.insert(name.to_string());
            }
        }
    }
}

/// Syn parses a const parameter name in a type argument list as a type path.
fn forwards_parameter(parameter: &syn::GenericParam, argument: &syn::GenericArgument) -> bool {
    let name = match parameter {
        syn::GenericParam::Lifetime(param) => {
            return matches!(argument, syn::GenericArgument::Lifetime(value) if value == &param.lifetime);
        },
        syn::GenericParam::Type(param) => &param.ident,
        syn::GenericParam::Const(param) => &param.ident,
    };
    matches!(
        argument,
        syn::GenericArgument::Type(syn::Type::Path(value))
            if value.qself.is_none() && value.path.is_ident(name)
    )
}

fn repeats_target(alias: &syn::ItemType, segment: &syn::PathSegment) -> bool {
    let params = &alias.generics.params;
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return params.is_empty() && segment.arguments.is_none();
    };
    params.len() == arguments.args.len()
        && params
            .iter()
            .zip(&arguments.args)
            .all(|(param, arg)| forwards_parameter(param, arg))
}

#[derive(Default)]
struct Library {
    members: Members,
    targets: BTreeMap<String, String>,
    /// The aliases that pass every parameter to the target unchanged.
    renames: BTreeSet<String>,
}

impl Library {
    fn read(sources: &Sources, name: &str, core: Option<&Self>) -> io::Result<Self> {
        let mut library = Self::default();
        sources.visit(name, &mut |item| library.add(item, core))?;
        Ok(library)
    }

    fn add(&mut self, item: &syn::Item, core: Option<&Self>) {
        inspect(item, &mut self.members);
        if let syn::Item::Type(alias) = item {
            if !public(&alias.vis) || verification(&alias.attrs) {
                return;
            }
            if let syn::Type::Path(target) = &*alias.ty
                && let Some(segment) = target.path.segments.last()
            {
                let name = alias.ident.to_string();
                if target.qself.is_none() && repeats_target(alias, segment) {
                    self.renames.insert(name.clone());
                }
                self.targets.insert(name, segment.ident.to_string());
            }
        } else if let (Some(core), syn::Item::Use(import)) = (core, item)
            && let syn::UseTree::Path(path) = &import.tree
            && public(&import.vis)
            && path.ident == "jlreq_core"
            && !verification(&import.attrs)
        {
            self.import(core, &path.tree);
        }
    }

    /// The public type that a public name only repeats.
    fn original(&self, name: &str, exported: &BTreeSet<&str>) -> Option<&str> {
        let target = self.targets.get(name)?.as_str();
        (self.renames.contains(name) && exported.contains(target)).then_some(target)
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
    modules: &Modules,
    checks: &mut Checks,
) -> io::Result<(Required, Vec<String>)> {
    let mut required = Required::new();
    let mut problems = Vec::new();
    let exported = modules.values().flatten().map(String::as_str).collect();
    let core = Library::read(sources, "jlreq_core", None)?;
    let facade = Library::read(sources, "jlreq", Some(&core))?;
    for (package, members) in [("jlreq", facade), ("jlreq_core", core)] {
        members.link_aliases(checks);
        for (module, items) in modules {
            if module.split("::").next() != Some(package) {
                continue;
            }
            for name in items {
                let path = format!("{module}::{name}");
                if let Some(original) = members.original(name, &exported) {
                    problems.push(format!("`{path}` is a second name for `{original}`"));
                }
                if let Some(found) = members.get(name).filter(|found| !found.is_empty()) {
                    for operation in found {
                        required.insert((path.clone(), operation.clone()));
                    }
                } else {
                    required.insert((path, WHOLE_ITEM.to_owned()));
                }
            }
        }
    }
    Ok((required, problems))
}

pub(super) fn check(root: &Path, sources: &Sources, modules: &Modules) -> io::Result<Vec<String>> {
    let mut checks = Checks::read(sources)?;
    let (mut required, mut problems) = operations(sources, modules, &mut checks)?;
    let count = required.len();
    let mut tests = BTreeSet::new();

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

#[cfg(test)]
mod tests {
    use super::Library;

    #[test]
    fn an_alias_that_passes_on_every_parameter_is_a_second_name() {
        let source = "pub struct Row<'a, T, const N: usize>(&'a [T; N]); \
            pub type CopyRow<'a, T, const N: usize> = Row<'a, T, N>; \
            pub type Pair<'a, T> = Row<'a, T, 2>; \
            pub type Nested<'a, T, const N: usize> = Row<'a, Option<T>, N>;";
        let module: syn::File = syn::parse_str(source).expect("a module");
        let mut library = Library::default();
        for item in &module.items {
            library.add(item, None);
        }
        let exported = ["Row", "CopyRow", "Pair", "Nested"];
        assert_eq!(
            exported.map(|name| library.original(name, &exported.into())),
            [None, Some("Row"), None, None]
        );
    }

    #[test]
    fn a_second_name_for_a_public_type_is_refused() {
        let source = "struct Hidden; pub struct Note; pub struct Extent<A>(A); \
            pub type Fragment = Note; pub type Layout = Hidden; pub type Width = Extent<u8>;";
        let module: syn::File = syn::parse_str(source).expect("a module");
        let mut library = Library::default();
        for item in &module.items {
            library.add(item, None);
        }
        let exported = ["Extent", "Fragment", "Layout", "Note", "Width"];
        assert_eq!(
            exported.map(|name| library.original(name, &exported.into())),
            [None, Some("Note"), None, None, None]
        );
    }
}
