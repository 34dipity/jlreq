// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Cargo library roots and native Rust module source ownership.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::conform::Json;
use crate::{process, syntax};

#[cfg(kani)]
mod kani_laws;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ModuleFile {
    Flat,
    Nested,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FileSelectionError {
    Missing,
    Ambiguous,
}

const fn select_file(exists: (bool, bool)) -> Result<ModuleFile, FileSelectionError> {
    match exists {
        (true, false) => Ok(ModuleFile::Flat),
        (false, true) => Ok(ModuleFile::Nested),
        (false, false) => Err(FileSelectionError::Missing),
        (true, true) => Err(FileSelectionError::Ambiguous),
    }
}

#[derive(Debug)]
pub(super) struct Sources {
    modules: BTreeMap<String, ModuleSource>,
    integration: BTreeMap<String, PathBuf>,
}

impl Sources {
    pub(super) fn read(root: &Path) -> io::Result<Self> {
        let output = process::cargo(
            root,
            &[
                "metadata",
                "--no-deps",
                "--format-version",
                "1",
                "--locked",
                "--offline",
            ]
            .map(OsStr::new),
            &[],
        )?;
        if !output.succeeded() {
            return Err(invalid(format!(
                "API Cargo metadata failed: {}",
                output.stderr_text()?
            )));
        }
        let metadata = Json::parse(output.stdout_text()?)
            .map_err(|error| invalid(format!("invalid API Cargo metadata: {error:?}")))?;
        let roots = library_roots(&metadata, &fs::canonicalize(root)?)?;
        let modules = roots
            .into_iter()
            .map(|(name, path)| ModuleSource::file(&path, true).map(|source| (name, source)))
            .collect::<io::Result<_>>()?;
        Ok(Self {
            modules,
            integration: test_roots(&metadata)?,
        })
    }

    pub(super) fn tests(&self, inspect: &mut impl FnMut(&str, &[syn::Item])) -> io::Result<()> {
        for (name, source) in &self.modules {
            if !name.contains("::") {
                source.tests(&format!("{name}/lib#"), inspect)?;
            }
        }
        for (name, path) in &self.integration {
            ModuleSource::file(path, true)?.tests(&format!("{name}#"), inspect)?;
        }
        Ok(())
    }

    pub(super) fn visit(
        &self,
        library: &str,
        inspect: &mut impl FnMut(&syn::Item),
    ) -> io::Result<()> {
        self.modules
            .get(library)
            .ok_or_else(|| invalid(format!("missing library {library}")))?
            .visit(inspect)
    }

    pub(super) fn module(&mut self, path: &str) -> io::Result<&str> {
        if !self.modules.contains_key(path) {
            let (parent, name) = path
                .rsplit_once("::")
                .ok_or_else(|| invalid(format!("unknown public Rust library `{path}`")))?;
            self.module(parent)?;
            let source = self
                .modules
                .get(parent)
                .ok_or_else(|| invalid("resolved API parent is absent"))?
                .child(name)?;
            self.modules.insert(path.to_owned(), source);
        }
        self.modules
            .get(path)
            .map(|module| module.text.as_str())
            .ok_or_else(|| invalid("resolved API module is absent"))
    }
}

fn test_roots(metadata: &Json) -> io::Result<BTreeMap<String, PathBuf>> {
    let packages = metadata
        .get("packages")
        .and_then(Json::as_array)
        .ok_or_else(|| invalid("missing Cargo packages"))?;
    let mut roots = BTreeMap::new();
    for package in packages {
        let Some(name @ ("jlreq" | "jlreq-core")) = package.get("name").and_then(Json::as_text)
        else {
            continue;
        };
        let targets = package
            .get("targets")
            .and_then(Json::as_array)
            .ok_or_else(|| invalid("missing Cargo targets"))?;
        for target in targets {
            if !target
                .get("kind")
                .and_then(Json::as_array)
                .is_some_and(|kinds| matches!(kinds, [kind] if kind.as_text() == Some("test")))
            {
                continue;
            }
            let test = target
                .get("name")
                .and_then(Json::as_text)
                .ok_or_else(|| invalid("missing test name"))?;
            let path = target
                .get("src_path")
                .and_then(Json::as_text)
                .ok_or_else(|| invalid("missing test source"))?;
            let key = format!("{}/{test}", name.replace('-', "_"));
            if test == "lib" || roots.insert(key, PathBuf::from(path)).is_some() {
                return Err(invalid(format!("ambiguous test target {test}")));
            }
        }
    }
    Ok(roots)
}

fn library_roots(metadata: &Json, root: &Path) -> io::Result<BTreeMap<String, PathBuf>> {
    let workspace = metadata
        .get("workspace_root")
        .and_then(Json::as_text)
        .map(Path::new)
        .ok_or_else(|| invalid("API Cargo metadata has no workspace root"))?;
    if !workspace.is_absolute() || fs::canonicalize(workspace)? != root {
        return Err(invalid(
            "API Cargo workspace differs from the checked source root",
        ));
    }
    let packages = metadata
        .get("packages")
        .and_then(Json::as_array)
        .ok_or_else(|| invalid("API Cargo metadata has no package inventory"))?;
    let members = metadata
        .get("workspace_members")
        .and_then(Json::as_array)
        .ok_or_else(|| invalid("API Cargo metadata has no workspace members"))?;
    let mut roots = BTreeMap::new();
    for (package_name, library_name) in [("jlreq", "jlreq"), ("jlreq-core", "jlreq_core")] {
        let matching: Vec<_> = packages
            .iter()
            .filter(|package| package.get("name").and_then(Json::as_text) == Some(package_name))
            .collect();
        let [package] = matching.as_slice() else {
            return Err(invalid(format!(
                "API requires exactly one Cargo package `{package_name}`"
            )));
        };
        let manifest = workspace
            .join("crates")
            .join(package_name)
            .join("Cargo.toml");
        let id = package
            .get("id")
            .and_then(Json::as_text)
            .ok_or_else(|| invalid("API Cargo package has no identity"))?;
        if package
            .get("manifest_path")
            .and_then(Json::as_text)
            .map(Path::new)
            != Some(manifest.as_path())
            || members
                .iter()
                .filter(|member| member.as_text() == Some(id))
                .count()
                != 1
        {
            return Err(invalid(format!(
                "API package `{package_name}` is not its expected workspace member"
            )));
        }
        roots.insert(
            library_name.to_owned(),
            library_source(package, library_name)?,
        );
    }
    Ok(roots)
}

fn library_source(package: &Json, name: &str) -> io::Result<PathBuf> {
    let targets = package
        .get("targets")
        .and_then(Json::as_array)
        .ok_or_else(|| invalid("API Cargo package has no target inventory"))?;
    let libraries: Vec<_> = targets
        .iter()
        .filter(|target| {
            target.get("kind").and_then(Json::as_array).is_some_and(
                |kinds| matches!(kinds, [kind] if matches!(kind.as_text(), Some("lib" | "rlib"))),
            )
        })
        .collect();
    let [library] = libraries.as_slice() else {
        return Err(invalid(
            "API package must have exactly one supported Rust library target",
        ));
    };
    if library.get("name").and_then(Json::as_text) != Some(name) {
        return Err(invalid(format!(
            "API Cargo library identity differs from `{name}`"
        )));
    }
    let path = PathBuf::from(
        library
            .get("src_path")
            .and_then(Json::as_text)
            .ok_or_else(|| invalid("API Cargo library has no source path"))?,
    );
    if !path.is_absolute() {
        return Err(invalid("API Cargo library source path must be absolute"));
    }
    Ok(path)
}

#[derive(Debug)]
struct ModuleSource {
    text: String,
    directory: PathBuf,
    explicit_directory: PathBuf,
}

impl ModuleSource {
    fn file(path: &Path, direct: bool) -> io::Result<Self> {
        let parent = path
            .parent()
            .ok_or_else(|| invalid("API source has no parent directory"))?;
        let directory = if direct || path.file_name() == Some(OsStr::new("mod.rs")) {
            parent.to_owned()
        } else {
            path.with_extension("")
        };
        let source = fs::read_to_string(path)?;
        let parsed = syntax::parse_file(&source).map_err(io::Error::other)?;
        if module_attributes(&parsed.attrs)?.is_some() {
            return Err(invalid(
                "API source has an unsupported inner path attribute",
            ));
        }
        let source = source.strip_prefix('\u{feff}').unwrap_or(&source);
        let text = match parsed.shebang {
            Some(shebang) => source
                .strip_prefix(&shebang)
                .ok_or_else(|| invalid("native Rust shebang span differs"))?,
            None => source,
        }
        .to_owned();
        Ok(Self {
            text,
            directory,
            explicit_directory: parent.to_owned(),
        })
    }

    fn child(&self, name: &str) -> io::Result<Self> {
        let parsed = syntax::parse_file(&self.text).map_err(io::Error::other)?;
        let declarations: Vec<_> = parsed
            .items
            .iter()
            .filter_map(|item| {
                if let syn::Item::Mod(module) = item {
                    (module.ident == name).then_some(module)
                } else {
                    None
                }
            })
            .collect();
        let [module] = declarations.as_slice() else {
            return Err(invalid(format!(
                "API module `{name}` requires one native module declaration; re-exports are unsupported"
            )));
        };
        if !matches!(module.vis, syn::Visibility::Public(_)) || module.unsafety.is_some() {
            return Err(invalid(format!(
                "API module `{name}` must be a safe public module"
            )));
        }
        self.declared(module)
    }

    fn visit(&self, inspect: &mut impl FnMut(&syn::Item)) -> io::Result<()> {
        let syntax = syntax::parse_file(&self.text).map_err(io::Error::other)?;
        for item in &syntax.items {
            if let syn::Item::Mod(module) = item {
                if !verification(&module.attrs) {
                    self.declared(module)?.visit(inspect)?;
                }
            } else {
                inspect(item);
            }
        }
        Ok(())
    }

    fn tests(&self, prefix: &str, inspect: &mut impl FnMut(&str, &[syn::Item])) -> io::Result<()> {
        let parsed = syntax::parse_file(&self.text).map_err(io::Error::other)?;
        inspect(prefix, &parsed.items);
        for item in &parsed.items {
            if let syn::Item::Mod(module) = item {
                if test_build(&module.attrs) {
                    let attrs = module
                        .attrs
                        .iter()
                        .filter(|attr| !attr.path().is_ident("cfg"));
                    self.resolve(module, module_attributes(attrs)?)?
                        .tests(&format!("{prefix}{}::", module.ident), inspect)?;
                }
            }
        }
        Ok(())
    }

    fn declared(&self, module: &syn::ItemMod) -> io::Result<Self> {
        self.resolve(module, module_attributes(&module.attrs)?)
    }

    fn resolve(&self, module: &syn::ItemMod, explicit: Option<String>) -> io::Result<Self> {
        let name = module.ident.to_string();
        if let Some((brace, _)) = &module.content {
            let range = brace.span.open().byte_range().end..brace.span.close().byte_range().start;
            let text = self
                .text
                .get(range)
                .ok_or_else(|| invalid("native inline module span is outside its source"))?
                .to_owned();
            let directory = explicit.map_or_else(
                || self.directory.join(&name),
                |path| self.explicit_directory.join(path),
            );
            return Ok(Self {
                text,
                explicit_directory: directory.clone(),
                directory,
            });
        }
        if let Some(path) = explicit {
            return Self::file(&self.explicit_directory.join(path), true);
        }
        let flat = self.directory.join(format!("{name}.rs"));
        let nested = self.directory.join(&name).join("mod.rs");
        let path = match select_file((is_file(&flat)?, is_file(&nested)?)) {
            Ok(ModuleFile::Flat) => flat,
            Ok(ModuleFile::Nested) => nested,
            Err(FileSelectionError::Missing) => {
                return Err(invalid(format!("API module `{name}` has no source file")));
            },
            Err(FileSelectionError::Ambiguous) => {
                return Err(invalid(format!(
                    "API module `{name}` has ambiguous source files"
                )));
            },
        };
        Self::file(&path, false)
    }
}

fn verification_condition(condition: &syn::Meta) -> bool {
    if let syn::Meta::Path(name) = condition {
        return ["test", "kani", "jlreq_lean_vectors"]
            .iter()
            .any(|key| name.is_ident(key));
    }
    let syn::Meta::List(group) = condition else {
        return false;
    };
    let Ok(terms) = group.parse_args_with(
        syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
    ) else {
        return false;
    };
    (group.path.is_ident("any") && terms.iter().all(verification_condition))
        || (group.path.is_ident("all") && terms.iter().any(verification_condition))
}

pub(super) fn verification(attributes: &[syn::Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("cfg")
            && attribute
                .parse_args::<syn::Meta>()
                .is_ok_and(|condition| verification_condition(&condition))
    })
}

pub(super) fn test_build(attributes: &[syn::Attribute]) -> bool {
    attributes.iter().all(|attr| {
        let key = attr.path();
        if key.is_ident("cfg") {
            return attr.parse_args::<syn::Meta>().is_ok_and(|meta| {
                if let syn::Meta::NameValue(pair) = meta {
                    pair.path.is_ident("feature") && matches!(pair.value, syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(value), .. }) if value.value() == "system-fonts")
                } else {
                    meta.path().is_ident("test")
                }
            });
        }
        !["ignore", "should_panic", "cfg_attr"].iter().any(|name| key.is_ident(name))
    })
}

fn module_attributes<'a>(
    attributes: impl IntoIterator<Item = &'a syn::Attribute>,
) -> io::Result<Option<String>> {
    let mut path = None;
    for attribute in attributes {
        if attribute.path().is_ident("path") {
            let syn::Meta::NameValue(value) = &attribute.meta else {
                return Err(invalid("API module path must be one string literal"));
            };
            let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(value),
                ..
            }) = &value.value
            else {
                return Err(invalid("API module path must be one string literal"));
            };
            if path.replace(value.value()).is_some() {
                return Err(invalid("API module has duplicate path attributes"));
            }
        } else if ![
            "doc",
            "deprecated",
            "allow",
            "warn",
            "deny",
            "forbid",
            "expect",
            "no_std",
        ]
        .iter()
        .any(|name| attribute.path().is_ident(name))
            && !documentation_feature(attribute)
        {
            return Err(invalid(
                "API module has unsupported conditional or macro attributes",
            ));
        }
    }
    Ok(path)
}

fn documentation_feature(attribute: &syn::Attribute) -> bool {
    if !attribute.path().is_ident("cfg_attr") {
        return false;
    }
    let Ok(arguments) = attribute.parse_args_with(
        syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
    ) else {
        return false;
    };
    let arguments: Vec<_> = arguments.into_iter().collect();
    match arguments.as_slice() {
        [syn::Meta::Path(condition), syn::Meta::List(feature)]
            if condition.is_ident("docsrs") && feature.path.is_ident("feature") =>
        {
            feature
                .parse_args::<syn::Ident>()
                .is_ok_and(|name| name == "doc_cfg")
        },
        _ => false,
    }
}

fn is_file(path: &Path) -> io::Result<bool> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(true),
        Ok(_) => Err(invalid(format!(
            "API module source is not a file: {}",
            path.display()
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

#[cfg(test)]
mod tests {
    use super::{ModuleSource, library_roots, library_source};
    use crate::conform::Json;
    use crate::{process, write};
    use std::ffi::OsStr;
    use std::io;

    fn refusal<T>(result: io::Result<T>, message: &str) -> io::Result<()> {
        let Err(error) = result else {
            return Err(io::Error::other(format!(
                "expected API source refusal: {message}"
            )));
        };
        if !error.to_string().contains(message) {
            return Err(io::Error::other(format!("expected {message}, got {error}")));
        }
        Ok(())
    }

    #[test]
    fn native_inline_spans_preserve_utf8_and_nested_module_ownership() -> io::Result<()> {
        let fixture = write::Scratch::new(
            "api-inline-native",
            &[
                (
                    "Cargo.toml",
                    "[package]\nname='inline-fixture'\nversion='0.1.0'\nedition='2024'\n[lib]\npath='src/entry.rs'\n",
                ),
                (
                    "src/entry.rs",
                    "\u{feff}#!/not/executed\n//! 日本語 { }\npub mod inline {\n//! 内側\npub const VALUE: &str = r###\"｛ } // {\"###;\npub mod leaf;\n}\npub mod ordinary;\n#[path=\"implementation.rs\"] pub mod redirected;\n#[path=\"other\"] pub mod special { pub mod leaf; }\n",
                ),
                ("src/inline/leaf.rs", "pub struct InlineLeaf;"),
                (
                    "src/ordinary.rs",
                    "pub mod leaf; #[path=\"explicit.rs\"] pub mod explicit; pub mod nested { pub mod leaf; } #[path=\"relocated\"] pub mod relocation { pub mod leaf; }",
                ),
                ("src/ordinary/leaf.rs", "pub struct OrdinaryLeaf;"),
                ("src/explicit.rs", "pub struct ExplicitLeaf;"),
                ("src/ordinary/nested/leaf.rs", "pub struct NestedLeaf;"),
                ("src/relocated/leaf.rs", "pub struct RelocatedLeaf;"),
                ("src/implementation.rs", "pub mod leaf;"),
                ("src/leaf/mod.rs", "pub struct RedirectedLeaf;"),
                ("src/other/leaf.rs", "pub struct SpecialLeaf;"),
            ],
        )?;
        let output = process::cargo(fixture.path(), &["check", "--offline"].map(OsStr::new), &[])?;
        if !output.succeeded() {
            return Err(io::Error::other(output.stderr_text()?.to_owned()));
        }
        let root = ModuleSource::file(&fixture.path().join("src/entry.rs"), true)?;
        let inline = root.child("inline")?;
        let ordinary = root.child("ordinary")?;
        for (actual, expected) in [
            (
                inline.text.clone(),
                "\n//! 内側\npub const VALUE: &str = r###\"｛ } // {\"###;\npub mod leaf;\n",
            ),
            (inline.child("leaf")?.text, "pub struct InlineLeaf;"),
            (ordinary.child("leaf")?.text, "pub struct OrdinaryLeaf;"),
            (ordinary.child("explicit")?.text, "pub struct ExplicitLeaf;"),
            (
                ordinary.child("nested")?.child("leaf")?.text,
                "pub struct NestedLeaf;",
            ),
            (
                ordinary.child("relocation")?.child("leaf")?.text,
                "pub struct RelocatedLeaf;",
            ),
            (
                root.child("redirected")?.child("leaf")?.text,
                "pub struct RedirectedLeaf;",
            ),
            (
                root.child("special")?.child("leaf")?.text,
                "pub struct SpecialLeaf;",
            ),
        ] {
            if actual != expected {
                return Err(io::Error::other(format!(
                    "native module source mismatch: {actual:?} != {expected:?}"
                )));
            }
        }
        Ok(())
    }

    #[test]
    fn module_resolution_refuses_ambiguous_conditional_and_reexport_edges() -> io::Result<()> {
        let fixture = write::Scratch::new(
            "api-source-refusals",
            &[
                (
                    "lib.rs",
                    "pub mod ambiguous; pub mod missing; #[cfg(feature=\"choice\")] pub mod conditional {} #[custom] pub mod generated {} pub use other as alias; mod hidden {} #[path=\"a.rs\"] #[path=\"b.rs\"] pub mod duplicate;",
                ),
                ("ambiguous.rs", "pub struct Flat;"),
                ("ambiguous/mod.rs", "pub struct Nested;"),
            ],
        )?;
        let root = ModuleSource::file(&fixture.path().join("lib.rs"), true)?;
        for (name, diagnostic) in [
            ("ambiguous", "ambiguous source files"),
            ("missing", "no source file"),
            ("conditional", "unsupported conditional or macro attributes"),
            ("generated", "unsupported conditional or macro attributes"),
            ("alias", "one native module declaration"),
            ("hidden", "safe public module"),
            ("duplicate", "duplicate path attributes"),
        ] {
            refusal(root.child(name), diagnostic)?;
        }
        Ok(())
    }

    #[test]
    fn cargo_library_target_requires_exact_identity_cardinality_and_absolute_source()
    -> io::Result<()> {
        for (target, diagnostic) in [
            ("[]", "exactly one supported Rust library"),
            (
                r#"[{"kind":["lib"],"name":"wrong","src_path":"/actual.rs"}]"#,
                "identity differs",
            ),
            (
                r#"[{"kind":["lib"],"name":"jlreq","src_path":"actual.rs"}]"#,
                "must be absolute",
            ),
            (
                r#"[{"kind":["lib"],"name":"jlreq","src_path":"/a.rs"},{"kind":["lib"],"name":"jlreq","src_path":"/b.rs"}]"#,
                "exactly one supported Rust library",
            ),
        ] {
            let metadata = Json::parse(&format!("{{\"targets\":{target}}}"))
                .map_err(|error| io::Error::other(format!("{error:?}")))?;
            refusal(library_source(&metadata, "jlreq"), diagnostic)?;
        }
        Ok(())
    }

    fn object<const N: usize>(fields: [(&str, Json); N]) -> Json {
        Json::Object(
            fields
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
        )
    }

    fn package(name: &str, root: &std::path::Path) -> Json {
        object([
            ("name", Json::Text(name.to_owned())),
            ("id", Json::Text(name.to_owned())),
            (
                "manifest_path",
                Json::Text(
                    root.join("crates")
                        .join(name)
                        .join("Cargo.toml")
                        .display()
                        .to_string(),
                ),
            ),
            (
                "targets",
                Json::Array(vec![object([
                    ("kind", Json::Array(vec![Json::Text("lib".to_owned())])),
                    ("name", Json::Text(name.replace('-', "_"))),
                    (
                        "src_path",
                        Json::Text(root.join("actual.rs").display().to_string()),
                    ),
                ])]),
            ),
        ])
    }

    #[test]
    fn cargo_source_ownership_refuses_wrong_workspace_package_and_member_inventory()
    -> io::Result<()> {
        let root = std::fs::canonicalize(crate::shared::workspace_root()?)?;
        let facade = package("jlreq", &root);
        let core = package("jlreq-core", &root);
        let metadata = |packages: Vec<Json>, members: &[&str]| {
            object([
                ("workspace_root", Json::Text(root.display().to_string())),
                ("packages", Json::Array(packages)),
                (
                    "workspace_members",
                    Json::Array(
                        members
                            .iter()
                            .map(|name| Json::Text((*name).to_owned()))
                            .collect(),
                    ),
                ),
            ])
        };
        let good = metadata(vec![facade.clone(), core.clone()], &["jlreq", "jlreq-core"]);
        let roots = library_roots(&good, &root)?;
        for name in ["jlreq", "jlreq_core"] {
            if roots.get(name) != Some(&root.join("actual.rs")) {
                return Err(io::Error::other(format!("wrong native source for {name}")));
            }
        }
        refusal(
            library_roots(&good, &root.join("other")),
            "workspace differs",
        )?;
        for packages in [
            vec![core.clone()],
            vec![facade.clone(), facade.clone(), core.clone()],
        ] {
            refusal(
                library_roots(&metadata(packages, &["jlreq", "jlreq-core"]), &root),
                "exactly one Cargo package",
            )?;
        }
        for members in [vec!["jlreq-core"], vec!["jlreq", "jlreq", "jlreq-core"]] {
            refusal(
                library_roots(
                    &metadata(vec![facade.clone(), core.clone()], &members),
                    &root,
                ),
                "expected workspace member",
            )?;
        }
        refusal(
            library_roots(
                &metadata(
                    vec![package("jlreq", &root.join("wrong")), core],
                    &["jlreq", "jlreq-core"],
                ),
                &root,
            ),
            "expected workspace member",
        )?;
        Ok(())
    }
}
