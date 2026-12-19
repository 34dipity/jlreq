// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Enforce the one-way module graph inside the dependency-free composition core.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use crate::shared::{self, Gate};

pub(crate) const GATE: Gate = Gate {
    name: "direction",
    purpose: "jlreq-core's private modules depend only on declared earlier pipeline layers",
    reference: "ARCHITECTURE.md",
    run,
};

#[derive(Debug)]
struct Layer {
    name: &'static str,
    may_depend_on: &'static [&'static str],
}

const LAYERS: &[Layer] = &[
    Layer {
        name: "arith",
        may_depend_on: &[],
    },
    Layer {
        name: "axis",
        may_depend_on: &[],
    },
    Layer {
        name: "generated",
        may_depend_on: &[],
    },
    Layer {
        name: "index",
        may_depend_on: &[],
    },
    Layer {
        name: "limits",
        may_depend_on: &[],
    },
    Layer {
        name: "style",
        may_depend_on: &[],
    },
    Layer {
        name: "model",
        may_depend_on: &["axis"],
    },
    Layer {
        name: "spec",
        may_depend_on: &["arith", "axis", "generated", "model", "style"],
    },
    Layer {
        name: "normalize",
        may_depend_on: &["arith", "axis", "model", "spec"],
    },
    Layer {
        name: "construct",
        may_depend_on: &["axis", "model", "spec"],
    },
    Layer {
        name: "paragraph",
        may_depend_on: &["axis", "construct", "index", "model", "spec", "style"],
    },
    Layer {
        name: "layout",
        may_depend_on: &["axis", "generated", "index", "model"],
    },
    Layer {
        name: "region",
        may_depend_on: &["axis", "layout", "limits", "model"],
    },
    Layer {
        name: "trace",
        may_depend_on: &[
            "axis",
            "construct",
            "generated",
            "layout",
            "model",
            "paragraph",
            "style",
        ],
    },
    Layer {
        name: "verify",
        may_depend_on: &[
            "axis",
            "construct",
            "generated",
            "index",
            "layout",
            "model",
            "paragraph",
            "region",
            "style",
        ],
    },
    Layer {
        name: "pipeline",
        may_depend_on: &[
            "arith",
            "axis",
            "construct",
            "generated",
            "index",
            "layout",
            "limits",
            "model",
            "normalize",
            "paragraph",
            "region",
            "spec",
            "style",
            "trace",
            "verify",
        ],
    },
    Layer {
        name: "lib",
        may_depend_on: &[
            "arith",
            "construct",
            "generated",
            "index",
            "layout",
            "limits",
            "model",
            "normalize",
            "paragraph",
            "pipeline",
            "region",
            "spec",
            "style",
            "trace",
            "verify",
        ],
    },
];

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    if let Some(first) = arguments.first() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the direction gate takes no arguments; got `{first}`"),
        ));
    }
    let root = shared::workspace_root()?
        .join("crates")
        .join("jlreq-core")
        .join("src");
    let mut sources = BTreeMap::new();
    for path in shared::rust_sources(&root)? {
        let module = module_of(&path, &root)?;
        let source = fs::read_to_string(&path)?;
        sources
            .entry(module)
            .or_insert_with(String::new)
            .push_str(&shared::code_only(&source));
    }
    let violations = check_graph(&sources);
    println!(
        "direction: examined {files} source module(s) across {layers} declared layer(s)",
        files = sources.len(),
        layers = LAYERS.len(),
    );
    Ok(violations)
}

fn module_of(path: &Path, root: &Path) -> io::Result<String> {
    let relative = path.strip_prefix(root).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is outside {}: {error}", path.display(), root.display()),
        )
    })?;
    let first = relative.components().next().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "a Rust source has no relative name",
        )
    })?;
    let name = first.as_os_str().to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "a Rust source name is not UTF-8",
        )
    })?;
    Ok(name.strip_suffix(".rs").unwrap_or(name).to_owned())
}

fn check_graph(sources: &BTreeMap<String, String>) -> Vec<String> {
    let declared: BTreeSet<&str> = LAYERS.iter().map(|layer| layer.name).collect();
    let mut violations = Vec::new();
    for module in sources.keys() {
        if !declared.contains(module.as_str()) {
            violations.push(format!(
                "jlreq_core::{module} has no row in the module graph; update ARCHITECTURE.md and \
                 xtask/src/direction.rs together"
            ));
        }
    }
    for layer in LAYERS {
        let Some(source) = sources.get(layer.name) else {
            violations.push(format!(
                "the module graph names jlreq_core::{}, but no source module exists",
                layer.name
            ));
            continue;
        };
        if layer.name != "lib" && source.contains("use crate::{") {
            violations.push(format!(
                "jlreq_core::{} uses a crate-root grouped import; private dependencies must name \
                 their source module so this gate can check their direction",
                layer.name
            ));
        }
        for dependency in module_references(source, &declared) {
            if dependency != layer.name && !layer.may_depend_on.contains(&dependency.as_str()) {
                violations.push(format!(
                    "jlreq_core::{from} depends on jlreq_core::{dependency}; its row permits {allowed}",
                    from = layer.name,
                    allowed = if layer.may_depend_on.is_empty() {
                        "no private modules".to_owned()
                    } else {
                        layer.may_depend_on.join(", ")
                    }
                ));
            }
        }
    }
    violations
}

fn module_references(source: &str, declared: &BTreeSet<&str>) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for tail in source.split("crate::").skip(1) {
        let name: String = tail
            .chars()
            .take_while(|character| character.is_ascii_alphanumeric() || *character == '_')
            .collect();
        if declared.contains(name.as_str()) {
            found.insert(name);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{check_graph, module_references};
    use std::collections::{BTreeMap, BTreeSet};

    fn empty_graph() -> BTreeMap<String, String> {
        super::LAYERS
            .iter()
            .map(|layer| (layer.name.to_owned(), String::new()))
            .collect()
    }

    #[test]
    fn core_fixtures_stay_within_the_declared_layers() {
        let violations = super::run(&[]).expect("read the core modules");
        assert!(violations.is_empty(), "{violations:#?}");
    }

    #[test]
    fn every_declared_dependency_is_an_earlier_layer() {
        for (index, layer) in super::LAYERS.iter().enumerate() {
            for dependency in layer.may_depend_on {
                assert!(
                    super::LAYERS
                        .iter()
                        .take(index)
                        .any(|earlier| earlier.name == *dependency),
                    "{} depends on a missing or later layer: {dependency}",
                    layer.name,
                );
            }
        }
    }

    #[test]
    fn a_reverse_reference_is_rejected() {
        let mut sources = empty_graph();
        sources.insert(
            "model".to_owned(),
            "use crate::pipeline::Composer;".to_owned(),
        );
        let found = check_graph(&sources);
        assert!(
            found
                .iter()
                .any(|message| message.contains("model depends on jlreq_core::pipeline")),
            "{found:#?}"
        );
    }

    #[test]
    fn only_declared_module_names_are_collected() {
        let declared = BTreeSet::from(["model", "spec"]);
        assert_eq!(
            module_references(
                "crate::model::Size; crate::Style; crate::spec::is_pair();",
                &declared
            ),
            BTreeSet::from(["model".to_owned(), "spec".to_owned()])
        );
    }
}
