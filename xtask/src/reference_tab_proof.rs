// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Native source refinement for the independent layout helpers.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::generate::sha256;
use crate::shared::Gate;
use crate::{process, shared, write};

pub(crate) const GATE: Gate = Gate {
    name: "reference-tab-proof",
    purpose: "the explicitly selected source-bound layout-fragment proof scope holds",
    reference: "proofs/reference-tabs/README.md",
    run,
};

const TEMPLATE: &str = include_str!("../../proofs/reference-tabs/ReferenceTabs.lean");
const AUDIT: &str = include_str!("../../proofs/reference-tabs/audit.tsv");
const TRANSLATOR: &str = include_str!("reference_tab_proof.rs");
const WRITER: &str = include_str!("write.rs");
const DEFAULTS: &str = "def production (_ : Language) (_ : Exposure) (_ _ : Int) : Int := 0\ndef intermediates (_ : Exposure) (_ _ : Int) : List Int := []\ndef nativeClamp (value : Int) : Int := value";
const RUBY_DEFAULTS: &str = "def ocamlRubySolid (_ _ : Int) : Bool := false\ndef ocamlRubyWeight (_ : Bool) (_ : Int) : Int := 0\ndef ocamlRubyOuter (_ _ : Bool) : Bool := false\ndef ocamlAnnotation (_ : Mode) (_ : Frame) : AnnotationTransform := .identity\ndef ocamlAttachmentOrder (_ _ : Int) : Int := 0";
const ATTACHMENT_DEFAULT: &str = "def ocamlAttachmentOrder (_ _ : Int) : Int := 0";
const RACKET_RUBY_DEFAULTS: &str = "def racketRubySolid (_ _ : Int) : Bool := false\ndef racketAnnotation (_ : Mode) (_ : Frame) : AnnotationTransform := .identity";
const RACKET_CHARACTER_DEFAULTS: &str = "def racketCharacterOffset (_ : Option Int) (_ : Int) : Int := 0\ndef racketCharacterExposure (_ : Option Nat) (_ : Nat) : Exposure := .unaffected";
const RACKET_ANNOTATION_DEFAULTS: &str = "def racketAnnotationPrecedes (_ : Bool) (_ : Option Nat) (_ : Nat) : Bool := false\ndef racketGrouping (_ : Mode) (_ : GroupingKind) : Bool := false";
const RACKET_PARALLEL_DEFAULTS: &str = "def racketI64 (_ : Int) : Bool := false\ndef racketChecked (_ : Int) : Option Int := none\ndef racketCheckedPlus (_ _ : Int) : Option Int := none\ndef racketCheckedMinus (_ _ : Int) : Option Int := none\ndef racketEnvelope (_ : Option (Int × Int)) (_ : Int) (_ : Nat) : Option (Int × Int) := none\ndef racketOrigin (_ : Int × Int) (_ : Nat) (_ : Bool) : Option Int := none\ndef racketClearance (_ _ : Int × Int) (_ : Nat × Nat) : Option (Int × Int) := none";
const EXPOSURES: [&str; 4] = ["even", "odd", "unaffected", "whole"];
const THEOREMS: [&str; 36] = [
    "ReferenceTabs.active_maximal_padding",
    "ReferenceTabs.active_minimal_remaining",
    "ReferenceTabs.bounded",
    "ReferenceTabs.clamp_bounds",
    "ReferenceTabs.completion",
    "ReferenceTabs.gap_domain",
    "ReferenceTabs.int63_refinement",
    "ReferenceTabs.intermediate_bounds",
    "ReferenceTabs.narrow_conversion",
    "ReferenceTabs.nonnegative",
    "ReferenceTabs.ocaml_annotation",
    "ReferenceTabs.ocaml_attachment_order",
    "ReferenceTabs.ocaml_ruby_outer",
    "ReferenceTabs.ocaml_ruby_slot",
    "ReferenceTabs.ocaml_ruby_solid",
    "ReferenceTabs.ordinary",
    "ReferenceTabs.racket_annotation",
    "ReferenceTabs.racket_annotation_equal",
    "ReferenceTabs.racket_annotation_priority",
    "ReferenceTabs.racket_annotation_zero",
    "ReferenceTabs.racket_attachment_order",
    "ReferenceTabs.racket_character_exposure",
    "ReferenceTabs.racket_character_offset",
    "ReferenceTabs.racket_checked_addition",
    "ReferenceTabs.racket_checked_admission",
    "ReferenceTabs.racket_checked_subtraction",
    "ReferenceTabs.racket_grouping",
    "ReferenceTabs.racket_i64_admission",
    "ReferenceTabs.racket_line_depth",
    "ReferenceTabs.racket_parallel_clearance",
    "ReferenceTabs.racket_parallel_envelope",
    "ReferenceTabs.racket_parallel_origin",
    "ReferenceTabs.racket_ruby_solid",
    "ReferenceTabs.required_domain",
    "ReferenceTabs.unaffected_exact",
    "ReferenceTabs.whole_exact",
];
const DEPTH_DEFAULT: &str = "def racketLineDepth (_ : Nat) (_ : List Nat) : Nat := 0";
const DEPTH_THEOREMS: [&str; 1] = ["ReferenceTabs.racket_line_depth"];

const ANNOTATION_THEOREMS: [&str; 5] = [
    "ReferenceTabs.racket_annotation_equal",
    "ReferenceTabs.racket_annotation_priority",
    "ReferenceTabs.racket_annotation_zero",
    "ReferenceTabs.racket_attachment_order",
    "ReferenceTabs.racket_grouping",
];
const ANNOTATION_CONTROL_COUNT: usize = 3;
const ATTACHMENT_THEOREMS: [&str; 1] = ["ReferenceTabs.ocaml_attachment_order"];
const ATTACHMENT_CONTROL_COUNT: usize = 1;
const PARALLEL_THEOREMS: [&str; 7] = [
    "ReferenceTabs.racket_checked_addition",
    "ReferenceTabs.racket_checked_admission",
    "ReferenceTabs.racket_checked_subtraction",
    "ReferenceTabs.racket_i64_admission",
    "ReferenceTabs.racket_parallel_clearance",
    "ReferenceTabs.racket_parallel_envelope",
    "ReferenceTabs.racket_parallel_origin",
];
const PARALLEL_CONTROL_COUNT: usize = 8;
const REMOVED: [&str; 13] = [
    "OCAMLPARAM",
    "OCAMLLIB",
    "CAMLLIB",
    "DUNE_BUILD_DIR",
    "PLTCOLLECTS",
    "PLTADDONDIR",
    "PLTCOMPILEDROOTS",
    "PLT_ZO_PATH",
    "PLT_COMPILED_FILE_CHECK",
    "LEAN_PATH",
    "LEAN_SRC_PATH",
    "LAKE_PACKAGES_DIR",
    "ELAN_TOOLCHAIN",
];
const OCAML: &str = "engines/ocaml/lib/jidori_tabs.ml";
const OCAML_RUBY: &str = "engines/ocaml/lib/ruby_rules.ml";
const RACKET: &str = "engines/racket/jidori-tabs.rkt";
const RACKET_RUBY: &str = "engines/racket/ruby-rules.rkt";
const RACKET_CHARACTER: &str = "engines/racket/character-tabs.rkt";
const RACKET_ANNOTATION: &str = "engines/racket/annotation-order.rkt";
const RACKET_PARALLEL: &str = "engines/racket/parallel-geometry.rkt";
const RACKET_ARITH: &str = "engines/racket/arith.rkt";
const CMT: &str = "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Jidori_tabs.cmt";
const RACKET_HALF_BRANCHES: usize = 2;

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn command(root: &Path, executable: &str, arguments: &[&str]) -> io::Result<process::Finished> {
    let arguments: Vec<_> = arguments.iter().map(OsStr::new).collect();
    process::verifier(root, OsStr::new(executable), &arguments, &REMOVED)
}

fn checked(root: &Path, executable: &str, arguments: &[&str]) -> io::Result<String> {
    let output = command(root, executable, arguments)?;
    if !output.succeeded() {
        return Err(invalid(format!(
            "{executable} failed ({:?}): {}{}",
            output.code,
            output.stdout_text()?,
            output.stderr_text()?
        )));
    }
    Ok(output.stdout_text()?.to_owned())
}

fn sources(root: &Path, relative: &Path, paths: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let path = relative.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            if !matches!(
                entry.file_name().to_str(),
                Some("compiled" | "bin" | "test")
            ) || relative == Path::new("engines/ocaml")
            {
                sources(root, &path, paths)?;
            }
        } else if kind.is_file()
            && (path.starts_with("spec")
                || path.file_name() == Some(OsStr::new("dune"))
                || matches!(
                    path.extension().and_then(OsStr::to_str),
                    Some("ml" | "mli" | "rkt")
                ))
        {
            paths.push(path);
        }
    }
    Ok(())
}

fn snapshot(root: &Path, destination: &Path) -> io::Result<String> {
    build_identity(root)?;
    let mut paths = Vec::new();
    for directory in ["engines/ocaml", "engines/racket", "spec"] {
        sources(root, Path::new(directory), &mut paths)?;
    }
    paths.extend(
        [
            "dune",
            "dune-project",
            "Justfile",
            ".github/workflows/release-check.yml",
            "engines/ocaml/engine.toml",
            "engines/racket/engine.toml",
            "proofs/reference-tabs/ReferenceTabs.lean",
            "proofs/reference-tabs/audit.tsv",
            "proofs/lean/lean-toolchain",
            "proofs/lean/Audit.lean",
            "xtask/src/reference_tab_proof.rs",
            "xtask/src/process.rs",
            "xtask/src/write.rs",
        ]
        .map(PathBuf::from),
    );
    paths.sort();
    paths.dedup();
    let mut identity = String::new();
    for path in paths {
        let source = fs::read(root.join(&path))?;
        if (path == Path::new("proofs/reference-tabs/ReferenceTabs.lean")
            && source != TEMPLATE.as_bytes())
            || (path == Path::new("proofs/reference-tabs/audit.tsv") && source != AUDIT.as_bytes())
            || (path == Path::new("xtask/src/reference_tab_proof.rs")
                && source != TRANSLATOR.as_bytes())
            || (path == Path::new("xtask/src/write.rs") && source != WRITER.as_bytes())
        {
            return Err(invalid("compiled proof inputs are stale; rebuild xtask"));
        }
        writeln!(&mut identity, "{}\t{}", path.display(), sha256(&source))
            .map_err(io::Error::other)?;
        write::file(&destination.join(path), &source)?;
    }
    Ok(sha256(identity.as_bytes()))
}

fn build_identity(root: &Path) -> io::Result<()> {
    for path in ["dune-workspace", "engines/dune"] {
        match fs::metadata(root.join(path)) {
            Ok(_) => return Err(invalid(format!("unmodelled Dune build override: {path}"))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        }
    }
    let recipes = fs::read_to_string(root.join("Justfile"))?;
    for (name, expected) in [
        (
            "ocaml-build: _target-dir\n",
            "mkdir -p {{ DUNE_BUILD_DIR }}\ndune build engines/ocaml",
        ),
        (
            "build-engine-racket:\n",
            "mkdir -p engines/racket/bin\nraco make engines/racket/main.rkt\nraco exe -o {{ racket_engine }} engines/racket/main.rkt",
        ),
    ] {
        let (_, rest) = recipes
            .split_once(name)
            .ok_or_else(|| invalid("production build recipe absent"))?;
        let block = rest
            .split("\n\n")
            .next()
            .ok_or_else(|| invalid("production build recipe empty"))?;
        if block.lines().map(str::trim).collect::<Vec<_>>().join("\n") != expected {
            return Err(invalid("production compiler entrypoint or flags differ"));
        }
    }
    let mut paths = Vec::new();
    for engine in ["ocaml", "racket"] {
        sources(root, Path::new(&format!("engines/{engine}")), &mut paths)?;
        paths.push(PathBuf::from(format!("engines/{engine}/engine.toml")));
    }
    let paths: Vec<_> = paths
        .iter()
        .map(|path| {
            path.to_str()
                .map(str::to_owned)
                .ok_or_else(|| invalid("non-UTF-8 production source path"))
        })
        .collect::<io::Result<_>>()?;
    let (manifests, problems) =
        crate::engines::discover(&paths, |path| fs::read_to_string(root.join(path)))?;
    if !problems.is_empty() {
        return Err(invalid(problems.join("; ")));
    }
    for (engine, build, executable) in [
        (
            "ocaml",
            "ocaml-build",
            "target/dune/default/engines/ocaml/bin/jlreq_ocaml_engine.exe",
        ),
        (
            "racket",
            "build-engine-racket",
            "engines/racket/bin/jlreq-engine-racket",
        ),
    ] {
        let manifest = manifests
            .iter()
            .find(|manifest| manifest.name == engine)
            .ok_or_else(|| invalid("production manifest absent"))?;
        if manifest.build != build || manifest.executable != executable {
            return Err(invalid("production executable manifest differs"));
        }
    }
    Ok(())
}

fn prepare_ocaml(root: &Path) -> io::Result<()> {
    checked(
        root,
        "dune",
        &[
            "build",
            "--root",
            ".",
            "--build-dir",
            "build",
            "-j",
            "2",
            "engines/ocaml/bin/jlreq_ocaml_engine.exe",
            "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Jidori_tabs.cmt",
            "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Pipeline.cmt",
            "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Num.cmt",
            "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Ruby_rules.cmt",
            "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Model.cmt",
            "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Layout.cmt",
            "engines/ocaml/proto/.jlreq_proto.objs/byte/jlreq_proto__Protocol.cmt",
            "engines/ocaml/bin/.jlreq_ocaml_engine.eobjs/byte/dune__exe__Jlreq_ocaml_engine.cmt",
        ],
    )?;
    for (output, source) in [
        ("frontend.cmi", "engines/ocaml/proof/frontend.mli"),
        ("frontend.cmo", "engines/ocaml/proof/frontend.ml"),
    ] {
        checked(
            root,
            "ocamlc",
            &[
                "-I",
                "+compiler-libs",
                "-w",
                "@a-42-70",
                "-principal",
                "-strict-sequence",
                "-strict-formats",
                "-safe-string",
                "-c",
                "-o",
                output,
                source,
            ],
        )?;
    }
    checked(
        root,
        "ocamlc",
        &[
            "-I",
            "+compiler-libs",
            "ocamlcommon.cma",
            "frontend.cmo",
            "-o",
            "frontend",
        ],
    )?;
    checked(root, "./frontend", &["graph"])?;
    Ok(())
}

fn prepare(root: &Path) -> io::Result<()> {
    prepare_ocaml(root)?;
    checked(
        root,
        "raco",
        &[
            "make",
            "engines/racket/proof/frontend.rkt",
            "engines/racket/proof/parallel-frontend.rkt",
        ],
    )?;
    checked(
        root,
        "racket",
        &["engines/racket/proof/frontend.rkt", "graph"],
    )?;
    prepare_lean(root)
}

#[cfg(test)]
pub(crate) fn reader_project(root: &Path, directory: &Path) -> io::Result<()> {
    for path in ["proofs/lean/lean-toolchain", "proofs/lean/Audit.lean"] {
        write::file(&directory.join(path), &fs::read(root.join(path))?)?;
    }
    prepare_lean(directory)
}

fn prepare_lean(root: &Path) -> io::Result<()> {
    let toolchain = fs::read_to_string(root.join("proofs/lean/lean-toolchain"))?;
    if toolchain.trim() != "leanprover/lean4:v4.34.1" {
        return Err(invalid("expected Lean 4.34.1"));
    }
    write::file(&root.join("lean-toolchain"), toolchain.as_bytes())?;
    write::file(&root.join("lakefile.toml"), b"name = \"reference_tabs\"\nversion = \"0.1.0\"\n[leanOptions]\nautoImplicit = false\nrelaxedAutoImplicit = false\nwarningAsError = true\n[[lean_lib]]\nname = \"ReferenceTabs\"\n")?;
    if !checked(root, "lake", &["env", "lean", "--version"])?.starts_with("Lean (version 4.34.1,") {
        return Err(invalid("the running Lean verifier differs"));
    }
    let audit = fs::read_to_string(root.join("proofs/lean/Audit.lean"))?;
    if audit.matches("\nimport Jlreq\n").count() != 1 {
        return Err(invalid("shared Lean audit import differs"));
    }
    write::file(
        &root.join("Audit.lean"),
        audit
            .replace("\nimport Jlreq\n", "\nimport ReferenceTabs\n")
            .as_bytes(),
    )
}

fn translate(ocaml: &str, racket: &str) -> io::Result<String> {
    let mut definition = String::from("def production : Language → Exposure → Int → Int → Int\n");
    let mut traces = BTreeMap::new();
    let mut clamp = None;
    for (language, report) in [("ocaml", ocaml), ("racket", racket)] {
        let mut branches = BTreeMap::new();
        for row in report.lines() {
            let (kind, expression) = row
                .split_once('\t')
                .ok_or_else(|| invalid("native AST row differs"))?;
            if kind == "clamp" {
                if language != "ocaml"
                    || expression.is_empty()
                    || clamp.replace(expression).is_some()
                {
                    return Err(invalid("native clamp inventory differs"));
                }
            } else if let Some(exposure) = kind.strip_prefix("trace.") {
                if language != "ocaml"
                    || !EXPOSURES.contains(&exposure)
                    || traces.insert(exposure, expression).is_some()
                {
                    return Err(invalid("native intermediate inventory differs"));
                }
            } else if !EXPOSURES.contains(&kind)
                || expression.is_empty()
                || branches.insert(kind, expression).is_some()
            {
                return Err(invalid("native exposure inventory differs"));
            }
        }
        if branches.len() != EXPOSURES.len() {
            return Err(invalid("native exposure inventory incomplete"));
        }
        for (exposure, expression) in branches {
            writeln!(
                &mut definition,
                "  | .{language}, .{exposure}, required, gap => {expression}"
            )
            .map_err(io::Error::other)?;
        }
    }
    if traces.len() != EXPOSURES.len() {
        return Err(invalid("native intermediate inventory incomplete"));
    }
    definition.push_str("\ndef intermediates : Exposure → Int → Int → List Int\n");
    for (exposure, expression) in traces {
        writeln!(
            &mut definition,
            "  | .{exposure}, required, gap => {expression}"
        )
        .map_err(io::Error::other)?;
    }
    let clamp = clamp.ok_or_else(|| invalid("native clamp inventory absent"))?;
    writeln!(
        &mut definition,
        "\ndef nativeClamp (value : Int) : Int := {clamp}"
    )
    .map_err(io::Error::other)?;
    if TEMPLATE.matches(DEFAULTS).count() != 1 {
        return Err(invalid("Lean production insertion point differs"));
    }
    Ok(TEMPLATE.replace(DEFAULTS, &definition))
}

fn native(root: &Path) -> io::Result<String> {
    let ocaml = checked(
        root,
        "./frontend",
        &[
            CMT,
            OCAML,
            "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Pipeline.cmt",
            "engines/ocaml/lib/pipeline.ml",
            "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Num.cmt",
            "engines/ocaml/lib/num.ml",
        ],
    )?;
    let ruby = checked(
        root,
        "./frontend",
        &[
            "ruby",
            "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Ruby_rules.cmt",
            OCAML_RUBY,
            "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Model.cmt",
            "engines/ocaml/lib/model.ml",
            "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Layout.cmt",
            "engines/ocaml/lib/layout.ml",
            "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Pipeline.cmt",
            "engines/ocaml/lib/pipeline.ml",
            "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Spec.cmt",
            "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Style.cmt",
        ],
    )?;
    let racket = checked(
        root,
        "racket",
        &[
            "engines/racket/proof/frontend.rkt",
            RACKET,
            "engines/racket/compose.rkt",
        ],
    )?;
    let racket_ruby = checked(
        root,
        "racket",
        &["engines/racket/proof/frontend.rkt", "ruby", RACKET_RUBY],
    )?;
    let source = translate(&ocaml, &racket)?;
    let character = checked(
        root,
        "racket",
        &[
            "engines/racket/proof/frontend.rkt",
            "character",
            RACKET_CHARACTER,
        ],
    )?;
    let annotation = checked(
        root,
        "racket",
        &[
            "engines/racket/proof/frontend.rkt",
            "annotation-order",
            RACKET_ANNOTATION,
        ],
    )?;
    let parallel = parallel_report(root)?;
    Ok(source
        .replace(RUBY_DEFAULTS, &ruby_definition(&ruby)?)
        .replace(RACKET_RUBY_DEFAULTS, &racket_ruby_definition(&racket_ruby)?)
        .replace(
            RACKET_CHARACTER_DEFAULTS,
            &character_definition(&character)?,
        )
        .replace(
            RACKET_ANNOTATION_DEFAULTS,
            &annotation_order_definition(&annotation)?,
        )
        .replace(DEPTH_DEFAULT, &depth_report(root)?)
        .replace(RACKET_PARALLEL_DEFAULTS, &parallel_definition(&parallel)?))
}

fn parallel_report(root: &Path) -> io::Result<String> {
    checked(
        root,
        "racket",
        &[
            "engines/racket/proof/parallel-frontend.rkt",
            "leaf",
            RACKET_PARALLEL,
        ],
    )
}

fn parallel_definition(report: &str) -> io::Result<String> {
    let mut terms = BTreeMap::new();
    for row in report.lines() {
        let (name, expression) = row
            .split_once('\t')
            .ok_or_else(|| invalid("native parallel geometry row differs"))?;
        if expression.is_empty() || terms.insert(name, expression).is_some() {
            return Err(invalid("native parallel geometry inventory differs"));
        }
    }
    let mut definition = String::new();
    for (key, name, parameters, result) in [
        ("admission", "racketI64", "(value : Int)", "Bool"),
        ("checked", "racketChecked", "(value : Int)", "Option Int"),
        (
            "chk+",
            "racketCheckedPlus",
            "(left right : Int)",
            "Option Int",
        ),
        (
            "chk-",
            "racketCheckedMinus",
            "(left right : Int)",
            "Option Int",
        ),
        (
            "parallel-reading-origin.0",
            "racketOrigin",
            "(body : Int × Int) (reading : Nat) (leading : Bool)",
            "Option Int",
        ),
        (
            "parallel-clearance.0",
            "racketClearance",
            "(unit reading : Int × Int) (allowed : Nat × Nat)",
            "Option (Int × Int)",
        ),
    ] {
        let expression = terms
            .remove(key)
            .ok_or_else(|| invalid("native checked geometry inventory incomplete"))?;
        writeln!(
            &mut definition,
            "def {name} {parameters} : {result} := {expression}"
        )
        .map_err(io::Error::other)?;
    }
    writeln!(
        &mut definition,
        "def racketEnvelope : Option (Int × Int) → Int → Nat → Option (Int × Int)"
    )
    .map_err(io::Error::other)?;
    for (key, previous) in [
        ("parallel-envelope-step.0", "none"),
        ("parallel-envelope-step.1", "some previous"),
    ] {
        let expression = terms
            .remove(key)
            .ok_or_else(|| invalid("native optional envelope inventory incomplete"))?;
        writeln!(&mut definition, "  | {previous}, low, body => {expression}")
            .map_err(io::Error::other)?;
    }
    if !terms.is_empty() || TEMPLATE.matches(RACKET_PARALLEL_DEFAULTS).count() != 1 {
        return Err(invalid(
            "native parallel geometry inventory or proof insertion point differs",
        ));
    }
    Ok(definition)
}

fn annotation_order_definition(report: &str) -> io::Result<String> {
    let mut terms = BTreeMap::new();
    for row in report.lines() {
        let (name, expression) = row
            .split_once('\t')
            .ok_or_else(|| invalid("native annotation decision row differs"))?;
        if expression.is_empty() || terms.insert(name, expression).is_some() {
            return Err(invalid("native annotation decision inventory differs"));
        }
    }
    let mut definitions =
        String::from("def racketAnnotationPrecedes : Bool → Option Nat → Nat → Bool\n");
    for (state, flag) in [("ordinary", "false"), ("tcy", "true")] {
        for (kind, pattern) in [("none", "none"), ("some", "some _previous")] {
            let key = format!("priority.{state}.{kind}");
            let expression = terms
                .remove(key.as_str())
                .ok_or_else(|| invalid("native annotation priority inventory incomplete"))?;
            writeln!(
                &mut definitions,
                "  | {flag}, {pattern}, _candidate => {expression}"
            )
            .map_err(io::Error::other)?;
        }
    }
    writeln!(
        &mut definitions,
        "def racketGrouping : Mode → GroupingKind → Bool"
    )
    .map_err(io::Error::other)?;
    for (mode, constructor) in [("horizontal-tb", "horizontal"), ("vertical-rl", "vertical")] {
        for (kind, variant) in [
            ("ruby", "ruby"),
            ("tate-chu-yoko", "tcy"),
            ("warichu", "warichu"),
            ("formula", "formula"),
            ("emphasis-dots", "emphasis"),
            ("furiwake", "furiwake"),
            ("jidori", "jidori"),
            ("reference-mark", "reference"),
            ("script", "script"),
        ] {
            let key = format!("grouping.{mode}.{kind}");
            let expression = terms
                .remove(key.as_str())
                .ok_or_else(|| invalid("native grouping inventory incomplete"))?;
            if !matches!(expression, "true" | "false") {
                return Err(invalid("native grouping result is not Boolean"));
            }
            writeln!(
                &mut definitions,
                "  | .{constructor}, .{variant} => {expression}"
            )
            .map_err(io::Error::other)?;
        }
    }
    if !terms.is_empty() {
        return Err(invalid("native annotation decision inventory differs"));
    }
    if TEMPLATE.matches(RACKET_ANNOTATION_DEFAULTS).count() != 1 {
        return Err(invalid("annotation proof insertion point differs"));
    }
    Ok(definitions)
}

fn character_definition(report: &str) -> io::Result<String> {
    let mut terms = BTreeMap::new();
    for row in report.lines() {
        let (name, expression) = row
            .split_once('\t')
            .ok_or_else(|| invalid("native character option row differs"))?;
        if expression.is_empty() || terms.insert(name, expression).is_some() {
            return Err(invalid("native character option inventory differs"));
        }
    }
    let mut definitions = String::new();
    for (name, function, domain, result, fallback) in [
        (
            "character-tab-offset",
            "racketCharacterOffset",
            "Int",
            "Int",
            "whole",
        ),
        (
            "character-tab-exposure",
            "racketCharacterExposure",
            "Nat",
            "Exposure",
            "high",
        ),
    ] {
        writeln!(
            &mut definitions,
            "def {function} : Option {domain} → {domain} → {result}"
        )
        .map_err(io::Error::other)?;
        for (kind, pattern) in [("none", "none"), ("some", "some _found")] {
            let key = format!("{name}.{kind}");
            let expression = terms
                .remove(key.as_str())
                .ok_or_else(|| invalid("native character option inventory incomplete"))?;
            writeln!(
                &mut definitions,
                "  | {pattern}, _{fallback} => {expression}"
            )
            .map_err(io::Error::other)?;
        }
    }
    if !terms.is_empty() {
        return Err(invalid("native character option inventory differs"));
    }
    if TEMPLATE.matches(RACKET_CHARACTER_DEFAULTS).count() != 1 {
        return Err(invalid("character proof insertion point differs"));
    }
    Ok(definitions)
}

fn racket_ruby_definition(report: &str) -> io::Result<String> {
    let mut terms = BTreeMap::new();
    for row in report.lines() {
        let (name, expression) = row
            .split_once('\t')
            .ok_or_else(|| invalid("native Racket ruby row differs"))?;
        if expression.is_empty() || terms.insert(name, expression).is_some() {
            return Err(invalid("native Racket ruby inventory differs"));
        }
    }
    let solid = terms
        .remove("solid_boundary")
        .ok_or_else(|| invalid("native Racket solid predicate absent"))?;
    let mut definitions = format!(
        "def racketRubySolid (before after : Int) : Bool := {solid}\ndef racketAnnotation : Mode → Frame → AnnotationTransform\n"
    );
    for (mode, lean_mode) in [("horizontal-tb", "horizontal"), ("vertical-rl", "vertical")] {
        for (frame, lean_frame) in [
            ("full-em", "full"),
            ("half-em", "half"),
            ("proportional", "proportional"),
        ] {
            let key = format!("annotation.{mode}.{frame}");
            let expression = terms
                .remove(key.as_str())
                .ok_or_else(|| invalid("native Racket orientation inventory incomplete"))?;
            writeln!(
                &mut definitions,
                "  | .{lean_mode}, .{lean_frame} => {expression}"
            )
            .map_err(io::Error::other)?;
        }
    }
    if !terms.is_empty() {
        return Err(invalid("native Racket ruby inventory differs"));
    }
    if TEMPLATE.matches(RACKET_RUBY_DEFAULTS).count() != 1 {
        return Err(invalid("Racket ruby proof insertion point differs"));
    }
    Ok(definitions)
}

fn ruby_definition(report: &str) -> io::Result<String> {
    let mut terms = BTreeMap::new();
    for row in report.lines() {
        let (name, expression) = row
            .split_once('\t')
            .ok_or_else(|| invalid("native ruby row differs"))?;
        if !matches!(
            name,
            "solid_boundary"
                | "interior_weight"
                | "outer_fallback"
                | "annotation_transform"
                | "attachment_order"
        ) || expression.is_empty()
            || terms.insert(name, expression).is_some()
        {
            return Err(invalid("native ruby inventory differs"));
        }
    }
    let mut definitions = String::new();
    for (name, function, parameters, result) in [
        (
            "solid_boundary",
            "ocamlRubySolid",
            "(before after : Int)",
            "Bool",
        ),
        (
            "interior_weight",
            "ocamlRubyWeight",
            "(solid : Bool) (weight : Int)",
            "Int",
        ),
        (
            "outer_fallback",
            "ocamlRubyOuter",
            "(solid openSite : Bool)",
            "Bool",
        ),
        (
            "annotation_transform",
            "ocamlAnnotation",
            "(mode : Mode) (frame : Frame)",
            "AnnotationTransform",
        ),
        (
            "attachment_order",
            "ocamlAttachmentOrder",
            "(left right : Int)",
            "Int",
        ),
    ] {
        let expression = terms
            .get(name)
            .ok_or_else(|| invalid("native ruby inventory incomplete"))?;
        writeln!(
            &mut definitions,
            "def {function} {parameters} : {result} := {expression}"
        )
        .map_err(io::Error::other)?;
    }
    if TEMPLATE.matches(RUBY_DEFAULTS).count() != 1 {
        return Err(invalid("ruby proof insertion point differs"));
    }
    Ok(definitions)
}

fn attachment_order_definition(report: &str) -> io::Result<String> {
    let mut rows = report.lines();
    let row = rows
        .next()
        .ok_or_else(|| invalid("native attachment comparator absent"))?;
    let (name, expression) = row
        .split_once('\t')
        .ok_or_else(|| invalid("native attachment comparator row differs"))?;
    if name != "attachment_order" || expression.is_empty() || rows.next().is_some() {
        return Err(invalid("native attachment comparator inventory differs"));
    }
    Ok(format!(
        "def ocamlAttachmentOrder (left right : Int) : Int := {expression}"
    ))
}

fn audit_inventory(report: &str) -> io::Result<()> {
    audit_inventory_for(report, &THEOREMS)
}

fn audit_inventory_for(report: &str, expected: &[&str]) -> io::Result<()> {
    let names: Vec<_> = report
        .lines()
        .map(|line| line.split('\t').next().unwrap_or_default())
        .collect();
    if names != expected {
        return Err(invalid("reference theorem inventory differs"));
    }
    if !report
        .lines()
        .map(|line| line.trim_end_matches('\t'))
        .eq(AUDIT.lines().filter(|line| {
            !line.starts_with('#')
                && line
                    .split_once('\t')
                    .is_some_and(|(name, _)| expected.contains(&name))
        }))
    {
        return Err(invalid(
            "reference theorem types, axioms or witnesses differ",
        ));
    }
    Ok(())
}

fn rebuild(root: &Path) -> io::Result<()> {
    rebuild_ocaml(root)?;
    write::age_compiled_files(&root.join("engines/racket/compiled"))?;
    checked(root, "raco", &["make", "engines/racket/main.rkt"])?;
    Ok(())
}

fn rebuild_ocaml(root: &Path) -> io::Result<()> {
    checked(
        root,
        "dune",
        &[
            "build",
            "--root",
            ".",
            "--build-dir",
            "build",
            "-j",
            "2",
            "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Jidori_tabs.cmt",
            "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Pipeline.cmt",
            "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Ruby_rules.cmt",
            "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Model.cmt",
        ],
    )?;
    Ok(())
}

fn prepare_source_refusal(root: &Path) -> io::Result<()> {
    rebuild_ocaml(root)?;
    write::age_compiled_files(&root.join("engines/racket/compiled"))?;
    let output = command(root, "raco", &["make", "engines/racket/main.rkt"])?;
    if output.succeeded() {
        return Ok(());
    }
    let diagnostics = format!("{}{}", output.stdout_text()?, output.stderr_text()?);
    if output.code == Some(1) && diagnostics.contains("Type Checker:") {
        eprintln!(
            "reference-tab-proof source refusal: typed production compile refusal:\n{diagnostics}"
        );
        return Ok(());
    }
    Err(invalid(format!(
        "raco make failed ({:?}): {diagnostics}",
        output.code
    )))
}

const ORNAMENT_CONTROL: (&str, &str, &str, &str) = (
    "engines/ocaml/lib/pipeline.ml",
    "Layout.attachment_transform = ornament_transform paragraph construct transform;",
    "Layout.attachment_transform = (let _ = ornament_transform paragraph construct transform in transform);",
    "annotation output must carry the actual orientation result",
);

const SOURCE_REFUSALS: [(&str, &str, &str, &str); 64] = [
    (
        "engines/racket/compose.rkt",
        "place para style items first last found origin block-origin body-depth",
        "place para style items first last found origin block-origin (add1 body-depth)",
        "attachment sort must consume its actual placement outputs",
    ),
    (
        "engines/racket/compose.rkt",
        "(define block-extent (chk+ body-depth annotation-room))",
        "(define block-extent body-depth)",
        "line depth must reserve the annotation band exactly once",
    ),
    (
        RACKET_ARITH,
        "(define i64-min -9223372036854775808)",
        "(define i64-min -9223372036854775808)\n(: injected Void)\n(define injected (begin (set! i64-max 0) (void)))",
        "checked arithmetic must retain its closed pure source context",
    ),
    (
        RACKET_ARITH,
        "(provide i64-max",
        "(require racket/list)\n\n(provide i64-max",
        "checked arithmetic must retain its closed pure source context",
    ),
    (
        RACKET_PARALLEL,
        "(if previous\n      (cons (min (car previous) low) (max (cdr previous) high))\n      (cons low high))",
        "(if (cons (chk+ low low) high)\n      (if previous\n          (cons (min (car previous) low) (max (cdr previous) high))\n          (cons low high))\n      (if previous\n          (cons (min (car previous) low) (max (cdr previous) high))\n          (cons low high)))",
        "parallel conditional must use its actual bound condition",
    ),
    (
        "engines/racket/compose.rkt",
        "[(null? rest) (values (reverse lines) (reverse notes))]",
        "[#t (values (reverse lines) (reverse notes))]",
        "sorted attachment completion must test its actual remaining ranges",
    ),
    (
        "engines/racket/compose.rkt",
        "[rest : BreakRanges breaks]",
        "[rest : BreakRanges '()]",
        "sorted attachment walk must consume its actual layout break ranges",
    ),
    (
        "engines/racket/compose.rkt",
        "       (walk (cdr rest)\n             (add1 index)",
        "       (walk rest\n             (add1 index)",
        "sorted attachment recurrence must consume its actual remaining ranges",
    ),
    (
        "engines/racket/compose.rkt",
        "       (walk (cdr rest)\n             (add1 index)\n             (if block-forward? (+ block block-extent) (- block block-extent))\n             (cons one lines)\n             (append (reverse (line-notes items first last found (and short? last-line?)))\n                     notes))",
        "       (begin (walk (cdr rest)\n             (add1 index)\n             (if block-forward? (+ block block-extent) (- block block-extent))\n             (cons one lines)\n             (append (reverse (line-notes items first last found (and short? last-line?)))\n                     notes)) (values lines notes))",
        "layout must return its actual sorted line recurrence",
    ),
    (
        "engines/racket/compose.rkt",
        "(sort marks\n                     (lambda ([before : attached] [after : attached])\n                       (annotation-precedes? #f (attached-construct after) (attached-construct before))))",
        "(let ([ordered (sort marks\n                     (lambda ([before : attached] [after : attached])\n                       (annotation-precedes? #f (attached-construct after) (attached-construct before))))]) marks)",
        "returned attachments must use the actual stable annotation comparator",
    ),
    (
        "engines/racket/compose.rkt",
        "(attached-construct after) (attached-construct before)",
        "(attached-start after) (attached-construct before)",
        "attachment comparator must use actual before and after construct ordinals",
    ),
    (
        "engines/racket/compose.rkt",
        "(sort marks\n",
        "(sort (let ([marks : (Listof attached) '()]) marks)\n",
        "returned attachments must sort the actual shifted annotation list",
    ),
    (
        "engines/racket/compose.rkt",
        "(cons one lines)",
        "(cons (struct-copy line one [attachments '()]) lines)",
        "returned attachment line constructor inventory differs",
    ),
    (
        "engines/racket/compose.rkt",
        "(list->vector built)",
        "(list->vector (ann '() (Listof item)))",
        "grouping consumer must return the actual built group lookup path",
    ),
    (
        "engines/ocaml/lib/pipeline.ml",
        "Layout.attachments = List.stable_sort Ruby_rules.attachment_order attachments;",
        "Layout.attachments = (let _ordered = List.stable_sort Ruby_rules.attachment_order attachments in attachments);",
        "returned attachments must use the actual stable comparator",
    ),
    (
        "engines/ocaml/lib/pipeline.ml",
        "ruby_attachments paragraph positioned ~line_start ~block_origin inlines",
        "ruby_attachments paragraph (List.rev positioned) ~line_start ~block_origin inlines",
        "attachment producers must use actual paragraph, spans, line bounds, and placement arrays",
    ),
    (
        "engines/ocaml/lib/pipeline.ml",
        "let positioned = ruby_spans ~inlines paragraph style ~stacks",
        "let positioned = ruby_spans ~inlines:(Array.copy inlines) paragraph style ~stacks",
        "placed ruby spans must use the actual line coordinates",
    ),
    (
        "engines/ocaml/lib/pipeline.ml",
        "if below_base paragraph mark then i64 overhead +| i64 !block_extent",
        "if not (below_base paragraph mark) then i64 overhead +| i64 !block_extent",
        "attachment displacement must use the actual script side and depth",
    ),
    (
        "engines/ocaml/lib/pipeline.ml",
        "else i64 overhead -| i64 mark.Layout.attachment_size.Model.block in",
        "else i64 overhead +| i64 mark.Layout.attachment_size.Model.block in",
        "attachment displacement must use the actual script side and depth",
    ),
    (
        "engines/ocaml/lib/pipeline.ml",
        "| Vertical_rl -> block_origin -| displacement in",
        "| Vertical_rl -> block_origin +| displacement in",
        "attachment position must follow the actual writing mode",
    ),
    (
        "engines/ocaml/lib/pipeline.ml",
        "{ mark with Layout.attachment_block = Num.clamp_i32 position }",
        "{ mark with Layout.attachment_block = Num.clamp_i32 (Int64.neg position) }",
        "attachment shift must preserve its actual element",
    ),
    (
        OCAML_RUBY,
        "if left.Layout.attachment_construct < right.Layout.attachment_construct then -1",
        "if left.Layout.attachment_inline < right.Layout.attachment_construct then -1",
        "attachment comparator outside native fragment",
    ),
    (
        "engines/racket/ruby.rkt",
        "    (ruby index\n",
        "    (define index : Natural 0)\n    (ruby index\n",
        "annotation ordinal must retain its actual loop counter",
    ),
    (
        "engines/racket/ornament.rkt",
        "    (ornament index\n",
        "    (define index : Natural 0)\n    (ornament index\n",
        "annotation ordinal must retain its actual loop counter",
    ),
    (
        "engines/racket/compose.rkt",
        "(: with-ruby",
        "(: hash-set! (All (K V) (-> (HashTable K V) K V Void)))\n(define (hash-set! table key value)\n  (unless (ruby-mark? value)\n    (hash-update! table key (lambda (previous) value) (lambda () value))))\n(: with-ruby",
        "base boundary map producer inventory differs",
    ),
    (
        "engines/racket/compose.rkt",
        "(grouping-construct? (paragraph-writing-mode para) (construct-kind one))",
        "(grouping-construct? 'vertical-rl (construct-kind one))",
        "grouping admission must guard the actual returned construct",
    ),
    (
        "engines/racket/compose.rkt",
        "(ruby-index one)))\n             (hash-set! marks",
        "(begin (ruby-index one) 0)))\n             (hash-set! marks",
        "annotation priority must guard the actual Ruby mark update",
    ),
    (
        "engines/racket/compose.rkt",
        "(annotation-precedes? (eq? (item-kind found) 'tate-chu-yoko)\n                                            (and previous (ruby-index (ruby-mark-construct previous)))\n                                            (ruby-index one))",
        "(begin (annotation-precedes? (eq? (item-kind found) 'tate-chu-yoko)\n                                            (and previous (ruby-index (ruby-mark-construct previous)))\n                                            (ruby-index one)) #t)",
        "annotation priority must guard the actual Ruby mark update",
    ),
    (
        "engines/racket/compose.rkt",
        "(and previous (ruby-index (ruby-mark-construct previous)))",
        "(begin previous #f)",
        "annotation priority must guard the actual Ruby mark update",
    ),
    (
        "engines/racket/compose.rkt",
        "(: grouping-constructs",
        "(: paragraph-constructs (-> paragraph (Listof construct)))\n(define (paragraph-constructs para) '())\n(: grouping-constructs",
        "native field expression differs",
    ),
    (
        "engines/racket/tabs.rkt",
        "(character-tab-offset offset whole)",
        "(character-tab-offset offset 0)",
        "character helper requires actual producer bindings",
    ),
    (
        "engines/racket/tabs.rkt",
        "(chk+ sum (tab-span-advance one))",
        "(chk+ sum 0)",
        "character whole extent producer differs",
    ),
    (
        "engines/racket/compose.rkt",
        "(character-tab-exposure found high)",
        "(character-tab-exposure #f high)",
        "character helper requires actual producer bindings",
    ),
    (
        "engines/racket/compose.rkt",
        "[(>= offset field-end) #f]",
        "[(>= offset high) #f]",
        "character producer reference absent",
    ),
    (
        "engines/racket/ruby.rkt",
        "(define (plan-distributed one bases readings lead trail style flush?)",
        "(define (plan-distributed one bases readings lead trail style flush?)\n  (: annotation-class (-> annotation Integer))\n  (define (annotation-class value) 27)",
        "ruby reading classes must map the actual annotation accessor over actual readings",
    ),
    (
        "engines/racket/ruby.rkt",
        "(define (plan-distributed one bases readings lead trail style flush?)",
        "(define (plan-distributed one bases readings lead trail style flush?)\n  (: map (-> (-> annotation Integer) (Listof annotation) (Listof Integer)))\n  (define (map projection values) '())",
        "ruby producer standard operator binding differs",
    ),
    (
        "engines/racket/ruby.rkt",
        "(define (plan-distributed one bases readings lead trail style flush?)",
        "(define (plan-distributed one bases source-readings lead trail style flush?)\n  (define readings : (Listof annotation) '())",
        "ruby reading classes must map the actual annotation accessor over actual readings",
    ),
    (
        "engines/racket/ruby.rkt",
        "(define (plan-distributed one bases readings lead trail style flush?)",
        "(define (plan-distributed one source-bases readings lead trail style flush?)\n  (define bases : (Vectorof base) (vector))",
        "ruby base classes must project actual fields from the actual bases parameter",
    ),
    (
        "engines/racket/ruby.rkt",
        "(distribution-weights reading-classes reading-classes flush?)",
        "(let ([reading-classes : (Listof Integer) '(27 27)]) (distribution-weights reading-classes reading-classes flush?))",
        "ruby class producer binding absent or shadowed",
    ),
    (
        "engines/racket/ruby.rkt",
        "(: distribution-weights",
        "(: ormap (-> (-> Integer Boolean) (Listof Integer) Boolean))\n(define (ormap predicate values) #f)\n(: distribution-weights",
        "producer cannot shadow checked standard syntax or operators",
    ),
    (
        "engines/racket/ruby.rkt",
        "(define (plan-distributed one bases readings lead trail style flush?)",
        "(define (plan-distributed one bases readings lead trail style flush?)\n  (: vector-length (-> (Vectorof base) Integer))\n  (define (vector-length values) 0)",
        "ruby producer standard operator binding differs",
    ),
    (
        "engines/racket/ruby.rkt",
        "writing-mode 'text style))",
        "writing-mode 'unit-symbol style))",
        "ruby producer source connection differs: ordinary-class",
    ),
    (
        "engines/racket/ruby.rkt",
        "(or (cluster-frame held) default-frame)",
        "default-frame",
        "ruby producer source connection differs: ordinary-class",
    ),
    (
        "engines/racket/compose.rkt",
        "(hash-ref trailing (item-end found))",
        "(hash-ref trailing (item-start found))",
        "collapsed base class must use its actual start or end",
    ),
    (
        "engines/racket/ruby.rkt",
        "(in-list (cdr leading))",
        "(in-list leading)",
        "ruby weights must protect the actual adjacent class pair",
    ),
    (
        "engines/racket/ruby.rkt",
        "(annotation-size found) (annotation-orientation found) #f)",
        "(annotation-size found) 'identity #f)",
        "annotation attachment must preserve its actual transform",
    ),
    (
        "engines/racket/ornament.rkt",
        "(shaped-pieces (annotation-payload-annotation payload) (paragraph-writing-mode para))",
        "(shaped-pieces (annotation-payload-annotation payload) 'horizontal-tb)",
        "ornament must use the actual parent writing mode",
    ),
    (
        "engines/racket/protocol.rkt",
        "(transform->json (attached-transform one))",
        "(transform->json 'identity)",
        "protocol must serialize the actual annotation transform",
    ),
    (
        RACKET_RUBY,
        "(: ruby-solid-boundary",
        "(define (= before after) #t)\n(: ruby-solid-boundary",
        "closed typed ruby module or domain differs",
    ),
    (
        "engines/racket/model.rkt",
        "(define-type Frame (U 'full-em 'proportional 'half-em))",
        "(define-type Frame (U 'full-em 'proportional 'half-em 'quarter-em))",
        "ruby model constructor domain differs",
    ),
    (
        "engines/racket/model.rkt",
        "         WritingMode\n         Alignment",
        "         (rename-out [WritingMode WritingMode])\n         Alignment",
        "annotation model must directly export its actual type aliases",
    ),
    ORNAMENT_CONTROL,
    (
        "engines/ocaml/lib/pipeline.ml",
        "let frame = Model.cluster_frame text cluster in",
        "let detached = paragraph.Paragraph.text in\nlet frame = Model.cluster_frame detached cluster in",
        "annotation frame text must own the actual output cluster",
    ),
    (
        "engines/ocaml/lib/model.ml",
        "String.sub text.source cluster.first (cluster.last - cluster.first)",
        "String.sub text.source 0 (cluster.last - cluster.first)",
        "ruby raw piece must preserve the actual cluster source interval",
    ),
    (
        OCAML_RUBY,
        "let solid_boundary",
        "let ( = ) _left _right = true\n\nlet solid_boundary",
        "ruby helper inventory differs",
    ),
    (
        "engines/ocaml/lib/pipeline.ml",
        "~role:(Some Model.Text) ~writing_mode:mode",
        "~role:(Some Model.Unit_symbol) ~writing_mode:mode",
        "ruby classifier must use ordinary Text role",
    ),
    (
        "engines/ocaml/lib/pipeline.ml",
        "(ruby_text_class text style mode (index + 1))",
        "(ruby_text_class text style mode index)",
        "ruby solid predicate must classify immediate neighbors",
    ),
    (
        "engines/ocaml/lib/model.ml",
        "Some frame -> frame | None -> text.frame",
        "Some _frame -> text.frame | None -> text.frame",
        "effective frame must prefer the actual cluster override",
    ),
    (
        "engines/ocaml/lib/pipeline.ml",
        "Ruby_rules.interior_weight protected.(index) shares.(index + 1)",
        "Ruby_rules.interior_weight protected.(index + 1) shares.(index + 1)",
        "ruby emitted slot must use its own protected pair index",
    ),
    (
        OCAML,
        "\nlet reservation",
        "\nlet min left _right = left\n\nlet reservation",
        "closed production module differs",
    ),
    (
        RACKET,
        "(max 0 (- required gap))",
        "(let ([max min]) (max 0 (- required gap)))",
        "source expression outside reservation fragment",
    ),
    (
        RACKET,
        "(U 'unaffected 'whole 'half-even 'half-odd)",
        "(U 'unaffected 'whole 'half-even 'half-odd 'unknown)",
        "closed typed production module or domain differs",
    ),
    (
        "engines/ocaml/lib/pipeline.ml",
        "let gap = max 0 (Num.clamp_i32",
        "let gap = min 0 (Num.clamp_i32",
        "caller nonnegative clamp differs",
    ),
    (
        "engines/racket/compose.rkt",
        "(define pad (reservation required gap exposure))",
        "(define pad (let ([alias reservation]) (alias required gap exposure)))",
        "actual reservation call inventory differs",
    ),
];

const MUTATIONS: [(&str, &str, &str, usize, &str, &str); 26] = [
    (
        "engines/racket/compose.rkt",
        "[most : Integer (extent-block (paragraph-size para))]",
        "[most : Integer 0]",
        1,
        "racket_line_depth",
        "unsolved goals",
    ),
    (
        "engines/racket/compose.rkt",
        "(max most\n                (cond",
        "(min most\n                (cond",
        1,
        "racket_line_depth",
        "omega could not prove the goal",
    ),
    (
        RACKET_ARITH,
        "(define i64-max 9223372036854775807)",
        "(define i64-max 9223372036854775806)",
        1,
        "racket_i64_admission",
        "Tactic `rfl` failed",
    ),
    (
        RACKET_ARITH,
        "(define i64-min -9223372036854775808)",
        "(define i64-min -9223372036854775807)",
        1,
        "racket_i64_admission",
        "Tactic `rfl` failed",
    ),
    (
        RACKET_ARITH,
        "(unless (i64? value)",
        "(unless #t",
        1,
        "racket_checked_admission",
        "unsolved goals",
    ),
    (
        RACKET_ARITH,
        "(checked 'chk+ (+ a b))",
        "(checked 'chk+ (- a b))",
        1,
        "racket_checked_addition",
        "unsolved goals",
    ),
    (
        RACKET_ARITH,
        "(checked 'chk- (- a b))",
        "(checked 'chk- (+ a b))",
        1,
        "racket_checked_subtraction",
        "unsolved goals",
    ),
    (
        RACKET_PARALLEL,
        "(chk+ low body)",
        "(chk- low body)",
        1,
        "racket_parallel_envelope",
        "error:",
    ),
    (
        RACKET_PARALLEL,
        "(chk- (chk- (cdr body) (car body)) reading)",
        "(chk- (chk+ (cdr body) (car body)) reading)",
        1,
        "racket_parallel_origin",
        "error:",
    ),
    (
        RACKET_PARALLEL,
        "(max 0 (chk- (chk- (car unit) (car reading)) (car allowed)))",
        "(max 0 (chk- (chk- (car reading) (car unit)) (car allowed)))",
        1,
        "racket_parallel_clearance",
        "error:",
    ),
    (
        RACKET_ANNOTATION,
        "(< candidate previous)",
        "(> candidate previous)",
        1,
        "racket_attachment_order",
        "Tactic `rfl` failed",
    ),
    (
        OCAML_RUBY,
        "if left.Layout.attachment_construct < right.Layout.attachment_construct then -1",
        "if left.Layout.attachment_construct > right.Layout.attachment_construct then -1",
        1,
        "ocaml_attachment_order",
        "Tactic `rfl` failed",
    ),
    (
        RACKET_CHARACTER,
        "(if found found whole)",
        "(if found found 0)",
        1,
        "racket_character_offset",
        "Tactic `rfl` failed",
    ),
    (
        RACKET_CHARACTER,
        "(if (and found (< found high)) 'unaffected 'whole)",
        "(if (and found (< found high)) 'unaffected 'unaffected)",
        1,
        "racket_character_exposure",
        "Tactic `rfl` failed",
    ),
    (
        RACKET_RUBY,
        "(= before 27)",
        "(= before 28)",
        1,
        "racket_ruby_solid",
        "unsolved goals",
    ),
    (
        RACKET_RUBY,
        "      'rotate-clockwise\n",
        "      'identity\n",
        1,
        "racket_annotation",
        "Tactic `rfl` failed",
    ),
    (
        OCAML,
        "2 *",
        "3 *",
        1,
        "completion",
        "omega could not prove",
    ),
    (
        RACKET,
        "(* 2",
        "(* 3",
        RACKET_HALF_BRANCHES,
        "completion",
        "omega could not prove",
    ),
    (
        OCAML,
        "required <= gap",
        "required < gap",
        1,
        "ordinary",
        "omega could not prove",
    ),
    (
        RACKET,
        "(<= required gap)",
        "(< required gap)",
        1,
        "ordinary",
        "omega could not prove",
    ),
    (
        OCAML_RUBY,
        "before = 27",
        "before = 28",
        1,
        "ocaml_ruby_solid",
        "Tactic `rfl` failed",
    ),
    (
        OCAML_RUBY,
        "if protected then 0 else weight",
        "if protected then 1 else weight",
        1,
        "ocaml_ruby_slot",
        "Tactic `rfl` failed",
    ),
    (
        OCAML_RUBY,
        "has_protected_pair && not has_open_site",
        "has_protected_pair || not has_open_site",
        1,
        "ocaml_ruby_outer",
        "Tactic `rfl` failed",
    ),
    (
        OCAML_RUBY,
        "then Layout.Rotate_clockwise",
        "then Layout.Identity",
        1,
        "ocaml_annotation",
        "Tactic `rfl` failed",
    ),
    (
        RACKET_ANNOTATION,
        "(< candidate previous)",
        "(<= candidate previous)",
        1,
        "racket_annotation_priority",
        "Tactic `rfl` failed",
    ),
    (
        RACKET_ANNOTATION,
        "(eq? writing-mode 'vertical-rl)",
        "(eq? writing-mode 'horizontal-tb)",
        1,
        "racket_grouping",
        "Tactic `rfl` failed",
    ),
];

fn source_refusals(root: &Path) -> io::Result<()> {
    eprintln!(
        "reference-tab-proof source refusals: starting {} source controls",
        SOURCE_REFUSALS.len()
    );
    let helper = root.join(OCAML);
    let helper_source = fs::read_to_string(&helper)?;
    write::file(&helper, format!("{helper_source}\n").as_bytes())?;
    let stale = match native(root) {
        Ok(_) => return Err(invalid("changed source did not invalidate its CMT")),
        Err(error) => error,
    };
    if !stale.to_string().contains("CMT source digest differs") {
        return Err(stale);
    }
    write::file(&helper, helper_source.as_bytes())?;
    for (control, index) in SOURCE_REFUSALS.iter().zip(1..=SOURCE_REFUSALS.len()) {
        let (path, before, after, expected) = *control;
        eprintln!(
            "reference-tab-proof source refusal {}/{}: path={} expected={}",
            index,
            SOURCE_REFUSALS.len(),
            path,
            expected
        );
        let path = root.join(path);
        let original = fs::read_to_string(&path)?;
        if !original.contains(before) {
            return Err(invalid("source refusal input absent"));
        }
        write::file(&path, original.replacen(before, after, 1).as_bytes())?;
        prepare_source_refusal(root)?;
        let rejected = match native(root) {
            Ok(_) => return Err(invalid("unsupported native source was admitted")),
            Err(error) => error,
        };
        if !rejected.to_string().contains(expected) {
            return Err(invalid(format!(
                "native source refusal did not report {expected}: {rejected}"
            )));
        }
        write::file(&path, original.as_bytes())?;
        rebuild(root)?;
        eprintln!(
            "reference-tab-proof source refusal {}/{}: restored",
            index,
            SOURCE_REFUSALS.len()
        );
    }
    eprintln!("reference-tab-proof source refusals: complete");
    Ok(())
}

fn theorem_failure(source: &str, diagnostics: &str, theorem: &str) -> bool {
    let opening = format!("theorem {theorem} ");
    source
        .lines()
        .zip(1..)
        .skip_while(|(line, _)| !line.starts_with(&opening))
        .take_while(|(line, _)| !line.is_empty())
        .any(|(_, number)| {
            diagnostics
                .lines()
                .any(|line| line.starts_with(&format!("ReferenceTabs.lean:{number}:")))
        })
}

fn negative_controls(root: &Path, admitted: &str) -> io::Result<()> {
    eprintln!(
        "reference-tab-proof negative controls: starting {} mutations",
        MUTATIONS.len()
    );
    for (control, index) in MUTATIONS.iter().zip(1..=MUTATIONS.len()) {
        let (path, before, after, occurrences, theorem, diagnostic) = *control;
        eprintln!(
            "reference-tab-proof negative control {}/{}: path={} theorem={}",
            index,
            MUTATIONS.len(),
            path,
            theorem
        );
        let path = root.join(path);
        let original = fs::read_to_string(&path)?;
        if original.matches(before).count() != occurrences {
            return Err(invalid("negative-control source is absent or ambiguous"));
        }
        write::file(&path, original.replace(before, after).as_bytes())?;
        rebuild(root)?;
        let broken = native(root)?;
        if broken == admitted {
            return Err(invalid("negative control did not change the native AST"));
        }
        write::file(&root.join("ReferenceTabs.lean"), broken.as_bytes())?;
        let output = command(root, "lake", &["env", "lean", "ReferenceTabs.lean"])?;
        if output.code != Some(1)
            || !output.stderr.is_empty()
            || !output.stdout_text()?.contains(diagnostic)
            || !theorem_failure(&broken, output.stdout_text()?, theorem)
        {
            return Err(invalid(format!(
                "broken source did not fail its {theorem} theorem: {}{}",
                output.stdout_text()?,
                output.stderr_text()?
            )));
        }
        write::file(&path, original.as_bytes())?;
        rebuild(root)?;
        let restored = native(root)?;
        if restored != admitted {
            return Err(invalid("restored native AST differs"));
        }
        prove(root, &restored)?;
        eprintln!(
            "reference-tab-proof negative control {}/{}: restored and reproved",
            index,
            MUTATIONS.len()
        );
    }
    eprintln!("reference-tab-proof negative controls: complete");
    Ok(())
}

fn prove(root: &Path, source: &str) -> io::Result<()> {
    prove_inventory(root, source, &THEOREMS)
}

fn prove_inventory(root: &Path, source: &str, expected: &[&str]) -> io::Result<()> {
    write::file(&root.join("ReferenceTabs.lean"), source.as_bytes())?;
    checked(root, "lake", &["build", "ReferenceTabs"])?;
    checked(root, "lake", &["env", "leanchecker", "ReferenceTabs"])?;
    let audit = checked(
        root,
        "lake",
        &["env", "lean", "--run", "Audit.lean", "ReferenceTabs"],
    )?;
    let assessment = if expected == THEOREMS {
        audit_inventory(&audit)
    } else {
        audit_inventory_for(&audit, expected)
    };
    assessment.map_err(|error| invalid(format!("{error}\n{audit}")))
}

fn annotation_leaf_source(root: &Path) -> io::Result<String> {
    let report = checked(
        root,
        "racket",
        &[
            "engines/racket/proof/frontend.rkt",
            "annotation-order-leaf",
            RACKET_ANNOTATION,
        ],
    )?;
    let (fragment, _) = TEMPLATE
        .split_once("\ntheorem ocaml_ruby_solid ")
        .ok_or_else(|| invalid("annotation leaf template boundary differs"))?;
    Ok(format!(
        "{}\n\nend ReferenceTabs\n",
        fragment.replace(
            RACKET_ANNOTATION_DEFAULTS,
            &annotation_order_definition(&report)?
        )
    ))
}

fn attachment_leaf_source(root: &Path) -> io::Result<String> {
    let report = checked(
        root,
        "./frontend",
        &[
            "attachment-order",
            "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Ruby_rules.cmt",
            OCAML_RUBY,
            "build/default/engines/ocaml/lib/.jlreq.objs/byte/jlreq__Layout.cmt",
            "engines/ocaml/lib/layout.ml",
        ],
    )?;
    let (prelude, _) = TEMPLATE
        .split_once("\ntheorem racket_annotation_priority ")
        .ok_or_else(|| invalid("attachment leaf prelude boundary differs"))?;
    let (_, statement) = TEMPLATE
        .split_once("\ntheorem ocaml_attachment_order ")
        .ok_or_else(|| invalid("attachment leaf statement boundary differs"))?;
    let (statement, _) = statement
        .split_once("\ndef remaining ")
        .ok_or_else(|| invalid("attachment leaf statement ending differs"))?;
    Ok(format!(
        "{}\n\ntheorem ocaml_attachment_order {}\n\nend ReferenceTabs\n",
        prelude.replace(ATTACHMENT_DEFAULT, &attachment_order_definition(&report)?),
        statement
    ))
}

fn depth_definition(report: &str) -> io::Result<String> {
    let (parameter, operator, initial) = match report {
        "depth\tparagraph\tmax\n" => ("em", "max", "em"),
        "depth\tparagraph\tmin\n" => ("em", "min", "em"),
        "depth\tzero\tmax\n" => ("_em", "max", "0"),
        "depth\tzero\tmin\n" => ("_em", "min", "0"),
        _ => {
            return Err(invalid(
                "line depth requires one resolved seed and operator",
            ));
        },
    };
    Ok(format!(
        "def racketLineDepth ({parameter} : Nat) (cells : List Nat) : Nat := cells.foldl {operator} {initial}"
    ))
}

fn depth_report(root: &Path) -> io::Result<String> {
    let report = checked(
        root,
        "racket",
        &["engines/racket/proof/frontend.rkt", "line-depth"],
    )?;
    if TEMPLATE.matches(DEPTH_DEFAULT).count() != 1 {
        return Err(invalid("line depth template boundary differs"));
    }
    depth_definition(&report)
}

fn depth_leaf_source(root: &Path) -> io::Result<String> {
    let (_, fragment) = TEMPLATE
        .split_once(DEPTH_DEFAULT)
        .ok_or_else(|| invalid("line depth leaf prelude differs"))?;
    let (fragment, _) = fragment
        .split_once("\ntheorem ocaml_attachment_order ")
        .ok_or_else(|| invalid("line depth leaf ending differs"))?;
    Ok(format!(
        "import Std.Tactic\n\nnamespace ReferenceTabs\n\n{}{fragment}\nend ReferenceTabs\n",
        depth_report(root)?
    ))
}

fn parallel_leaf_source(root: &Path) -> io::Result<String> {
    let report = parallel_report(root)?;
    let (_, fragment) = TEMPLATE
        .split_once("\nabbrev signed64 ")
        .ok_or_else(|| invalid("parallel leaf template boundary differs"))?;
    Ok(format!(
        "import Std.Tactic\n\nnamespace ReferenceTabs\n\nabbrev signed64 {}",
        fragment.replace(RACKET_PARALLEL_DEFAULTS, &parallel_definition(&report)?)
    ))
}

struct LeafProof {
    scope: &'static str,
    expected: &'static [&'static str],
    control_count: usize,
    render: fn(&Path) -> io::Result<String>,
    compile: bool,
}

fn leaf(proof: &LeafProof) -> io::Result<()> {
    let LeafProof {
        scope,
        expected,
        control_count,
        render,
        compile,
    } = *proof;
    let root = shared::workspace_root()?;
    let scratch = write::Scratch::empty(&format!("reference-{scope}-leaf"))?;
    let digest = snapshot(&root, scratch.path())?;
    if compile {
        prepare(scratch.path())?;
    } else {
        prepare_lean(scratch.path())?;
    }
    let source = render(scratch.path())?;
    prove_inventory(scratch.path(), &source, expected)?;
    let controls = leaf_controls(scratch.path(), &source, proof)?;
    if controls != control_count {
        return Err(invalid("leaf control inventory differs"));
    }
    let current = write::Scratch::empty(&format!("reference-{scope}-leaf-current"))?;
    if snapshot(&root, current.path())? != digest {
        return Err(invalid("leaf inputs changed during proof"));
    }
    println!(
        "reference-tab-proof {scope} leaf: {} kernel-checked leaf obligations only, {controls} actual-source controls and restored proofs; no caller claim; source sha256 {digest}",
        expected.len(),
    );
    Ok(())
}

fn leaf_controls(root: &Path, admitted: &str, proof: &LeafProof) -> io::Result<usize> {
    let LeafProof {
        scope,
        expected,
        render,
        compile,
        ..
    } = *proof;
    let mut controls = 0_usize;
    for (path, before, after, occurrences, theorem, diagnostic) in MUTATIONS {
        if !expected.contains(&format!("ReferenceTabs.{theorem}").as_str()) {
            continue;
        }
        let path = root.join(path);
        let original = fs::read_to_string(&path)?;
        if original.matches(before).count() != occurrences {
            return Err(invalid("leaf control source is absent or ambiguous"));
        }
        write::file(&path, original.replace(before, after).as_bytes())?;
        if compile {
            rebuild(root)?;
        }
        let broken = render(root)?;
        if broken == admitted {
            return Err(invalid("leaf control did not change the native AST"));
        }
        write::file(&root.join("ReferenceTabs.lean"), broken.as_bytes())?;
        let output = command(root, "lake", &["env", "lean", "ReferenceTabs.lean"])?;
        let detection = if output.code == Some(1)
            && output.stderr.is_empty()
            && output.stdout_text()?.contains(diagnostic)
            && theorem_failure(&broken, output.stdout_text()?, theorem)
        {
            Ok(())
        } else {
            Err(invalid(format!(
                "{scope} leaf control did not fail its {theorem} theorem: {}{}",
                output.stdout_text()?,
                output.stderr_text()?
            )))
        };
        write::file(&path, original.as_bytes())?;
        if compile {
            rebuild(root)?;
        }
        detection?;
        let restored = render(root)?;
        if restored != admitted {
            return Err(invalid("restored leaf AST differs"));
        }
        prove_inventory(root, &restored, expected)?;
        controls = controls
            .checked_add(1)
            .ok_or_else(|| invalid("leaf control count overflow"))?;
    }
    Ok(controls)
}

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    if arguments == ["--line-depth-leaf"] {
        leaf(&LeafProof {
            scope: "line-depth",
            expected: &DEPTH_THEOREMS,
            control_count: 2,
            render: depth_leaf_source,
            compile: false,
        })?;
        return Ok(Vec::new());
    }
    if arguments == ["--parallel-leaf"] {
        leaf(&LeafProof {
            scope: "parallel",
            expected: &PARALLEL_THEOREMS,
            control_count: PARALLEL_CONTROL_COUNT,
            render: parallel_leaf_source,
            compile: false,
        })?;
        return Ok(Vec::new());
    }
    if arguments == ["--annotation-leaf"] {
        leaf(&LeafProof {
            scope: "annotation",
            expected: &ANNOTATION_THEOREMS,
            control_count: ANNOTATION_CONTROL_COUNT,
            render: annotation_leaf_source,
            compile: false,
        })?;
        return Ok(Vec::new());
    }
    if arguments == ["--attachment-leaf"] {
        leaf(&LeafProof {
            scope: "attachment",
            expected: &ATTACHMENT_THEOREMS,
            control_count: ATTACHMENT_CONTROL_COUNT,
            render: attachment_leaf_source,
            compile: true,
        })?;
        return Ok(Vec::new());
    }
    if !arguments.is_empty() {
        return Err(invalid(
            "reference-tab-proof accepts no arguments, --annotation-leaf, --attachment-leaf, --line-depth-leaf, or --parallel-leaf",
        ));
    }
    let source_refusal_count = SOURCE_REFUSALS
        .len()
        .checked_add(1)
        .ok_or_else(|| invalid("native source refusal inventory overflow"))?;
    let root = shared::workspace_root()?;
    let scratch = write::Scratch::empty("reference-tabs")?;
    let digest = snapshot(&root, scratch.path())?;
    prepare(scratch.path())?;
    source_refusals(scratch.path())?;
    let source = native(scratch.path())?;
    prove(scratch.path(), &source)?;
    negative_controls(scratch.path(), &source)?;
    let current = write::Scratch::empty("reference-tabs-current")?;
    if snapshot(&root, current.path())? != digest {
        return Err(invalid(
            "production or verifier sources changed during proof",
        ));
    }
    println!(
        "reference-tab-proof: {} kernel-checked theorems, {} native source refusals, {} actual-source negative controls and restored proofs; source sha256 {digest}",
        THEOREMS.len(),
        source_refusal_count,
        MUTATIONS.len()
    );
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::fs;

    use super::{
        ANNOTATION_THEOREMS, AUDIT, EXPOSURES, THEOREMS, annotation_order_definition,
        attachment_order_definition, audit_inventory, build_identity, character_definition,
        parallel_definition, racket_ruby_definition, ruby_definition, run, theorem_failure,
        translate,
    };
    use crate::{shared, write};

    type ReaderChange = (
        &'static str,
        &'static str,
        &'static str,
        Option<&'static str>,
    );

    fn ocaml_delivery_changes() -> [ReaderChange; 12] {
        let protocol = "engines/ocaml/proto/protocol.ml";
        let main = "engines/ocaml/bin/jlreq_ocaml_engine.ml";
        [
            (protocol, "input is not UTF-8", "bad text", None),
            (
                protocol,
                "input exceeds the 200000 message limit",
                "over quota",
                None,
            ),
            (
                protocol,
                "not (Utf8.is_valid line)",
                "Utf8.is_valid line",
                None,
            ),
            (
                protocol,
                "then fail \"line %d: input is not UTF-8\" number",
                "then fail \"line %d: input is not UTF-8\" 0",
                None,
            ),
            (
                protocol,
                "~number value) with Invalid message -> fail \"line %d: %s\" number message",
                "~number value) with Invalid message -> fail \"line %d: %s\" 0 message",
                None,
            ),
            (
                protocol,
                "fun message -> raise (Invalid message)",
                "fun message -> raise (Invalid (message ^ \"!\"))",
                None,
            ),
            (
                main,
                "Protocol.Invalid message -> die message",
                "Protocol.Invalid message -> die (message ^ \"!\")",
                None,
            ),
            (
                main,
                "Json.Invalid message -> die message",
                "Json.Invalid message -> die (message ^ \"!\")",
                None,
            ),
            (main, "prerr_endline", "print_endline", None),
            (main, "exit 2", "exit 3", None),
            (main, "print_char '\\n'", "print_char '\\t'", None),
            (main, "consumed (remaining - 1)", "consumed remaining", None),
        ]
    }

    fn ocaml_reader_changes() -> [ReaderChange; 9] {
        let protocol = "engines/ocaml/proto/protocol.ml";
        let main = "engines/ocaml/bin/jlreq_ocaml_engine.ml";
        [
            (
                "engines/ocaml/proto/json.ml",
                "character = '\\t'",
                "character = '\\012'",
                Some("all-bytes\t32\t12\t10\t13\n"),
            ),
            (
                protocol,
                "String.for_all Json.is_space line",
                "String.exists Json.is_space line",
                None,
            ),
            (
                "engines/ocaml/lib/utf8.ml",
                "let is_valid (text : string) : bool =",
                "let is_valid (text : string) : bool =\n  let text = String.sub text 0 0 in",
                None,
            ),
            (protocol, "Utf8.is_valid line", "Utf8.is_valid \"\"", None),
            (
                protocol,
                "String.for_all Json.is_space line",
                "String.for_all Json.is_space \"\"",
                None,
            ),
            (
                protocol,
                "request_of_json ~number value",
                "request_of_json ~number:1 value",
                None,
            ),
            (
                protocol,
                "Json.parse ~number line",
                "Json.parse ~number \"{}\"",
                None,
            ),
            (
                main,
                "~at_limit:(remaining = 0) line",
                "~at_limit:(remaining = 0) (line ^ \"x\")",
                None,
            ),
            (
                main,
                "try serve () with",
                "try (if false then serve ()) with",
                None,
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn the_typed_reader_tests_the_line_consumed_by_the_ocaml_entry_point() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-line-reader").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = || {
            super::checked(project,"dune",&["build","--root",".","--build-dir","build","-j","2",
                "engines/ocaml/bin/.jlreq_ocaml_engine.eobjs/byte/dune__exe__Jlreq_ocaml_engine.cmt",
                "engines/ocaml/proto/.jlreq_proto.objs/byte/jlreq_proto__Protocol.cmt",
                "engines/ocaml/proto/.jlreq_proto.objs/byte/jlreq_proto__Json.cmt",
                "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Utf8.cmt",
            ]).expect("all reader dependencies compile");
            super::checked(project, "./frontend", &["reader"])
        };
        let native = extract().expect("resolved byte predicate");
        assert_eq!(native, "all-bytes\t32\t9\t10\t13\n");
        let reader = crate::reader_proof::Reader::Ocaml;
        reader
            .check(project, &native, crate::reader_proof::Outcome::Accepted)
            .expect("prove production");
        for (path, before, after, expected) in ocaml_delivery_changes()
            .into_iter()
            .chain(ocaml_reader_changes())
        {
            let file = project.join(path);
            let original = fs::read_to_string(&file).expect("native source");
            assert_eq!(original.matches(before).count(), 1, "{before}");
            write::file(&file, original.replace(before, after).as_bytes()).expect("changed reader");
            match expected {
                Some(output) => {
                    let changed = extract().expect("mutated predicate");
                    assert_eq!(changed, output);
                    reader
                        .check(
                            project,
                            &changed,
                            crate::reader_proof::Outcome::Counterexample,
                        )
                        .expect("reject changed alphabet");
                },
                None => assert!(
                    extract()
                        .expect_err("unverified call")
                        .to_string()
                        .contains("Failure(\"reader:"),
                    "{after}"
                ),
            }
            write::file(&file, original.as_bytes()).expect("restore");
        }
        let restored = extract().expect("restored predicate");
        assert_eq!(restored, native);
        reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("reprove restored source");
    }

    fn racket_delivery_changes() -> [ReaderChange; 7] {
        let json = "engines/racket/json.rkt";
        let protocol = "engines/racket/protocol.rkt";
        let main = "engines/racket/main.rkt";
        [
            (
                protocol,
                "(write-char #\\newline out)",
                "(write-char #\\return out)",
                None,
            ),
            (
                protocol,
                "(write-json envelope out)",
                "(write-json envelope (current-output-port))",
                None,
            ),
            (
                protocol,
                "(write-char #\\newline out)",
                "(write-char #\\newline (current-output-port))",
                None,
            ),
            (
                protocol,
                "(apply format template arguments)",
                "(apply format (string-append template \"!\") arguments)",
                None,
            ),
            (
                json,
                "(apply format template arguments)",
                "(apply format (string-append template \"!\") arguments)",
                None,
            ),
            (
                main,
                "(eprintf \"jlreq: ~a\\n\" message)",
                "(printf \"jlreq: ~a\\n\" message)",
                None,
            ),
            (main, "(exit 2)", "(exit 0)", None),
        ]
    }

    fn racket_reader_changes() -> [ReaderChange; 8] {
        let json = "engines/racket/json.rkt";
        let protocol = "engines/racket/protocol.rkt";
        let main = "engines/racket/main.rkt";
        [
            (
                json,
                "char=? character #\\tab",
                "char=? character #\\page",
                Some("skip-chars\t32\t12\t10\t13\n"),
            ),
            (
                json,
                "skip-whitespace text 0",
                "skip-whitespace text 1",
                None,
            ),
            (
                json,
                "whitespace? (string-ref text at)",
                "whitespace? (string-ref text 0)",
                None,
            ),
            (protocol, "json-blank? line", "json-blank? \"\"", None),
            (
                protocol,
                "parse-json line number",
                "parse-json \"{}\" number",
                None,
            ),
            (
                main,
                "bytes->string/utf-8 line #f",
                "bytes->string/utf-8 line #\\?",
                None,
            ),
            (
                main,
                "(line->request (decode-line line number)",
                "(line->request (decode-line #\"\" number)",
                None,
            ),
            (main, "    (serve))", "    (when #f (serve)))", None),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn the_expanded_reader_consumes_only_the_leading_whitespace_of_the_decoded_line() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-line-reader").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = || super::checked(project, "racket", &[frontend]);
        let native = extract().expect("expanded character predicate");
        assert_eq!(native, "skip-chars\t32\t9\t10\t13\n");
        let reader = crate::reader_proof::Reader::Racket;
        reader
            .check(project, &native, crate::reader_proof::Outcome::Accepted)
            .expect("prove production");
        for (path, before, after, expected) in racket_delivery_changes()
            .into_iter()
            .chain(racket_reader_changes())
        {
            let file = project.join(path);
            let original = fs::read_to_string(&file).expect("native source");
            assert_eq!(original.matches(before).count(), 1, "{before}");
            write::file(&file, original.replace(before, after).as_bytes()).expect("changed reader");
            match expected {
                Some(output) => {
                    let changed = extract().expect("mutated predicate");
                    assert_eq!(changed, output);
                    reader
                        .check(
                            project,
                            &changed,
                            crate::reader_proof::Outcome::Counterexample,
                        )
                        .expect("reject changed alphabet");
                },
                None => assert!(
                    extract()
                        .expect_err("unverified call")
                        .to_string()
                        .contains("reference-tab-proof: reader expression differs"),
                    "{after}"
                ),
            }
            write::file(&file, original.as_bytes()).expect("restore");
        }
        let restored = extract().expect("restored reader");
        assert_eq!(restored, native);
        reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("reprove restored source");
    }

    type FramingChange = (&'static str, &'static str, Option<&'static str>);

    fn byte_loop_controls() -> [FramingChange; 13] {
        [
            (
                "| '\\n' -> Some",
                "| '\\r' -> Some",
                Some("byte-loop\t268435456\t13\t1048576\n"),
            ),
            (
                "used = 268435456",
                "used = 268435455",
                Some("byte-loop\t268435455\t10\t1048576\n"),
            ),
            (
                "length buffer = 1048576",
                "length buffer = 1048575",
                Some("byte-loop\t268435456\t10\t1048575\n"),
            ),
            ("length buffer = 0", "length buffer = 1", None),
            ("used = 268435456", "used > 268435456", None),
            ("Buffer.length buffer = 1048576", "used = 1048576", None),
            ("collect (used + 1)", "collect used", None),
            ("Buffer.clear buffer", "ignore buffer", None),
            (
                "Buffer.add_char buffer byte",
                "Buffer.add_char buffer (Char.lowercase_ascii byte)",
                None,
            ),
            ("exit 2", "exit 1", None),
            ("| None -> ()", "| None -> print_char 'x'", None),
            ("consumed remaining", "consumed (remaining - 1)", None),
            ("print_char '\\n'", "print_char '\\r'", None),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn the_typed_byte_loop_tracks_the_buffer_and_the_first_excess_byte() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-byte-loop").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        super::prepare_ocaml(project).expect("typed modules");
        let main = project.join("engines/ocaml/bin/jlreq_ocaml_engine.ml");
        let original = fs::read_to_string(&main).expect("source");
        let extract = || {
            super::checked(project, "dune", &[
                "build", "--root", ".", "--build-dir", "build", "-j", "2",
                "engines/ocaml/bin/.jlreq_ocaml_engine.eobjs/byte/dune__exe__Jlreq_ocaml_engine.cmt",
            ]).expect("compile the entry point");
            super::checked(project, "./frontend", &["framing"])
        };
        super::prepare_lean(project).expect("pinned Lean");
        let reader = crate::reader_proof::Reader::OcamlLoop;
        let native = extract().expect("typed byte loop");
        reader
            .check(project, &native, crate::reader_proof::Outcome::Accepted)
            .expect("prove the original loop");
        assert_eq!(native, "byte-loop\t268435456\t10\t1048576\n");
        for (before, after, expected) in byte_loop_controls() {
            assert_eq!(original.matches(before).count(), 1, "{before}");
            write::file(&main, original.replace(before, after).as_bytes()).expect("changed reader");
            match expected {
                Some(program) => {
                    let changed = extract().expect("changed limit");
                    assert_eq!(changed, program);
                    reader
                        .check(
                            project,
                            &changed,
                            crate::reader_proof::Outcome::Counterexample,
                        )
                        .expect("reject altered byte step");
                },
                None => assert!(
                    extract()
                        .expect_err("unverified loop")
                        .to_string()
                        .contains("Failure(\"reader:"),
                    "{after}"
                ),
            }
        }
        write::file(&main, original.as_bytes()).expect("restore");
        let restored = extract().expect("restored loop");
        assert_eq!(restored, native);
        reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("reprove the restored loop");
    }

    fn escape_changes() -> [FramingChange; 13] {
        [
            (
                "#\\0 character #\\9) (-",
                "#\\0 character #\\:) (-",
                Some("hex-digits\t58\t70\t102\n"),
            ),
            (
                "#\\A character #\\F",
                "#\\A character #\\E",
                Some("hex-digits\t57\t69\t102\n"),
            ),
            (
                "#\\a character #\\f",
                "#\\a character #\\g",
                Some("hex-digits\t57\t70\t103\n"),
            ),
            ("(char->integer #\\A)", "(char->integer #\\B)", None),
            ("(* 16 value)", "(* 15 value)", None),
            ("(define end (+ start 4))", "(define end (+ start 3))", None),
            (
                "(hex-digit (string-ref text at))",
                "(hex-digit (string-ref text start))",
                None,
            ),
            ("(hex4 text (add1 at))", "(hex4 text at)", None),
            ("(hex4 text (+ next 2))", "(hex4 text next)", None),
            (
                "(escaped-character text (add1 at))",
                "(escaped-character text at)",
                None,
            ),
            (
                "[(#\\\") (parse-string text at)]",
                "[(#\\\") (parse-string text start)]",
                None,
            ),
            ("(parse-value text 0 0)", "(parse-value text 1 0)", None),
            (
                "(parse-string text at)])",
                "(parse-string text start)])",
                None,
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn the_expanded_json_reader_rejects_non_hexadecimal_escapes() {
        use crate::reader_proof::{Outcome, Reader};

        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-escapes").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/json.rkt");
        let source = fs::read_to_string(&file).expect("source");
        let extract = || super::checked(project, "racket", &[frontend, "unicode"]);
        let original = extract().expect("expanded escape decoder");
        assert_eq!(original, "hex-digits\t57\t70\t102\n");
        let reader = Reader::RacketHex;
        super::prepare_lean(project).expect("pinned Lean");
        reader
            .check(project, &original, Outcome::Accepted)
            .expect("valid alphabet");
        for (before, after, expected) in escape_changes() {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("alter decoder");
            match expected {
                Some(program) => {
                    let altered = extract().expect("changed alphabet");
                    assert_eq!(altered, program);
                    reader
                        .check(project, &altered, Outcome::Counterexample)
                        .expect("rejected digit range");
                },
                None => assert!(
                    extract()
                        .expect_err("unsupported escape")
                        .to_string()
                        .contains("reference-tab-proof: reader expression differs"),
                    "{after}"
                ),
            }
        }
        write::file(&file, source.as_bytes()).expect("restore");
        let restored = extract().expect("restored decoder");
        assert_eq!(restored, original);
        reader
            .check(project, &restored, Outcome::Accepted)
            .expect("restored alphabet");
    }

    fn typed_json_reader(project: &std::path::Path, mode: &str) -> std::io::Result<String> {
        super::checked(
            project,
            "dune",
            &[
                "build",
                "--root",
                ".",
                "--build-dir",
                "build",
                "-j",
                "2",
                "engines/ocaml/proto/.jlreq_proto.objs/byte/jlreq_proto__Json.cmt",
                "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Utf8.cmt",
                "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Style.cmt",
                "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Construct.cmt",
                "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Model.cmt",
                "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Spec.cmt",
                "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Paragraph.cmt",
                "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Normalize.cmt",
                "engines/ocaml/lib/.jlreq.objs/byte/jlreq__Pipeline.cmt",
                "engines/ocaml/proto/.jlreq_proto.objs/byte/jlreq_proto__Protocol.cmt",
                "engines/ocaml/bin/.jlreq_ocaml_engine.eobjs/byte/dune__exe__Jlreq_ocaml_engine.cmt",
            ],
        )?;
        super::checked(project, "./frontend", &[mode])
    }

    fn ocaml_header_changes() -> [(&'static str, &'static str); 19] {
        [
            (
                "\"jlreq.conformance.paragraph/1\"\nlet document_protocol",
                "\"jlreq.conformance.paragraph/8\"\nlet document_protocol",
            ),
            (
                "let document_protocol = \"jlreq.conformance.document/1\"",
                "let document_protocol = \"jlreq.conformance.paragraph/1\"",
            ),
            (
                "let spec = \"jlreq-2020-08-11+unicode-17.0.0\"",
                "let spec = \"jlreq-2020-08-11+unicode-16.0.0\"",
            ),
            (
                "Option.is_none (Json.object_value envelope)",
                "Option.is_some (Json.object_value envelope)",
            ),
            (
                "fail \"message must be an object\"",
                "fail \"bad message must be an object\"",
            ),
            (
                "fail \"unsupported protocol\"",
                "fail \"bad unsupported protocol\"",
            ),
            (
                "fail \"unsupported specification\"",
                "fail \"bad unsupported specification\"",
            ),
            (
                "fail \"id must be a non-empty string\"",
                "fail \"bad id must be a non-empty string\"",
            ),
            (
                "fail \"request is required\"",
                "fail \"bad request is required\"",
            ),
            (
                "fail \"request must be an object\"",
                "fail \"bad request must be an object\"",
            ),
            (
                "fail \"unexpected envelope field\"",
                "fail \"bad unexpected envelope field\"",
            ),
            (
                "fail \"expected and rules must occur together\"",
                "fail \"bad expected and rules must occur together\"",
            ),
            (
                "fail \"invalid suite rules\"",
                "fail \"bad invalid suite rules\"",
            ),
            (
                "fail \"invalid expected response\"",
                "fail \"bad invalid expected response\"",
            ),
            (
                "Json.member_string \"protocol\" envelope",
                "Json.member_string \"version\" envelope",
            ),
            (
                "found protocol || String.equal found document_protocol",
                "found protocol && String.equal found document_protocol",
            ),
            (
                "Json.member_string \"spec\" envelope <> Some spec",
                "Json.member_string \"spec\" envelope = Some spec",
            ),
            (
                "Json.member_string \"id\" envelope",
                "Json.member_string \"request\" envelope",
            ),
            (
                "String.length found > 0 -> found",
                "String.length found > 1 -> found",
            ),
        ]
    }

    fn ocaml_suite_changes() -> [(&'static str, &'static str); 19] {
        [
            (
                "Json.member \"request\" envelope",
                "Json.member \"result\" envelope",
            ),
            (
                "Some found when Option.is_some (Json.object_value found) -> found",
                "Some found when Option.is_none (Json.object_value found) -> found",
            ),
            (
                "let names = Json.names envelope in",
                "let names = Json.names body in",
            ),
            (
                "\"request\" | \"expected\" | \"rules\" -> ()",
                "\"request\" | \"expected\" | \"unknown\" -> ()",
            ),
            (
                "List.mem \"expected\" names <>",
                "List.mem \"request\" names <>",
            ),
            (
                "Json.member \"rules\" envelope, Json.member \"expected\" envelope",
                "Json.member \"expected\" envelope, Json.member \"rules\" envelope",
            ),
            ("if not (Expected.rules labels)", "if Expected.rules labels"),
            ("List.for_all text labels", "List.exists text labels"),
            ("List.sort_uniq compare labels", "List.sort compare labels"),
            ("String.length name > 0)", "String.length name > 1)"),
            (
                "Option.fold ~none:false ~some:check (Json.string_value value)",
                "Option.fold ~none:true ~some:check (Json.string_value value)",
            ),
            (
                "if Json.has \"page\" body then\n          try",
                "if Json.has \"page\" envelope then\n          try",
            ),
            (
                "let _, actual, page = page_geometry body",
                "let _, actual, page = page_geometry envelope",
            ),
            (
                "Json.canonical grid = Json.canonical actual",
                "Json.canonical grid <> Json.canonical actual",
            ),
            (
                "Expected.raw row \"column\" < Int64.of_int layout.columns",
                "Expected.raw row \"column\" <= Int64.of_int layout.columns",
            ),
            (
                "with Invalid _ -> true\n        else Json.is_null grid",
                "with Invalid _ -> false\n        else Json.is_null grid",
            ),
            (
                "if String.equal version protocol then Expected.paragraph result",
                "if String.equal version document_protocol then Expected.paragraph result",
            ),
            (
                "Expected.document matches_grid result",
                "Expected.document matches_grid body",
            ),
            (
                "{ id; body; number; version }",
                "{ id; body = envelope; number; version }",
            ),
        ]
    }

    fn ocaml_member_changes() -> [(&'static str, &'static str); 7] {
        [
            (
                "Object fields -> List.assoc_opt name fields",
                "Object fields -> List.assoc_opt name (List.rev fields)",
            ),
            (
                "Object fields -> List.map fst fields",
                "Object fields -> List.rev_map fst fields",
            ),
            (
                "Object fields -> List.mem_assoc name fields",
                "Object fields -> not (List.mem_assoc name fields)",
            ),
            (
                "Option.bind (member name value) string_value",
                "Option.bind (member name value) (fun _ -> None)",
            ),
            (
                "String value -> Some value",
                "String value -> Some (String.trim value)",
            ),
            (
                "Array value -> Some value",
                "Array value -> Some (List.rev value)",
            ),
            (
                "Object value -> Some value",
                "Object value -> Some (List.rev value)",
            ),
        ]
    }

    fn ocaml_paragraph_changes() -> [(&'static str, &'static str); 19] {
        [
            (
                "(\"inline_extent\", length); (\"block_extent\", length)",
                "(\"inline_extent\", positive); (\"block_extent\", length)",
            ),
            (
                "\"compose.tab-stop-limit\"; \"compose.transition-limit\" ]",
                "\"compose.tab-stop-limit\"; \"compose.search-limit\" ]",
            ),
            (
                "offsets (fun first last -> first = 0L && last >= 0L)",
                "offsets (fun first last -> first <> 0L && last >= 0L)",
            ),
            (
                "\"compose.construct-limit\"; \"compose.tab-stop-limit\"",
                "\"compose.construct-limit\"; \"compose.tab-limit\"",
            ),
            (
                "List.length fields = List.length values",
                "List.length fields <> List.length values",
            ),
            (
                "Option.fold ~none:false ~some:check (List.assoc_opt key values)",
                "Option.fold ~none:true ~some:check (List.assoc_opt key values)",
            ),
            (
                "~some:(List.for_all check) (Json.array_value value)",
                "~some:(List.exists check) (Json.array_value value)",
            ),
            (
                "let choice names = string (fun name -> List.mem name names)",
                "let choice names = string (fun name -> not (List.mem name names))",
            ),
            (
                "start >= 0L && check start stop",
                "start > 0L && check start stop",
            ),
            (
                "let ordinal = number (fun n -> n >= 0L)",
                "let ordinal = number (fun n -> n > 0L)",
            ),
            (
                "Option.is_some (Utf8.single_scalar str)",
                "Option.is_none (Utf8.single_scalar str)",
            ),
            (
                "n >= low && n <= 2147483647L",
                "n >= low && n < 2147483647L",
            ),
            (
                "(\"inline\", positive); (\"block\", positive)",
                "(\"inline\", positive); (\"block\", length)",
            ),
            (
                "(\"advance\", length); (\"size\", size)",
                "(\"advance\", positive); (\"size\", size)",
            ),
            (
                "record [ (\"cluster\", ordinal) ] value || record",
                "record [ (\"cluster\", ordinal) ] value && record",
            ),
            (
                "| _ -> (offsets ( = ), scalar)",
                "| _ -> (offsets ( < ), scalar)",
            ),
            (
                "(\"side\", choice [ \"before\"; \"after\" ])",
                "(\"side\", choice [ \"before\"; \"above\" ])",
            ),
            (
                "Json.is_null field || offsets ( < ) field",
                "Json.is_null field || offsets ( <= ) field",
            ),
            (
                "(\"code\", choice [ \"input.break-inside-construct\" ]); (\"range\", offsets ( <= ))",
                "(\"code\", choice [ \"input.break-inside-construct\" ]); (\"range\", offsets ( < ))",
            ),
        ]
    }

    fn ocaml_symbol_changes() -> [(&'static str, &'static str); 8] {
        [
            (
                "Uchar.utf_decode_length decoded = size",
                "Uchar.utf_decode_length decoded <> size",
            ),
            ("if size = 0 then None", "if size <> 0 then None"),
            (
                "String.get_utf_8_uchar text 0",
                "String.get_utf_8_uchar text 1",
            ),
            (
                "Uchar.utf_decode_is_valid decoded &&",
                "not (Uchar.utf_decode_is_valid decoded) &&",
            ),
            (
                "Uchar.utf_decode_is_valid decoded &&",
                "Uchar.utf_decode_is_valid decoded ||",
            ),
            (
                "Uchar.utf_decode_length decoded = size",
                "Uchar.utf_decode_length decoded <= size",
            ),
            (
                "Some (Uchar.to_int (Uchar.utf_decode_uchar decoded))",
                "Some (Uchar.to_int (Uchar.utf_decode_uchar decoded) + 1)",
            ),
            ("if size = 0 then None", "if size = 0 then Some 0"),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn the_typed_symbol_requires_exactly_one_valid_scalar() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-symbol").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/lib/utf8.ml");
        let source = fs::read_to_string(&file).expect("symbol reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = ocaml_symbol_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let bound_reader = crate::reader_proof::Reader::OcamlSymbol;
        let bound = extract("symbol-bound").expect("bound predicate");
        assert_eq!(bound, "symbol-bound\t0\n");
        bound_reader
            .check(project, &bound, crate::reader_proof::Outcome::Accepted)
            .expect("prove the bound predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes())
            .expect("reverse the size test");
        let flipped = extract("symbol-bound").expect("reversed bound");
        assert_eq!(flipped, "symbol-bound\t1\n");
        bound_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed size predicate");
        write::file(&file, source.as_bytes()).expect("restore bound");
        let restored = extract("symbol-bound").expect("restored predicate");
        assert_eq!(restored, bound);
        bound_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    fn ocaml_refusal_changes() -> [(&'static str, &'static str); 24] {
        [
            (
                "\"layout.heading-does-not-fit\" -> first = 0L && last >= 0L",
                "\"layout.heading-does-not-fit\" -> first <> 0L && last >= 0L",
            ),
            (
                "| \"compose.transition-limit\" | \"compose.construct-limit\"",
                "| \"compose.search-limit\" | \"compose.construct-limit\"",
            ),
            (
                "\"compose.construct-limit\" | \"compose.tab-stop-limit\" | \"layout.heading-does-not-fit\"",
                "\"compose.construct-limit\" | \"layout.heading-does-not-fit\"",
            ),
            (
                "match Json.member \"refusal\" value with",
                "match Json.member \"lines\" value with",
            ),
            (
                "Some refused -> count value 1; refusal refused",
                "Some refused -> count value 2; refusal refused",
            ),
            (
                "count value 1; refusal refused",
                "count value 1; paragraph refused || refusal refused",
            ),
            ("with Bad_record -> false", "with Bad_record -> true"),
            (
                "if not condition then raise Bad_record",
                "if condition then raise Bad_record",
            ),
            (
                "Some value -> value | None -> raise Bad_record",
                "Some value -> value | None -> failwith \"absent\"",
            ),
            (
                "let field obj name = get (Json.member name obj)",
                "let field obj name = get (Json.member (name ^ \"!\") obj)",
            ),
            (
                "let values obj name = get (Json.array_value (field obj name))",
                "let values obj name = get (Json.array_value (field obj (name ^ \"!\")))",
            ),
            (
                "let name obj key = get (Json.member_string key obj)",
                "let name obj key = get (Json.member_string (key ^ \"!\") obj)",
            ),
            (
                "get (Json.integer_value a), get (Json.integer_value b)",
                "get (Json.integer_value b), get (Json.integer_value a)",
            ),
            ("count item 3;", "count item 2;"),
            ("text (field item \"block_id\")", "text (field item \"id\")"),
            ("pair item \"range\"", "pair item \"offsets\""),
            ("require (first >= 0L);", "require (first > 0L);"),
            (
                "match name item \"code\" with",
                "match name item \"reason\" with",
            ),
            (
                "\"input.break-inside-construct\" -> first <= last",
                "\"input.break-inside-construct\" -> first < last",
            ),
            (
                "\"layout.heading-does-not-fit\" -> first = 0L && last >= 0L",
                "\"layout.heading-does-not-fit\" -> first = 0L && last > 0L",
            ),
            (
                "\"layout.line-does-not-fit\" -> first < last",
                "\"layout.line-does-not-fit\" -> first <= last",
            ),
            (
                "\"layout.label-does-not-fit\" -> first = 0L && last = 0L",
                "\"layout.label-does-not-fit\" -> first = 0L && last = 1L",
            ),
            ("last = 0L\n    | _ -> false", "last = 0L\n    | _ -> true"),
            (
                "List.length (Json.names obj) = total",
                "List.length (Json.names obj) <= total",
            ),
        ]
    }

    fn ocaml_continuous_changes() -> [(&'static str, &'static str); 12] {
        [
            (
                "spreads = [] && List.for_all",
                "spreads <> [] && List.for_all",
            ),
            ("count value 4;", "count value 3;"),
            (
                "let grid = field value \"grid\" and rows = values value \"lines\"",
                "let grid = field value \"lines\" and rows = values value \"grid\"",
            ),
            (
                "let spreads = values value \"spreads\"",
                "let spreads = values value \"lines\"",
            ),
            (
                "(\"block_id\", text); (\"diagnostic\", diagnostic)",
                "(\"block_id\", text); (\"diagnostic\", line)",
            ),
            (
                "matches_grid grid rows && items message",
                "matches_grid grid spreads && items message",
            ),
            (
                "items message (field value \"diagnostics\")",
                "items message (field value \"lines\")",
            ),
            (
                "if Json.is_null grid then\n            spreads",
                "if Json.is_null value then\n            spreads",
            ),
            (
                "spreads = [] && List.for_all",
                "spreads = [] || List.for_all",
            ),
            (
                "(\"block_id\", text); (\"line\", line) ]) rows",
                "(\"block_id\", text); (\"line\", line) ]) spreads",
            ),
            (
                "(\"block_id\", text); (\"line\", line) ]) rows",
                "(\"block_id\", text); (\"line\", diagnostic) ]) rows",
            ),
            ("partition spreads rows;", "partition rows spreads;"),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn the_typed_continuous_result_requires_an_empty_spread_list() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-continuous").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("continuous reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = ocaml_continuous_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let empty_reader = crate::reader_proof::Reader::OcamlSpreads;
        let empty = extract("empty-spreads").expect("empty spread check");
        assert_eq!(empty, "empty-spreads\t0\n");
        empty_reader
            .check(project, &empty, crate::reader_proof::Outcome::Accepted)
            .expect("prove the empty predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse empty");
        let flipped = extract("empty-spreads").expect("reversed empty");
        assert_eq!(flipped, "empty-spreads\t1\n");
        empty_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed spread predicate");
        write::file(&file, source.as_bytes()).expect("restore empty");
        let restored = extract("empty-spreads").expect("restored predicate");
        assert_eq!(restored, empty);
        empty_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    fn ocaml_partition_changes() -> [(&'static str, &'static str); 18] {
        [
            (
                "List.is_empty labels || not (List.is_empty (values leaf \"columns\"))",
                "List.is_empty labels || List.is_empty (values leaf \"columns\")",
            ),
            (
                "let index = raw item \"index\" in\n      require (index > previous",
                "let index = raw item \"index\" in\n      require (index >= previous",
            ),
            (
                "index > previous && a = cursor && a < b",
                "index > previous && a = cursor && a <= b",
            ),
            ("if at = b then tail", "if at >= b then tail"),
            (
                "raw row \"page\" = n && raw row \"column\" = index",
                "raw row \"page\" = n && raw row \"column\" = n",
            ),
            ("consume (Int64.succ at) remaining", "consume at remaining"),
            ("(index, b, consume a rest)", "(index, a, consume a rest)"),
            (
                "[\"running_head\";\"page_number\"] in",
                "[\"running_head\";\"page_label\"] in",
            ),
            (
                "count leaf (3 + List.length labels)",
                "count leaf (4 + List.length labels)",
            ),
            (
                "(\"x\",signed);(\"y\",signed)] in",
                "(\"x\",signed);(\"y\",positive)] in",
            ),
            ("index = Int64.div n 2L", "index = Int64.div n 3L"),
            (
                "(side = \"left\" || side = \"right\") && side <> previous",
                "(side = \"left\" || side = \"right\") && side = previous",
            ),
            (
                "(column n) (-1L, cursor, rest)",
                "(column n) (0L, cursor, rest)",
            ),
            (
                "(Int64.succ n, side, pos, remaining)",
                "(n, side, pos, remaining)",
            ),
            (
                "raw group \"index\" = index && pages <> []",
                "raw group \"index\" = index && pages = []",
            ),
            (
                "List.fold_left (page index) state pages",
                "List.fold_left (page (Int64.succ index)) state pages",
            ),
            (
                "List.fold_left spread (0L, (1L, \"\", 0L, rows)) spreads",
                "List.fold_left spread (0L, (1L, \"\", 1L, rows)) spreads",
            ),
            (
                "require (rest = [])\n\n  let document",
                "require (rest <> [])\n\n  let document",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn the_typed_page_folds_keep_the_label_check_and_consume_exactly_the_group() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-partition").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("partition reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = ocaml_partition_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let label_reader = crate::reader_proof::Reader::OcamlLabel;
        let label = extract("blank-label").expect("blank page check");
        assert_eq!(label, "blank-label\t0\n");
        label_reader
            .check(project, &label, crate::reader_proof::Outcome::Accepted)
            .expect("prove the label predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse label check");
        let flipped = extract("blank-label").expect("reversed label");
        assert_eq!(flipped, "blank-label\t1\n");
        label_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed label predicate");
        write::file(&file, source.as_bytes()).expect("restore label");
        let restored = extract("blank-label").expect("restored predicate");
        assert_eq!(restored, label);
        label_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    const OCAML_PICTURE_RESULT: &str = "require (picture image); state";

    #[test]
    fn the_ocaml_illustration_control_clears_only_the_endnote() {
        let protocol = include_str!("../../engines/ocaml/proto/protocol.ml");
        let fields = protocol
            .split_once("let record_row (")
            .and_then(|(_, rest)| rest.split_once(" as state) row ="))
            .map(|(fields, _)| fields)
            .expect("recorded row state");
        let (before, after) = ocaml_object_changes()
            .into_iter()
            .find(|(before, _)| *before == OCAML_PICTURE_RESULT)
            .expect("illustration state control");
        assert_eq!(fields.matches(", ending, ").count(), 1);
        let dropped = fields.replace(", ending, ", ", None, ");
        assert_eq!(after, before.replace("state", &format!("({dropped})")));
    }

    fn ocaml_object_changes() -> [(&'static str, &'static str); 15] {
        [
            (
                "(\"leading_rule\", ( = ) (Json.Bool true))",
                "(\"leading_rule\", ( = ) (Json.Bool false))",
            ),
            (
                "(\"block_id\", text); (\"offset\", ordinal)",
                "(\"block_id\", text); (\"offset\", positive)",
            ),
            (
                "\"inline-start\"; \"inline-end\" ]) ]",
                "\"inline-start\"; \"end\" ]) ]",
            ),
            (
                "Json.is_null value || offsets (fun _ other -> other >= 0L) value",
                "Json.is_null value || offsets (fun _ other -> other > 0L) value",
            ),
            (
                "value = Json.Bool true || value = Json.Bool false",
                "value = Json.Bool false || value = Json.Bool false",
            ),
            (
                "let more = not (Json.is_null (field item \"previous\"))",
                "let more = Json.is_null (field item \"previous\")",
            ),
            (
                "let last = Json.is_null (field item \"next\")",
                "let last = Json.is_null (field item \"previous\")",
            ),
            ("a < b && (a > 0L) = more", "a <= b && (a > 0L) = more"),
            (
                "flag v && (not more || v = Json.Bool false)",
                "flag v && (more || v = Json.Bool false)",
            ),
            (
                "flag v && (not last || v = Json.Bool true)",
                "flag v && (last || v = Json.Bool true)",
            ),
            (
                "String.length key > 0 && length (field row \"x\")",
                "String.length key > 0 && positive (field row \"x\")",
            ),
            (
                "(Json.member \"table\" row, Json.member \"illustration\" row)",
                "(Json.member \"illustration\" row, Json.member \"table\" row)",
            ),
            (
                "count row 6; require (fragment table); state\n    | _, Some image -> count row 6; require (picture image)",
                "count row 6; require (picture table); state\n    | _, Some image -> count row 6; require (fragment image)",
            ),
            (
                "count row 6; require (picture image)",
                "count row 7; require (picture image)",
            ),
            (
                OCAML_PICTURE_RESULT,
                "require (picture image); (marks, body, ids, margin, None, parallel, pending)",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn typed_object_rows_apply_the_fragment_checks_without_consuming_note_state() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-object").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("object reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = ocaml_object_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let leading_reader = crate::reader_proof::Reader::OcamlLeading;
        let leading = extract("leading-rule").expect("leading rule");
        assert_eq!(leading, "leading-rule\t0\n");
        leading_reader
            .check(project, &leading, crate::reader_proof::Outcome::Accepted)
            .expect("prove the leading predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse leading rule");
        let flipped = extract("leading-rule").expect("reversed leading");
        assert_eq!(flipped, "leading-rule\t1\n");
        leading_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed leading rule predicate");
        write::file(&file, source.as_bytes()).expect("restore leading");
        let restored = extract("leading-rule").expect("restored predicate");
        assert_eq!(restored, leading);
        leading_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    fn ocaml_geometry_changes() -> [(&'static str, &'static str); 24] {
        [
            (
                "| \"vertical-rl\" -> (block, inline)",
                "| \"vertical-rl\" -> (inline, block)",
            ),
            ("product gap (count - 1)", "product gap count"),
            (
                "Int64.compare total 2147483647L > 0",
                "Int64.compare total 2147483647L >= 0",
            ),
            (
                "\"orphan_minimum_lines\"; \"widow_minimum_lines\"; \"labels\"",
                "\"orphan_minimum_lines\"; \"widow_minimum_lines\"; \"labels\"; \"x\"",
            ),
            (
                "if value < minimum then fail \"invalid page field\"",
                "if value <= minimum then fail \"invalid page field\"",
            ),
            (
                "let columns = field 1 \"columns\"",
                "let columns = field 0 \"columns\"",
            ),
            (
                "let line_gap = field 0 \"line_gap\"",
                "let line_gap = field 1 \"line_gap\"",
            ),
            ("grid_span em characters 0", "grid_span em characters 1"),
            (
                "grid_span measure columns column_gap",
                "grid_span measure capacity line_gap",
            ),
            (
                "grid_span em capacity line_gap",
                "grid_span em columns column_gap",
            ),
            (
                "if n < 1 || n > 65535 then fail \"invalid line minimum\"",
                "if n < 1 || n > 65536 then fail \"invalid line minimum\"",
            ),
            (
                "let orphan_lines = limit \"orphan_minimum_lines\"",
                "let orphan_lines = limit \"widow_minimum_lines\"",
            ),
            (
                "Option.map page_copy (object_field \"page\" page \"labels\")",
                "Option.map page_copy (object_field \"page\" body \"labels\")",
            ),
            (
                "\"width\", Json.of_int width); (\"height\", Json.of_int height",
                "\"width\", Json.of_int height); (\"height\", Json.of_int width",
            ),
            (
                "column_step = measure + column_gap",
                "column_step = measure + line_gap",
            ),
            (
                "\"vertical-rl\";\n      columns;",
                "\"horizontal-tb\";\n      columns;",
            ),
            ("(measure, grid, Some plan)", "(em, grid, Some plan)"),
            (
                "try check ()\n  with Invalid _ | Normalize.Invalid _ | Style.Invalid _ -> fail \"%s\" reason",
                "try check ()\n  with Invalid _ | Normalize.Invalid _ -> fail \"%s\" reason",
            ),
            (
                "note_cell >= em || across + note_measure + body_gap > 2147483647",
                "note_cell >= em || across + note_measure + body_gap >= 2147483647",
            ),
            ("gap \"clearance\" (2 * em)", "gap \"clearance\" em"),
            ("across + band_extent band", "across - band_extent band"),
            (
                "true, (\"head\" | \"foot\")",
                "true, (\"head\" | \"right\")",
            ),
            ("gap \"note_gap\" within_note", "gap \"note_gap\" 0"),
            (
                "Some (Some \"spread\") when vertical",
                "Some (Some \"spread\") when not vertical",
            ),
        ]
    }

    fn ocaml_copy_changes() -> [(&'static str, &'static str); 16] {
        [
            (
                "\"omit_heads_on\"; \"omit_numbers_on\"; \"bottom_center_numbers_on\"",
                "\"omit_heads_on\"; \"omit_numbers_on\"; \"center_numbers_on\"",
            ),
            (
                "n <= 0 || Leaf_set.mem n seen",
                "n < 0 || Leaf_set.mem n seen",
            ),
            ("Leaf_set.add n seen", "Leaf_set.add 1 seen"),
            (
                "result.Model.inline <= 0 || result.Model.block <= 0",
                "result.Model.inline < 0 || result.Model.block <= 0",
            ),
            (
                "if String.equal text \"\" then fail \"empty running head\"",
                "if String.equal text \" \" then fail \"empty running head\"",
            ),
            (
                "even_head = read \"even_head\" title",
                "even_head = read \"odd_head\" title",
            ),
            (
                "Option.is_some even_head || Option.is_none page_number",
                "Option.is_some even_head && Option.is_none page_number",
            ),
            (
                "Some \"fore-edge\" -> Fore_edge",
                "Some \"fore-edge\" -> Top_outer",
            ),
            (
                "Option.value ~default:Top_outer (read \"head_position\" edge)",
                "Option.value ~default:Bottom_outer (read \"head_position\" edge)",
            ),
            (
                "if n < 0 then fail \"negative gap\"",
                "if n <= 0 then fail \"negative gap\"",
            ),
            ("else fail \"invalid inset\"", "else false"),
            (
                "Some (Some \"one-and-half\") -> true",
                "Some (Some \"one-and-half\") -> false",
            ),
            (
                "Some (Some \"overlap\") -> true",
                "Some (Some \"overlap\") -> false",
            ),
            (
                "hidden_numbers = leaves \"omit_numbers_on\"",
                "hidden_numbers = leaves \"omit_heads_on\"",
            ),
            (
                "if not (Int64.equal (Int64.of_int native) number) then",
                "if Int64.equal (Int64.of_int native) number then",
            ),
            (
                "if not (List.mem name accepted) then",
                "if List.mem name accepted then",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_cluster_coverage_uses_the_next_start_and_the_utf8_boundary() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-cluster-coverage").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "cluster.first <> expected || cluster.last <= expected",
                "cluster.first < expected || cluster.last <= expected",
            ),
            (
                "not (Utf8.is_boundary source cluster.last)",
                "not (Utf8.is_boundary source cluster.first)",
            ),
            (
                "List.fold_left next 0 (array_field",
                "List.fold_left next 1 (array_field",
            ),
            (
                "if last <> String.length source then fail \"incomplete coverage\"",
                "if last > String.length source then fail \"incomplete coverage\"",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            assert!(
                extract("json")
                    .expect_err("unverified cluster coverage")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        let utf8 = project.join("engines/ocaml/lib/utf8.ml");
        let decoder = fs::read_to_string(&utf8).expect("input");
        for (before, after) in [
            (
                "byte < 0x80 || byte >= 0xC0",
                "byte <= 0x80 || byte >= 0xC0",
            ),
            (
                "offset > String.length text then false",
                "offset >= String.length text then false",
            ),
        ] {
            assert_eq!(decoder.matches(before).count(), 1, "{before}");
            write::file(&utf8, decoder.replace(before, after).as_bytes()).expect("change input");
            assert!(
                extract("json")
                    .expect_err("unverified cluster coverage")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&utf8, decoder.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_constructs_restrict_each_kind_and_each_run_to_its_source() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-construct-inputs").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "Construct.run_base = range_field \"ruby run\" run \"base\"",
                "Construct.run_base = range_field \"ruby run\" run \"annotation\"",
            ),
            ("\"mono\" -> Construct.Mono", "\"mono\" -> Construct.Group"),
            (
                "closed \"construct\" value [ \"kind\"; \"range\"; \"mark\" ]",
                "closed \"construct\" value [ \"kind\"; \"range\"; \"cells\" ]",
            ),
            (
                "document && String.equal kind_name \"script\"",
                "document || String.equal kind_name \"script\"",
            ),
            (
                "Some \"superscript\" -> Construct.Superscript",
                "Some \"superscript\" -> Construct.Subscript",
            ),
            ("Normalize.check_measurements text;", "ignore text;"),
            ("cells < 1 || cells > 65535", "cells < 1 || cells >= 65535"),
            (
                "slice annotation.Model.source run.run_annotation",
                "slice (if true then source else annotation.Model.source) run.run_annotation",
            ),
            ("a < first || b > last", "a <= first || b > last"),
            (
                "items \"constructs\" (check_construct ~document source)",
                "items \"constructs\" (check_construct ~document:(not document) source)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified construct inputs");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_breaks_and_tab_stops_preserve_kinds_positions_and_characters() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-paragraph-options").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "Paragraph.offset = non_negative \"a break's offset\"",
                "Paragraph.offset = integer \"a break's offset\"",
            ),
            (
                "\"mandatory\" -> Paragraph.Mandatory",
                "\"mandatory\" -> Paragraph.Allowed",
            ),
            (
                "closed \"tab stop\" value [ \"position\"; \"alignment\"; \"character\" ]",
                "closed \"tab stop\" value [ \"position\"; \"alignment\" ]",
            ),
            (
                "\"center\", None -> Paragraph.Tab_center",
                "\"center\", None -> Paragraph.Tab_end",
            ),
            (
                "Paragraph.position = integer_field \"tab stop\" value \"position\"",
                "Paragraph.position = integer_field \"tab stop\" value \"alignment\"",
            ),
            (
                "Paragraph.Tab_character (one_scalar \"a tab stop's character\" text)",
                "Paragraph.Tab_character (one_scalar \"a tab stop's character\" (String.trim text))",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified paragraph options");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_styles_separate_the_profile_from_string_overrides() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-style-choices").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "| Some profile -> Style.build ~profile []",
                "| Some _ -> Style.build []",
            ),
            (
                "match List.assoc_opt \"profile\" fields with",
                "match List.assoc_opt \"preset\" fields with",
            ),
            ("| None -> \"jlreq-2020\"", "| None -> \"book-2020\""),
            (
                "| Some profile -> profile",
                "| Some profile -> String.trim profile",
            ),
            (
                "if String.equal name \"profile\" then None",
                "if String.equal name \"preset\" then None",
            ),
            (
                "| Some answer -> Some (name, answer)",
                "| Some answer -> Some (answer, name)",
            ),
            (
                "Style.build ~profile overrides)",
                "Style.build ~profile (List.rev overrides))",
            ),
            (
                "Json.string_value setting with",
                "Option.map String.trim (Json.string_value setting) with",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified style values");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_settings_build_every_profile_apply_overrides_and_check_the_result() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-style-settings").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/lib/style.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(of_profile profile) overrides",
                "(of_profile profile) (List.rev overrides)",
            ),
            ("\"book-2020\", \"book\"", "\"book-2020\", \"magazine\""),
            (
                "String.split_on_char ' ' text",
                "String.split_on_char ';' text",
            ),
            (
                "String.split_on_char separator text",
                "String.split_on_char separator (String.trim text)",
            ),
            (
                "owner_answer; other_question; other_answer }",
                "owner_answer = other_answer; other_question; other_answer = owner_answer }",
            ),
            (
                "let question_column = column \"question\"",
                "let question_column = column \"permits\"",
            ),
            ("(profile, answer))", "(answer, profile))"),
            (
                "let permits = words (Tsv.field row permits_column)",
                "let permits = words (String.trim (Tsv.field row permits_column))",
            ),
            ("if index >= count", "if index > count"),
            (
                "match List.assoc_opt profile question.profile_answers",
                "match List.assoc_opt question.name question.profile_answers",
            ),
            (
                "style.answers.(index_of name)",
                "style.answers.(index_of (String.trim name))",
            ),
            (
                "if not (List.mem value questions.(index).permits)",
                "if List.mem value questions.(index).permits",
            ),
            ("answers.(index) <- value", "answers.(index) <- name"),
            (
                "&& String.equal (answer style exclusion.other_question)",
                "|| String.equal (answer style exclusion.other_question)",
            ),
            (
                "check style;\n  style",
                "check (of_profile profile);\n  style",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified style settings");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_key_checks_preserve_measurements_and_test_the_actual_slice() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-cluster-key-admission").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/lib/normalize.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "Array.iter (check_indivisible text) text.Model.clusters",
                "Array.iter (check_indivisible text) (Array.copy text.Model.clusters)",
            ),
            (
                "let piece = Model.cluster_piece text cluster",
                "let piece = String.trim (Model.cluster_piece text cluster)",
            ),
            ("Spec.is_pair first second", "Spec.is_pair second first"),
            (
                "Model.Proportional && Spec.is_pair",
                "Model.Proportional || Spec.is_pair",
            ),
            (
                "if Model.cluster_frame text cluster <> Model.Proportional then",
                "if Model.cluster_frame text cluster = Model.Proportional then",
            ),
            (
                "check_measurements text;\n  Array.iter",
                "check_measurements text;\n  check_measurements text;\n  Array.iter",
            ),
            (
                "cluster.Model.first <> !cursor",
                "cluster.Model.first = !cursor",
            ),
            (
                "cluster.Model.last <= cluster.Model.first",
                "cluster.Model.last < cluster.Model.first",
            ),
            (
                "Utf8.is_boundary text.Model.source cluster.Model.last",
                "Utf8.is_boundary text.Model.source cluster.Model.first",
            ),
            (
                "cursor := cluster.Model.last",
                "cursor := cluster.Model.first",
            ),
            ("if !cursor <> length", "if !cursor > length"),
            (
                "not (Num.is_i32 cluster.Model.advance)",
                "not (Num.is_i32 cluster.Model.last)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified cluster key admission");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_association_checks_use_the_original_annotation_and_its_boundaries() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-ruby-association").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/lib/paragraph.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            ("base_first <> !base_cursor", "base_first <> !mark_cursor"),
            ("mark_first <> !mark_cursor", "mark_first <> !base_cursor"),
            (
                "ruby_kind = Construct.Group && List.length runs <> 1",
                "ruby_kind = Construct.Group && List.length runs <> 2",
            ),
            (
                "cluster_boundary annotation mark_first && cluster_boundary annotation mark_last",
                "cluster_boundary annotation mark_last && cluster_boundary annotation mark_last",
            ),
            ("base_cursor := base_last", "base_cursor := mark_last"),
            ("!mark_cursor <> reading", "!mark_cursor <> last"),
            (
                "Normalize.check annotation;\n    check_ruby_runs",
                "Normalize.check_measurements annotation;\n    check_ruby_runs",
            ),
            (
                "Array.iter check_annotation constructs",
                "Array.iter check_annotation (Array.copy constructs)",
            ),
            (
                "List.iter (check_ruby_base text ruby_kind) runs",
                "List.iter (check_ruby_base text ruby_kind) (List.rev runs)",
            ),
            ("if kind = Construct.Mono", "if kind = Construct.Group"),
            (
                "cluster.Model.first = first && cluster.Model.last = last",
                "cluster.Model.first = first || cluster.Model.last = last",
            ),
            (
                "if first + width = offset then Some code else before",
                "if first + width <> offset then Some code else before",
            ),
            (
                "Some first, Some second -> Spec.is_pair first second",
                "Some first, Some second -> Spec.is_pair second first",
            ),
            (
                "cluster_boundary text first && cluster_boundary text last) then\n    fail \"input.ruby-run",
                "cluster_boundary text first || cluster_boundary text last) then\n    fail \"input.ruby-run",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified ruby association");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_break_checks_count_original_splits_after_nesting_and_uniqueness() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-furiwake-validation").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/lib/paragraph.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "if not (cluster_boundary text offset)",
                "if cluster_boundary text offset",
            ),
            (
                "check_break_between_clusters text opportunity.offset)",
                "check_break_between_clusters text length)",
            ),
            (
                "if position first = position second",
                "if position first <> position second",
            ),
            (
                "check_unique position message rest",
                "check_unique position message (List.tl rest)",
            ),
            (
                "compare left.offset right.offset",
                "compare right.offset left.offset",
            ),
            (
                "opportunity.offset > 0) breaks",
                "opportunity.offset > 1) breaks",
            ),
            (
                "check_furiwake_splits text sorted constructs;",
                "check_furiwake_splits text breaks constructs;",
            ),
            (
                "first <= cluster.Model.first && cluster.Model.last <= last then count + 1 else count",
                "first < cluster.Model.first && cluster.Model.last <= last then count + 1 else count",
            ),
            ("if columns > clusters", "if columns >= clusters"),
            (
                "first < point.offset && point.offset < last",
                "first <= point.offset && point.offset < last",
            ),
            ("if stated <> columns - 1", "if stated = columns - 1"),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified furiwake validation");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_tab_checks_consume_measured_signs_between_mandatory_breaks() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-tab-validation").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/lib/paragraph.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "opportunity.kind = Mandatory then Some opportunity.offset",
                "opportunity.kind <> Mandatory then Some opportunity.offset",
            ),
            (
                "offset <= cluster.Model.first",
                "offset < cluster.Model.first",
            ),
            ("signs := 0;", "signs := 1;"),
            ("boundaries := rest;", "boundaries := List.rev rest;"),
            ("incr signs;", "decr signs;"),
            ("if !signs > supply", "if !signs >= supply"),
            (
                "line_tab_in text constructs writing_mode ordinal then",
                "line_tab_in text constructs writing_mode (ordinal + 1) then",
            ),
            (
                "String.equal (Model.cluster_piece text cluster) \"\\t\"",
                "String.equal (Model.cluster_piece text cluster) \" \"",
            ),
            (
                "| Construct.Warichu | Construct.Furiwake _ -> true",
                "| Construct.Warichu | Construct.Furiwake _ -> false",
            ),
            (
                "Construct.Tate_chu_yoko -> writing_mode = Model.Vertical_rl",
                "Construct.Tate_chu_yoko -> writing_mode <> Model.Vertical_rl",
            ),
            (
                "stacked && first <= cluster.Model.first",
                "stacked && first < cluster.Model.first",
            ),
            ("cluster.Model.last <= last)", "cluster.Model.last < last)"),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified tab validation");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_refusals_observe_construct_kinds_and_the_minimum_offset() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-construct-refusal").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/lib/paragraph.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "min least opportunity.offset",
                "max least opportunity.offset",
            ),
            ("first.offset rest)", "(first.offset + 1) rest)"),
            (
                "construct_blocks_break text opportunity.offset",
                "construct_blocks_break text (opportunity.offset + 1)",
            ),
            (
                "first < offset && offset < last in\n  match construct",
                "first <= offset && offset < last in\n  match construct",
            ),
            (
                "inside run.Construct.run_base) runs",
                "not (inside run.Construct.run_base)) runs",
            ),
            (
                "inside construct.Construct.range && not (beside",
                "inside construct.Construct.range && (beside",
            ),
            (
                "Construct.Furiwake _ -> false\n\nlet break_blocked",
                "Construct.Furiwake _ -> true\n\nlet break_blocked",
            ),
            (
                "cluster.Model.last = offset || cluster.Model.first = offset",
                "cluster.Model.last = offset && cluster.Model.first = offset",
            ),
            (
                "is_math_token_cluster text cluster)",
                "not (is_math_token_cluster text cluster))",
            ),
            (
                "Some scalar -> Construct.is_math_token scalar",
                "Some scalar -> not (Construct.is_math_token scalar)",
            ),
            (
                "None -> false\n\nlet beside_a_math_token",
                "None -> true\n\nlet beside_a_math_token",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified construct refusal");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_math_tokens_use_the_literal_before_the_width_fold() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-math-lookup").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/lib/spec.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            ("let math_symbol = 17", "let math_symbol = 16"),
            ("let math_operator = 18", "let math_operator = 17"),
            ("let ideograph = 19", "let ideograph = 18"),
            (
                "let literal = listings scalar 0 in\n    if literal <> []",
                "let literal = listings scalar 1 in\n    if literal <> []",
            ),
            (
                "if literal <> [] then List.exists",
                "if literal = [] then List.exists",
            ),
            (
                "entry.listing_class = klass) literal",
                "entry.listing_class <> klass) literal",
            ),
            (
                "entry.listing_class = klass) (listings folded 0)",
                "entry.listing_class = klass) (listings scalar (folded - folded))",
            ),
            (
                "| None -> false\nlet narrow_by_role",
                "| None -> true\nlet narrow_by_role",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified math token lookup");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    const OCAML_DISPLAY_BREAKS: &[(&str, &str)] = &[
        (
            "let formula_charge_before_operator = 5_184_000_000",
            "let formula_charge_before_operator = 5_184_000_001",
        ),
        (
            "let formula_charge_elsewhere = 10_368_000_000",
            "let formula_charge_elsewhere = 5_184_000_000",
        ),
        (
            "let independent =\n    Array.exists",
            "let independent =\n    Array.for_all",
        ),
        (
            "first = 0 && last = length && first < offset && offset < last",
            "first = 1 && last = length && first < offset && offset < last",
        ),
        (
            "last = length && first < offset",
            "last <= length && first < offset",
        ),
        (
            "first < offset && offset < last\n        | Construct.Ruby",
            "first <= offset && offset < last\n        | Construct.Ruby",
        ),
        (
            "offset < last\n        | Construct.Ruby",
            "offset <= last\n        | Construct.Ruby",
        ),
        (
            "| Construct.Script _ -> false)\n      paragraph.Paragraph.constructs\n  in\n  if not independent",
            "| Construct.Script _ -> true)\n      paragraph.Paragraph.constructs\n  in\n  if not independent",
        ),
        ("if not independent then 0", "if independent then 0"),
        (
            "let length = String.length source in\n  let independent",
            "let length = String.length source + 1 in\n  let independent",
        ),
        (
            "let after =\n      match cluster_at paragraph (Paragraph.cluster_index_at_or_after paragraph offset)",
            "let after =\n      match cluster_at paragraph (Paragraph.cluster_index_at_or_after paragraph offset - 1)",
        ),
        (
            "Some cluster -> single_scalar paragraph cluster\n      | None -> None",
            "Some cluster -> single_scalar paragraph cluster\n      | None -> Some 0",
        ),
        (
            "Some scalar when Construct.is_math_symbol scalar -> 0",
            "Some scalar when Construct.is_math_operator scalar -> 0",
        ),
        (
            "Some scalar when Construct.is_math_operator scalar -> formula_charge_before_operator",
            "Some scalar when Construct.is_math_symbol scalar -> formula_charge_before_operator",
        ),
        (
            "-> formula_charge_before_operator\n    | _ -> formula_charge_elsewhere",
            "-> formula_charge_elsewhere\n    | _ -> formula_charge_before_operator",
        ),
        (
            "Model.single_scalar paragraph.Paragraph.text cluster",
            "Model.single_scalar paragraph.Paragraph.text { cluster with first = 0 }",
        ),
        (
            "if ordinal < 0 || ordinal >= Array.length clusters then None else Some clusters.(ordinal)",
            "if ordinal < 0 || ordinal > Array.length clusters then None else Some clusters.(ordinal)",
        ),
        (
            "then None else Some clusters.(ordinal)\n\n(** The cluster ordinals",
            "then None else Some clusters.(0)\n\n(** The cluster ordinals",
        ),
    ];

    const OCAML_CLUSTER_ORDINALS: &[(&str, &str)] = &[
        (
            "if index >= count then count\n    else if clusters.(index).Model.first",
            "if index >= count then 0\n    else if clusters.(index).Model.first",
        ),
        (
            "clusters.(index).Model.first >= offset then index",
            "clusters.(index).Model.first > offset then index",
        ),
        (
            "clusters.(index).Model.first >= offset then index",
            "clusters.(index).Model.last >= offset then index",
        ),
        (
            "else search (index + 1)\n  in\n  search 0",
            "else search (index + 2)\n  in\n  search 0",
        ),
        (
            "else search (index + 1)\n  in\n  search 0",
            "else search (index + 1)\n  in\n  search 1",
        ),
    ];

    type FormulaControls = (&'static str, &'static [(&'static str, &'static str)]);

    fn ocaml_formula_controls() -> [FormulaControls; 4] {
        let predicates: &[(&str, &str)] = &[
            (
                "Spec.single_has_class scalar Spec.math_symbol",
                "Spec.single_has_class scalar Spec.math_operator",
            ),
            (
                "Spec.single_has_class scalar Spec.math_operator",
                "Spec.single_has_class (scalar + 1) Spec.math_operator",
            ),
            (
                "is_math_symbol scalar || is_math_operator scalar",
                "is_math_symbol scalar && is_math_operator scalar",
            ),
            (
                "is_math_symbol scalar || is_math_operator scalar",
                "is_math_symbol scalar || is_math_symbol scalar",
            ),
        ];
        let scalars: &[(&str, &str)] = &[
            (
                "let width = cluster.last - cluster.first in",
                "let width = cluster.last + cluster.first in",
            ),
            ("if width <= 0 then None", "if width < 0 then None"),
            (
                "Char.code text.source.[cluster.first]",
                "Char.code text.source.[0]",
            ),
            (
                "Some length when length = width",
                "Some length when length <> width",
            ),
            (
                "Utf8.decode text.source cluster.first in",
                "Utf8.decode text.source 0 in",
            ),
            (
                "Some scalar\n    | _ -> None",
                "Some scalar\n    | _ -> Some 0",
            ),
        ];
        [
            ("engines/ocaml/lib/construct.ml", predicates),
            ("engines/ocaml/lib/model.ml", scalars),
            ("engines/ocaml/lib/pipeline.ml", OCAML_DISPLAY_BREAKS),
            ("engines/ocaml/lib/paragraph.ml", OCAML_CLUSTER_ORDINALS),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_formula_predicates_take_classes_from_one_measured_scalar() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-construct-break-callers").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (path, changes) in ocaml_formula_controls() {
            let file = project.join(path);
            let source = fs::read_to_string(&file).expect("input");
            for &(before, after) in changes {
                assert_eq!(source.matches(before).count(), 1, "{before}");
                write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
                let failure = extract("json").expect_err("unverified display formula break");
                assert!(
                    failure.to_string().contains("Failure(\"reader:"),
                    "{after}: {failure}"
                );
            }
            write::file(&file, source.as_bytes()).expect("restore input");
            assert_eq!(extract("json").expect("restored decoder"), original);
        }
    }

    const OCAML_REGULAR_WORK: &[(&str, &str)] = &[
        (
            "then regular_search_work paragraph style candidates",
            "then regular_search_work paragraph style candidates + 1",
        ),
        ("if first >= stop then width", "if first > stop then width"),
        (
            "if sets_nothing_at_line_head paragraph style first then 0",
            "if sets_nothing_at_line_head paragraph style first then 1",
        ),
        (
            "lower (first + 1) stop (width + own)",
            "lower (first + 1) stop (width - own)",
        ),
        (
            "inspect item before rest best (seen + 1)",
            "inspect item before rest best seen",
        ),
        (
            "Num.usub (Num.usub before minimum) available",
            "Num.usub (Num.usub before minimum) (available + 1)",
        ),
        (
            "~line_index:(if start.candidate_offset = 0 then 0 else 1)",
            "~line_index:0",
        ),
        (
            "min best (Num.cadd prior edge.overrun)",
            "min best (Num.cadd prior edge.rest)",
        ),
        (
            "if next < bound then (seen + 1, next)",
            "if next <= bound then (seen + 1, next)",
        ),
        (
            "if next < bound then (seen + 1, next)",
            "if next < bound then (seen, next)",
        ),
        (
            "used > 8_000_000 || index = count",
            "used >= 8_000_000 || index = count",
        ),
        (
            "lower previous (ordinal - 1) width",
            "lower previous ordinal width",
        ),
        (
            "lower (ordinal - 1) ordinal before",
            "lower ordinal ordinal before",
        ),
        (
            "if item.candidate_mandatory || break_is_legal paragraph style item.candidate_offset",
            "if item.candidate_mandatory && break_is_legal paragraph style item.candidate_offset",
        ),
        (
            "inspect item before slots max_int 0",
            "inspect item through slots max_int 0",
        ),
        (
            "Some (item, through, cost)",
            "Some (item, through, cost + 1)",
        ),
        (
            "then [ start ] else start :: slots",
            "then start :: slots else [ start ]",
        ),
        (
            "ordinal through retained (used + charge)",
            "ordinal through retained (used + charge + 1)",
        ),
        (
            "ordinal through (None :: slots) used",
            "ordinal through slots used",
        ),
        (
            "[ Some (candidates.(0), 0, 0) ] 0",
            "[ Some (candidates.(0), 0, 1) ] 0",
        ),
    ];

    fn ocaml_budget_changes() -> [(&'static str, &'static str); 22] {
        [
            (
                "paragraph_search_work paragraph style candidates in",
                "paragraph_search_work paragraph style (Array.sub candidates 0 1) in",
            ),
            (
                "first < stop && (is_line_tab paragraph first",
                "first <= stop && (is_line_tab paragraph first",
            ),
            ("covers_tab (first + 1) stop", "covers_tab (first + 2) stop"),
            (
                "finish = Array.length candidates || used",
                "finish >= Array.length candidates - 1 || used",
            ),
            ("used > 8_000_000 then used", "used > 8_000_001 then used"),
            (
                "covers_tab previous ordinal",
                "covers_tab (previous + 1) ordinal",
            ),
            (
                "then (reached, origins) else (tagged, tagged_origins)",
                "then (reached, origins) else (tagged, tagged_origins + 1)",
            ),
            (
                "item.candidate_mandatory || break_is_legal paragraph style offset",
                "item.candidate_mandatory && break_is_legal paragraph style offset",
            ),
            ("raw = finish - partition", "raw = finish - partition - 1"),
            (
                "reached * (ordinal + constructs) - origins",
                "reached * (ordinal + constructs) + origins",
            ),
            (
                "tabs * (ordinal + 1) - tab_origins",
                "tabs * (ordinal + 2) - tab_origins",
            ),
            (
                "total = used + raw + spans + extra",
                "total = used + raw + spans - extra",
            ),
            (
                "ordinal finish 1 ordinal 0 0 total",
                "ordinal finish 1 ordinal 0 0 used",
            ),
            (
                "(reached + 1) (origins + ordinal)",
                "(reached + 1) (origins + previous)",
            ),
            (
                "partition reached origins tabs tab_origins used",
                "partition reached origins tabs tab_origins (used + 1)",
            ),
            (
                "constructs = 0 && not (covers_tab",
                "constructs = 0 || not (covers_tab",
            ),
            ("visit 1 0 0 1 0 0 0 0", "visit 1 0 0 1 1 0 0 0"),
            (
                "amount > 8_000_000 then raise Transition_limit",
                "amount >= 8_000_000 then raise Transition_limit",
            ),
            ("spend work;", "spend (work + 1);"),
            (
                "if satisfied natural then natural",
                "if not (satisfied natural) then natural",
            ),
            ("spend (work + work);", "spend (work + 0);"),
            (
                "if Array.length bought = Array.length natural && satisfied bought",
                "if Array.length bought <> Array.length natural && satisfied bought",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_paragraph_budget_counts_raw_starts_tabs_and_widow_passes() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-paragraph-budget").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = || typed_json_reader(project, "json");
        let original = extract().expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (path, changes) in [
            ("engines/ocaml/lib/pipeline.ml", &ocaml_budget_changes()[..]),
            ("engines/ocaml/lib/pipeline.ml", OCAML_REGULAR_WORK),
            (
                "engines/ocaml/proto/protocol.ml",
                &[
                    (
                        "Error (\"compose.transition-limit\", (0, String.length paragraph.Paragraph.text.Model.source))",
                        "Error (\"compose.transition-limit\", (1, String.length paragraph.Paragraph.text.Model.source))",
                    ),
                    (
                        "Error (\"compose.transition-limit\",",
                        "Error (\"compose.tab-stop-limit\",",
                    ),
                    (
                        "Result.bind (build_block ~document:false request.body) compose_paragraph",
                        "Result.bind (build_block ~document:false request.body) (fun _ -> Error (\"compose.transition-limit\", (0,0)))",
                    ),
                    (
                        "Result.bind measured compose_paragraph",
                        "Result.bind measured (fun _ -> Error (\"compose.transition-limit\", (0,0)))",
                    ),
                    (
                        "Result.bind input compose_paragraph",
                        "Result.bind input (fun _ -> Error (\"compose.transition-limit\", (0,0)))",
                    ),
                ][..],
            ),
        ] {
            let file = project.join(path);
            let source = fs::read_to_string(&file).expect("input");
            for &(before, after) in changes {
                assert_eq!(source.matches(before).count(), 1, "{before}");
                write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
                let failure = extract().expect_err("unverified paragraph budget");
                assert!(
                    failure.to_string().contains("Failure(\"reader:"),
                    "{after}: {failure}"
                );
            }
            write::file(&file, source.as_bytes()).expect("restore input");
            assert_eq!(extract().expect("restored decoder"), original);
        }
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_paragraph_replies_catch_only_the_break_and_emit_both_endpoints() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-refusal-fields").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(\"id\", Json.String id);\n      (\"response\", response);",
                "(\"id\", Json.String (id ^ version));\n      (\"response\", response);",
            ),
            (
                "(\"spec\", Json.String spec);\n      (\"id\", Json.String id);",
                "(\"spec\", Json.String version);\n      (\"id\", Json.String id);",
            ),
            (
                "let break_inside_construct = \"input.break-inside-construct\"",
                "let break_inside_construct = \"input.break\"",
            ),
            (
                "[ (\"code\", Json.String code); (\"range\", json_of_range range) ]",
                "[ (\"code\", Json.String code); (\"range\", json_of_range (snd range, fst range)) ]",
            ),
            (
                "Json.Array [ Json.of_int first; Json.of_int last ]",
                "Json.Array [ Json.of_int last; Json.of_int first ]",
            ),
            (
                "Error (code, range) -> refusal_response code range",
                "Error (code, range) -> refusal_response (String.trim code) range",
            ),
            (
                "match Result.bind (build_block ~document:false request.body) compose_paragraph with",
                "match Result.bind (build_block ~document:true request.body) compose_paragraph with",
            ),
            (
                "if String.equal request.version document_protocol then document_response",
                "if String.equal request.version protocol then document_response",
            ),
            (
                "wrap request.version ~id:request.id ~response",
                "wrap request.version ~id:request.version ~response",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified refusal fields");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_compact_writer_sorts_keys_recursively_and_quotes_bytes() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-response-bytes").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/json.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            ("String.compare left right", "String.compare right left"),
            ("(name, canonical value)", "(name, value)"),
            (
                "Array (List.map canonical values)",
                "Array (List.rev_map canonical values)",
            ),
            (
                "Buffer.add_string buffer (Int64.to_string number)",
                "Buffer.add_string buffer (Int64.to_string (Int64.abs number))",
            ),
            (
                "index > 0 then Buffer.add_char buffer ',';\n        write buffer item",
                "index > 1 then Buffer.add_char buffer ',';\n        write buffer item",
            ),
            (
                "write_string buffer name;\n        Buffer.add_char buffer ':'",
                "write_string buffer name;\n        Buffer.add_char buffer ','",
            ),
            (
                "| '\\012' -> Buffer.add_string buffer \"\\\\f\"",
                "| '\\012' -> Buffer.add_string buffer \"\\\\t\"",
            ),
            (
                "character when Char.code character < 0x20",
                "character when Char.code character <= 0x20",
            ),
            (
                "Printf.sprintf \"\\\\u%04x\"",
                "Printf.sprintf \"\\\\u%04X\"",
            ),
            (
                "character -> Buffer.add_char buffer character)",
                "character -> Buffer.add_char buffer (Char.lowercase_ascii character))",
            ),
            (
                "  write buffer value;\n  Buffer.contents buffer",
                "  write buffer (Array [value]);\n  Buffer.contents buffer",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified response bytes");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_document_notes_require_the_band_and_measure_the_complete_source() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-note-inputs").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(max 1 (measure - inset)) block",
                "(max 1 (measure + inset)) block",
            ),
            (
                "area note) (items \"notes\")",
                "area note) (items \"tables\")",
            ),
            (
                "let footnotes = List.map (fun note ->",
                "let footnotes = List.rev_map (fun note ->",
            ),
            (
                "side <> String.equal mode \"vertical-rl\"",
                "side = String.equal mode \"vertical-rl\"",
            ),
            ("| Some band -> Some band", "| Some _ -> None"),
            (" -> em <> cell) area", " -> em = cell) area"),
            ("let byte = anchor_offset anchor in", "let byte = 0L in"),
            ("measure mod cell)", "measure mod 1)"),
            (
                "if source_end = 0 then fail \"line %d: %s\" number invalid",
                "if source_end < 0 then fail \"line %d: %s\" number invalid",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified note inputs");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_document_attachments_require_valid_marks_weights_and_row_groups() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-document-attachments").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "| None -> 2, 1\n    | Some pair -> range_of_json",
                "| None -> 1, 2\n    | Some pair -> range_of_json",
            ),
            (
                "let pictures = List.map (fun picture ->",
                "let pictures = List.rev_map (fun picture ->",
            ),
            (
                "Option.is_none plan then fail \"line %d: a table requires a page\"",
                "Option.is_some plan then fail \"line %d: a table requires a page\"",
            ),
            ("min inside outside <= 0", "min inside outside < 0"),
            (
                "~default:9 (Option.map (integer \"minimum_cells\")",
                "~default:8 (Option.map (integer \"minimum_cells\")",
            ),
            (
                "\"gap\") (object_field \"wrap\" opts \"gap\")",
                "\"gap\") (object_field \"wrap\" opts \"side\")",
            ),
            (
                "List.fold_left (fun depth item -> depth + positive item)",
                "List.fold_left (fun depth item -> depth - positive item)",
            ),
            (
                "if List.is_empty data_rows then",
                "if not (List.is_empty data_rows) then",
            ),
            (
                "choice \"repeat_header\" \"page\" \"every\"",
                "choice \"repeat_header\" \"every\" \"page\"",
            ),
            (
                "choice \"split_rule\" \"continuation\" \"both\"",
                "choice \"split_rule\" \"both\" \"continuation\"",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified illustration and table fields");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_document_marks_use_each_earlier_body_and_full_byte_offset() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-document-marks").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "Block_ids.cardinal (Block_ids.of_list ids) <> List.length ids",
                "Block_ids.cardinal (Block_ids.of_list ids) > List.length ids",
            ),
            ("is_heading h) paragraphs", "is_endnote h) paragraphs"),
            (
                "valid_marks mode paragraphs footnotes pictures tables;",
                "valid_marks mode (List.rev paragraphs) footnotes pictures tables;",
            ),
            (
                "Source_offsets.add (Int64.of_int first) acc",
                "Source_offsets.add (Int64.of_int (first+1)) acc",
            ),
            (
                "Source_offsets.mem note.anchor_byte seen",
                "Source_offsets.mem 0L seen",
            ),
            (
                "By_id.find_opt pic.paragraph_id anchors",
                "By_id.find_opt pic.picture_id anchors",
            ),
            (
                "Source_offsets.mem item.mark_byte seen",
                "Source_offsets.mem 0L seen",
            ),
            (
                "Source_offsets.mem mark.byte seen",
                "Source_offsets.mem (Int64.succ mark.byte) seen",
            ),
            (
                "if mark.parallel then \"parallel note\" else if String.equal mode",
                "if not mark.parallel then \"parallel note\" else if String.equal mode",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified document references");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_builders_keep_refusals_and_validate_before_pagination() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-document-preflight").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "match paragraph_of_json ~document request with",
                "match paragraph_of_json ~document:(not document) request with",
            ),
            (
                "Paragraph.Break_inside_construct offset -> Error (break_inside_construct, (offset, offset))",
                "Paragraph.Break_inside_construct offset -> Error (break_inside_construct, (offset, offset + 1))",
            ),
            (
                "(heading, length, build_block ~document:true request)",
                "(heading, length + 1, build_block ~document:true request)",
            ),
            (
                "id, mark, build_block ~document:true request) footnotes",
                "id, mark, build_block ~document:false request) footnotes",
            ),
            (
                "id, mark, build_block ~document:true request) footnotes",
                "id, mark, build_block ~document:true request) (List.rev footnotes)",
            ),
            (
                "Array.length paragraph.Paragraph.constructs > 4096",
                "Array.length paragraph.Paragraph.constructs >= 4096",
            ),
            (
                "Array.length paragraph.Paragraph.tab_stops > 4096",
                "Array.length paragraph.Paragraph.tab_stops >= 4096",
            ),
            (
                "Error (\"compose.construct-limit\", range)",
                "Error (\"compose.tab-stop-limit\", range)",
            ),
            (
                "let range = (0, String.length paragraph.Paragraph.text.Model.source)",
                "let range = (1, String.length paragraph.Paragraph.text.Model.source)",
            ),
            (
                "Some page when not (List.is_empty paragraphs)",
                "Some page when List.is_empty paragraphs",
            ),
            (
                "paginated_response page grid paragraphs pictures footnotes tables",
                "paginated_response page grid paragraphs pictures (List.rev footnotes) tables",
            ),
            (
                "| None | Some _ -> continuous [] [] paragraphs",
                "| None | Some _ -> continuous [] [] (List.rev paragraphs)",
            ),
            ("label_pages plan response\n", "label_pages None response\n"),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified document validation and routing");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_continuous_layout_preserves_names_refusal_offsets_and_order() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-continuous-document").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(\"block_id\", Json.String id); (key, item)",
                "(\"block_id\", Json.String (String.trim id)); (key, item)",
            ),
            (
                "(\"diagnostics\", Json.Array (List.rev notes));\n                    (\"lines\", Json.Array (List.rev lines))",
                "(\"diagnostics\", Json.Array (List.rev notes));\n                    (\"lines\", Json.Array lines)",
            ),
            (
                "(\"range\", json_of_range range) ]) ]\n      | Ok layout ->",
                "(\"range\", json_of_range (snd range, fst range)) ]) ]\n      | Ok layout ->",
            ),
            (
                "tag id \"line\" (json_of_line one)",
                "tag id \"diagnostic\" (json_of_line one)",
            ),
            (
                "tag id \"diagnostic\" (json_of_diagnostic note)",
                "tag id \"line\" (json_of_diagnostic note)",
            ),
            (
                "notes layout.Layout.diagnostics in\n        continuous rows reports rest",
                "notes (List.rev layout.Layout.diagnostics) in\n        continuous rows reports rest",
            ),
            (
                "      continuous rows reports rest",
                "      continuous reports rows rest",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified continuous document responses");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_paragraph_output_projects_every_placement_and_line_in_order() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-paragraph-output").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(\"lines\", Json.Array lines); (\"diagnostics\", Json.Array diagnostics)",
                "(\"lines\", Json.Array diagnostics); (\"diagnostics\", Json.Array lines)",
            ),
            (
                "~lines:(List.map json_of_line layout.Layout.lines)",
                "~lines:(List.rev_map json_of_line layout.Layout.lines)",
            ),
            (
                "Json.of_int line.Layout.inline_origin",
                "Json.of_int line.Layout.block_origin",
            ),
            (
                "Json.of_int placement.Layout.advance",
                "Json.of_int placement.Layout.block",
            ),
            (
                "\"cluster\", Json.of_int ordinal",
                "\"construct\", Json.of_int ordinal",
            ),
            ("Utf8.of_scalar scalar)", "Utf8.of_scalar (scalar + 1))"),
            (
                "if trim.Layout.trim_before then \"before\" else \"after\"",
                "if trim.Layout.trim_before then \"after\" else \"before\"",
            ),
            (
                "\"jlreq\", Json.String diagnostic.Layout.jlreq",
                "\"jlreq\", Json.String diagnostic.Layout.code",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified paragraph output");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_page_preparation_checks_the_span_and_retains_both_refusal_endpoints() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-page-admission").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "breadth + Option.value ~default:0 requested <= grid.columns",
                "breadth + Option.value ~default:0 requested < grid.columns",
            ),
            (
                "| Some (Heading group) -> group.across",
                "| Some (Heading group) -> (ignore group.across; None)",
            ),
            (
                "Some (Heading _ | Shared _) -> true | Some (Endnote _) | None -> false",
                "Some (Heading _) -> true | Some (Shared _ | Endnote _) | None -> false",
            ),
            (
                "(key,(_,_,Error (code,range)))::_ -> Error (refuse key code range)",
                "(key,(_,_,Error (code,range)))::_ -> Error (refuse key code (fst range,fst range))",
            ),
            (
                "is_heading heading && (length = 0 || not (fits_columns grid heading))",
                "is_heading heading && (length = 0 && not (fits_columns grid heading))",
            ),
            (
                "Error (refuse key \"layout.heading-does-not-fit\" (0,length))",
                "Error (refuse key \"layout.heading-does-not-fit\" (0,0))",
            ),
            (
                "else prepare ((key,heading,paragraph,style,ordered)::acc) rest",
                "else prepare ((key,heading,paragraph,style,ordered)::acc) (List.rev rest)",
            ),
            (
                "(match register By_id.empty [] footnotes with",
                "(match register By_id.empty [] (List.rev footnotes) with",
            ),
            (
                "| Error (code,range) -> Error (refuse key code range)",
                "| Error (code,range) -> Error (refuse key code (snd range,snd range))",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified body and note refusal order");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_note_registration_keeps_anchor_order_and_restores_reports_before_placement() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-note-registration").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "By_id.map (List.stable_sort (fun (a,_) (b,_) -> compare a b)) entries",
                "By_id.map (List.stable_sort (fun (a,_) (b,_) -> compare b a)) entries",
            ),
            (
                "Option.value ~default:[] (By_id.find_opt key sorted)) paragraphs",
                "Option.value ~default:[] (By_id.find_opt key sorted)) (List.rev paragraphs)",
            ),
            (
                "Option.value ~default:[] (By_id.find_opt key sorted)",
                "List.rev (Option.value ~default:[] (By_id.find_opt key sorted))",
            ),
            (
                "let band,lines = List.partition is_parallel lines",
                "let band,lines = List.partition (fun item -> not (is_parallel item)) lines",
            ),
            (
                "match List.filter (fun row -> not (is_parallel row)) items with",
                "match List.filter is_parallel items with",
            ),
            (
                "Ok (ordinary,List.map snd band,List.rev reports)",
                "Ok (ordinary,List.map snd band,reports)",
            ),
            (
                "Ok (ordinary,List.map snd band,List.rev reports)",
                "Ok (ordinary,List.rev_map snd band,List.rev reports)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified note registration");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_note_depth_uses_the_last_baseline_and_rounds_the_half_line_up() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-note-depth").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "let column_depth grid = (grid.capacity - 1) * grid.line_step + grid.em",
                "let column_depth grid = grid.capacity * grid.line_step + grid.em",
            ),
            (
                "let column_depth grid = (grid.capacity - 1) * grid.line_step + grid.em",
                "let column_depth grid = (grid.capacity - 1) * grid.line_step + grid.line_step",
            ),
            (
                "let depth = one.Layout.block_extent in depth + (depth+1)/2",
                "let depth = one.Layout.block_extent in depth + depth/2",
            ),
            (
                "depth + (depth+1)/2 + (if first then 2 else 0)",
                "depth + (depth+1)/2 + (if first then 0 else 2)",
            ),
            (
                "row.mark.inset >= grid.measure || note_depth true",
                "row.mark.inset > grid.measure || note_depth true",
            ),
            (
                "note_depth true row.item > column_depth grid",
                "note_depth true row.item >= column_depth grid",
            ),
            (
                "row.item.Layout.block_extent > column_depth grid) band",
                "row.item.Layout.block_extent >= column_depth grid) band",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified note depth");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_table_checks_reject_the_first_inseparable_group_before_search() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-table-admission").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "item.width > grid.measure ||",
                "item.width >= grid.measure ||",
            ),
            (
                "By_id.mem item.reference headings ||",
                "not (By_id.mem item.reference headings) ||",
            ),
            (
                "List.exists (fun height -> height > column_depth grid)",
                "List.for_all (fun height -> height > column_depth grid)",
            ),
            (
                "item.caption + item.header + first > column_depth grid",
                "item.header + item.header + first > column_depth grid",
            ),
            (
                "List.find_opt invalid_table tables",
                "List.find_opt invalid_table (List.rev tables)",
            ),
            (
                "Some item -> refuse item.table_id \"layout.table-does-not-fit\" (0,0)",
                "Some item -> refuse item.table_id \"layout.table-does-not-fit\" (0,1)",
            ),
            (
                "match page_search grid sources registrations tables with",
                "match page_search grid sources registrations [] with",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified table admission");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_page_failure_uses_the_index_and_source_range_from_the_search() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-reached-block").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "Error (_,Some id) -> refuse id \"layout.table-does-not-fit\" (0,0)",
                "Error (_,Some id) -> refuse id \"layout.table-does-not-fit\" (0,1)",
            ),
            (
                "let key,heading,paragraph,_,_ = sources.(index) in",
                "let key,heading,paragraph,_,_ = sources.(index+1) in",
            ),
            (
                "let code = if is_heading heading then \"layout.heading-does-not-fit\"",
                "let code = if is_endnote heading then \"layout.heading-does-not-fit\"",
            ),
            (
                "refuse key code (0,String.length paragraph.Paragraph.text.Model.source)",
                "refuse key code (1,String.length paragraph.Paragraph.text.Model.source)",
            ),
            (
                "refuse key code (0,String.length paragraph.Paragraph.text.Model.source)",
                "refuse key code (0,String.length (key ^ paragraph.Paragraph.text.Model.source))",
            ),
            (
                "refuse key code (0,String.length paragraph.Paragraph.text.Model.source)",
                "refuse code key (0,String.length paragraph.Paragraph.text.Model.source)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified page search refusal");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_page_extension_checks_the_immediate_nonempty_body() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-heading-pair").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "if shared heading && not paired then () else",
                "if shared heading && paired then () else",
            ),
            (
                "let paired = source+1 < count",
                "let paired = source+1 <= count",
            ),
            (
                "let _,role,body,_,_ = inputs.(source+1) in",
                "let _,role,body,_,_ = inputs.(source) in",
            ),
            (
                "Option.is_none role && String.length body.Paragraph.text.Model.source > 0",
                "Option.is_some role && String.length body.Paragraph.text.Model.source > 0",
            ),
            (
                "String.length body.Paragraph.text.Model.source > 0) in",
                "String.length body.Paragraph.text.Model.source >= 0) in",
            ),
            (
                "let label,heading,paragraph,style,pictures = inputs.(source) in",
                "let label,heading,paragraph,style,pictures = inputs.(0) in",
            ),
            (
                "Option.iter extend (List.find_opt (fun (cost,_) -> cost = price) paths)",
                "Option.iter extend (List.find_opt (fun (cost,_) -> cost <> price) paths)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified heading pairing");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_table_failures_keep_the_original_identifier_at_the_last_line() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-failed-table-choice").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "failure := max !failure (Some (source,index,rank,key))",
                "failure := min !failure (Some (source,index,rank,key))",
            ),
            (
                "when source = i && start = j -> Some key",
                "when source = i && start <> j -> Some key",
            ),
            (
                "acc) By_id.empty (List.rev tables)",
                "acc) By_id.empty tables",
            ),
            (
                "fun index table -> index,table",
                "fun index table -> index+1,table",
            ),
            (
                "if offset < cut.slice_start || offset >= cut.slice_end then current",
                "if offset < cut.slice_start || offset > cut.slice_end then current",
            ),
            (
                "blocked rank item.table_id; None",
                "blocked rank item.reference; None",
            ),
            (
                "release_tables grid columns tabular (blocked source index)",
                "release_tables grid columns tabular (blocked index source)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified failed table selection");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_pagination_rejects_the_first_oversize_illustration_before_blocks() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-illustration-refusals").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "pic.dimensions.Model.inline > grid.measure ||",
                "pic.dimensions.Model.inline >= grid.measure ||",
            ),
            (
                "pic.dimensions.Model.block > (grid.capacity - 1) * grid.line_step + grid.em",
                "pic.dimensions.Model.block > grid.capacity * grid.line_step + grid.em",
            ),
            (
                "By_id.mem pic.paragraph_id headings)) pictures in",
                "By_id.mem pic.paragraph_id headings)) (List.rev pictures) in",
            ),
            (
                "match invalid, paragraphs with",
                "match invalid, List.rev paragraphs with",
            ),
            (
                "| Some pic,_ -> refuse pic.picture_id \"layout.illustration-does-not-fit\" (0,0)",
                "| Some pic,_ -> refuse pic.picture_id \"layout.illustration-does-not-fit\" (0,1)",
            ),
            (
                "if Option.is_some group then By_id.add key () acc else acc) By_id.empty paragraphs",
                "if Option.is_none group then By_id.add key () acc else acc) By_id.empty paragraphs",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified illustration refusal order");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_measurements_keep_the_ranges_overrides_and_role_table() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-measured-clusters").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "Model.advance = non_negative \"a cluster's advance\"",
                "Model.advance = integer \"a cluster's advance\"",
            ),
            (
                "| \"digit-group-separator\" -> Model.Digit_group_separator",
                "| \"digit-group-separator\" -> Model.Decimal_point",
            ),
            (
                "let first, last = range_field \"cluster\" value \"range\"",
                "let first, last = range_field \"cluster\" value \"frame\"",
            ),
            (
                "| Some frame -> Some (frame_of_string \"a cluster\" frame)",
                "| Some frame -> Some (frame_of_string \"a cluster\" (String.trim frame))",
            ),
            (
                "non_negative (what ^ \"'s end\") last",
                "non_negative (what ^ \"'s end\") (max first last)",
            ),
            (
                "measured_fields ~document:false request.body",
                "measured_fields ~document:true request.body",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            assert!(
                extract("json")
                    .expect_err("unverified measured cluster fields")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler"]
    fn typed_documents_pass_the_selected_measure_through_the_block_readers() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-document-measure").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("document");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "if width < 2 then fail \"invalid column span\"",
                "if width < 1 then fail \"invalid column span\"",
            ),
            ("indent <> 1 && indent <> 2", "indent <> 1 && indent <> 3"),
            (
                "let cut = String.equal kind \"cut-in-heading\"",
                "let cut = String.equal kind \"run-in-heading\"",
            ),
            (
                "(\"line_extent\", Json.of_int measure) :: (\"writing_mode\", Json.String mode) :: fields",
                "(\"line_extent\", Json.of_int (measure + 1)) :: (\"writing_mode\", Json.String mode) :: fields",
            ),
            (
                "let key = string_field \"block\" value \"id\"",
                "let key = string_field \"block\" value \"kind\"",
            ),
            (
                "Json.has \"page\" body, Json.has \"line_extent\" body",
                "Json.has \"page\" body, Json.has \"blocks\" body",
            ),
            (
                "if extent <= 0 then fail \"invalid line extent\"",
                "if extent < 0 then fail \"invalid line extent\"",
            ),
            (
                "array_field \"document\" body \"blocks\"",
                "array_field \"document\" body \"notes\"",
            ),
            (
                "List.map (document_block number mode measure) blocks",
                "List.map (document_block number mode 0) blocks",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes())
                .expect("change page reader");
            assert!(
                extract("json")
                    .expect_err("unverified document measure")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn typed_page_geometry_preserves_the_axes_line_limits_and_running_heads() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-page-geometry").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("page geometry");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = ocaml_geometry_changes();
        for (before, after) in changes.into_iter().chain(ocaml_copy_changes()) {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes())
                .expect("change page reader");
            assert!(
                extract("json")
                    .expect_err("unverified page geometry")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let direction = extract("page-direction").expect("axes");
        assert_eq!(direction, "page-direction\t0\n");
        let page_reader = crate::reader_proof::Reader::OcamlPage;
        page_reader
            .check(project, &direction, crate::reader_proof::Outcome::Accepted)
            .expect("prove the page axis selection");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse axes");
        let flipped = extract("page-direction").expect("reversed axes");
        assert_eq!(flipped, "page-direction\t1\n");
        page_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed selection");
        write::file(&file, source.as_bytes()).expect("restore axes");
        let restored = extract("page-direction").expect("restored axes");
        assert_eq!(restored, direction);
        page_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored selection");
    }

    fn ocaml_grid_changes() -> [(&'static str, &'static str); 14] {
        [
            (
                "Expected.raw row \"column\" < Int64.of_int layout.columns",
                "Expected.raw row \"column\" <= Int64.of_int layout.columns",
            ),
            (
                "Expected.raw row \"column\" < Int64.of_int layout.columns",
                "Expected.raw row \"page\" < Int64.of_int layout.columns",
            ),
            (
                "Expected.raw row \"column\" < Int64.of_int layout.columns",
                "Expected.raw row \"column\" < Int64.of_int layout.capacity",
            ),
            (
                "Expected.raw row \"column\" < Int64.of_int layout.columns",
                "Expected.raw row \"column\" > Int64.of_int layout.columns",
            ),
            (
                "if Json.has \"page\" body then\n          try",
                "if Json.has \"grid\" body then\n          try",
            ),
            (
                "let _, actual, page = page_geometry body",
                "let _, actual, page = page_geometry envelope",
            ),
            (
                "Json.canonical grid = Json.canonical actual",
                "Json.canonical grid <> Json.canonical actual",
            ),
            (
                "Json.canonical grid = Json.canonical actual",
                "Json.canonical result = Json.canonical actual",
            ),
            (
                "&& Option.fold ~none:true ~some:(fun layout -> List.for_all",
                "|| Option.fold ~none:true ~some:(fun layout -> List.for_all",
            ),
            (
                "~none:true ~some:(fun layout -> List.for_all",
                "~none:false ~some:(fun layout -> List.for_all",
            ),
            (
                "List.for_all (fits layout) rows",
                "List.exists (fits layout) rows",
            ),
            (
                "with Invalid _ -> true\n        else Json.is_null grid",
                "with Invalid _ -> false\n        else Json.is_null grid",
            ),
            (
                "else Json.is_null grid\n      in",
                "else Json.is_null body\n      in",
            ),
            (
                "else Expected.document matches_grid result",
                "else Expected.document matches_grid body",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn typed_document_checks_compare_the_saved_grid_and_limit_each_column() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-grid").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("grid reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let limit = extract("column-limit").expect("column comparison");
        assert_eq!(limit, "column-limit\t0\n");
        let changes = ocaml_grid_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let limit_reader = crate::reader_proof::Reader::OcamlColumn;
        limit_reader
            .check(project, &limit, crate::reader_proof::Outcome::Accepted)
            .expect("prove the limit predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse limit");
        let flipped = extract("column-limit").expect("reversed limit");
        assert_eq!(flipped, "column-limit\t1\n");
        limit_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed limit predicate");
        write::file(&file, source.as_bytes()).expect("restore limit");
        let restored = extract("column-limit").expect("restored predicate");
        assert_eq!(restored, limit);
        limit_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    fn ocaml_note_row_changes() -> [(&'static str, &'static str); 20] {
        [
            (
                "if moved then separator side row data rule else Json.is_null rule",
                "if not moved then separator side row data rule else Json.is_null rule",
            ),
            ("raw rule \"x\" >= Int64.add", "raw rule \"x\" > Int64.add"),
            (
                "Int64.add (raw rule \"y\") (raw rule \"thickness\") <= raw row \"y\"",
                "Int64.add (raw rule \"y\") (raw rule \"thickness\") < raw row \"y\"",
            ),
            ("Json.is_null part.after", "not (Json.is_null part.after)"),
            (
                "let width = optional_length \"measure\"",
                "let width = optional_length \"width\"",
            ),
            ("fun p -> p.at <> here", "fun p -> p.at = here"),
            (
                "let prior = if band then parallel else if is_endnote then ending else margin",
                "let prior = if band then parallel else if is_endnote then margin else ending",
            ),
            ("not (Keys.mem key ids));", "not (Keys.mem key body));"),
            (
                "Marks.add (key, fst (pair cluster \"range\"))",
                "Marks.add (key, snd (pair cluster \"range\"))",
            ),
            (
                "Keys.add key body, ids, margin, None",
                "Keys.add key body, ids, margin, ending",
            ),
            (
                "count note (if is_endnote || band then 3 else 4)",
                "count note (if is_endnote || band then 4 else 3)",
            ),
            (
                "require (width = 1 && elsewhere margin)",
                "require (width = 1 && elsewhere ending)",
            ),
            ("Bool.equal p.side side", "Bool.equal p.side (not side)"),
            (
                "positive (field data \"block_extent\") &&",
                "length (field data \"block_extent\") &&",
            ),
            (
                "Some p when String.equal p.key key",
                "Some p when not (String.equal p.key key)",
            ),
            ("p.last = first", "p.last = last"),
            (
                "before = (if moved then p.at else Json.Null)",
                "before = (if moved then here else Json.Null)",
            ),
            ("Marks.mem anchor marks", "not (Marks.mem anchor marks)"),
            (
                "if is_endnote || band then margin else piece",
                "if is_endnote || band then piece else margin",
            ),
            (
                "Keys.add key ids, (if is_endnote",
                "Keys.add key body, (if is_endnote",
            ),
        ]
    }

    fn ocaml_parallel_link_changes() -> [(&'static str, &'static str); 6] {
        [
            ("Int64.rem page 2L = 0L", "Int64.rem page 2L = 1L"),
            (
                "Pending.add (Int64.add page 1L, anchor)",
                "Pending.add (Int64.add page 2L, anchor)",
            ),
            ("Pending.remove (page, (key,", "Pending.add (page, (key,"),
            (
                "closed_part parallel && Pending.is_empty pending",
                "closed_part parallel || Pending.is_empty pending",
            ),
            (
                "if band then piece else parallel",
                "if band then parallel else piece",
            ),
            (
                "width = 1 && positive (field data \"block_extent\")",
                "width = 1 && length (field data \"block_extent\")",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn typed_note_rows_keep_the_fields_mark_and_both_pending_channels() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-note-row").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("note row reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = ocaml_note_row_changes();
        for (before, after) in changes.into_iter().chain(ocaml_parallel_link_changes()) {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let separator_reader = crate::reader_proof::Reader::OcamlSeparator;
        let separator = extract("first-separator").expect("separator");
        assert_eq!(separator, "first-separator\t0\n");
        separator_reader
            .check(project, &separator, crate::reader_proof::Outcome::Accepted)
            .expect("prove the separator predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse separator");
        let flipped = extract("first-separator").expect("reversed separator");
        assert_eq!(flipped, "first-separator\t1\n");
        separator_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed separator predicate");
        write::file(&file, source.as_bytes()).expect("restore separator");
        let restored = extract("first-separator").expect("restored predicate");
        assert_eq!(restored, separator);
        separator_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn the_typed_refusal_checks_the_reason_and_both_document_offsets() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-refusal").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("refusal reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = ocaml_refusal_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            let error = extract("json").expect_err("unverified recorded predicate");
            assert!(
                error.to_string().contains("Failure(\"reader:"),
                "{after}: {error}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let heading_reader = crate::reader_proof::Reader::OcamlHeading;
        let heading = extract("heading-start").expect("heading start comparison");
        assert_eq!(heading, "heading-start\t0\n");
        heading_reader
            .check(project, &heading, crate::reader_proof::Outcome::Accepted)
            .expect("prove the heading predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse start");
        let flipped = extract("heading-start").expect("reversed heading");
        assert_eq!(flipped, "heading-start\t1\n");
        heading_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed heading predicate");
        write::file(&file, source.as_bytes()).expect("restore heading");
        let restored = extract("heading-start").expect("restored predicate");
        assert_eq!(restored, heading);
        heading_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn the_typed_paragraph_checks_each_field_and_interprets_the_width() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-paragraph").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = |mode| typed_json_reader(project, mode);
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let source = fs::read_to_string(&file).expect("paragraph reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = ocaml_paragraph_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let width_reader = crate::reader_proof::Reader::OcamlLine;
        let width = extract("line-width").expect("width predicate");
        assert_eq!(width, "line-width\t0\n");
        width_reader
            .check(project, &width, crate::reader_proof::Outcome::Accepted)
            .expect("prove the width predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("exclude zero");
        let flipped = extract("line-width").expect("positive width");
        assert_eq!(flipped, "line-width\t1\n");
        width_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the positive width predicate");
        write::file(&file, source.as_bytes()).expect("restore width");
        let restored = extract("line-width").expect("restored predicate");
        assert_eq!(restored, width);
        width_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn the_typed_envelope_retains_member_reads_and_metadata_checks() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-envelope").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let file = project.join("engines/ocaml/proto/protocol.ml");
        let json = project.join("engines/ocaml/proto/json.ml");
        let source = fs::read_to_string(&file).expect("envelope");
        let members = fs::read_to_string(&json).expect("member operations");
        let extract = |mode| typed_json_reader(project, mode);
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let reject = |path: &std::path::Path, text: &str, before: &str, after: &str| {
            assert_eq!(text.matches(before).count(), 1, "{before}");
            write::file(path, text.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked envelope");
            assert!(
                failure.to_string().contains("Failure(\"reader:"),
                "{after}: {failure}"
            );
        };
        for (before, after) in ocaml_header_changes()
            .into_iter()
            .chain(ocaml_suite_changes())
        {
            reject(&file, &source, before, after);
        }
        write::file(&file, source.as_bytes()).expect("restore envelope");
        for (before, after) in ocaml_member_changes() {
            reject(&json, &members, before, after);
        }
        write::file(&json, members.as_bytes()).expect("restore member operations");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let pair = extract("metadata").expect("field presence comparison");
        assert_eq!(pair, "metadata\t1\n");
        let reader = crate::reader_proof::Reader::OcamlPair;
        reader
            .check(project, &pair, crate::reader_proof::Outcome::Accepted)
            .expect("prove the paired rejection");
        let test = "List.mem \"expected\" names <> List.mem \"rules\" names";
        assert_eq!(source.matches(test).count(), 1);
        write::file(
            &file,
            source.replace(test, &test.replace("<>", "=")).as_bytes(),
        )
        .expect("reverse comparison");
        let flipped = extract("metadata").expect("reversed comparison");
        assert_eq!(flipped, "metadata\t0\n");
        reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reversing inequality must break the proof");
        write::file(&file, source.as_bytes()).expect("restore comparison");
        let restored = extract("metadata").expect("restored comparison");
        assert_eq!(restored, pair);
        reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored rejection");
    }

    fn ocaml_number_changes() -> [(&'static str, &'static str); 15] {
        [
            ("stop - start <= 20 then", "stop - start <= 19 then"),
            ("reader.at = stop && stop", "reader.at >= stop && stop"),
            (
                "String.sub reader.text start (stop - start)",
                "String.sub reader.text start (stop - start - 1)",
            ),
            ("reader.outside <- true", "reader.outside <- false"),
            (
                "Some value -> Int value",
                "Some value -> Int (Int64.succ value)",
            ),
            ("c >= '0' && c <= '9'", "c >= '0' && c < '9'"),
            ("reader.at = start then fail", "reader.at < start then fail"),
            (
                "if peek reader = Some '-' then",
                "if peek reader = Some '+' then",
            ),
            (
                "if peek reader = Some '0' then",
                "if peek reader = Some '1' then",
            ),
            (
                "if peek reader = Some '.' then",
                "if peek reader = Some ',' then",
            ),
            ("Some ('e' | 'E') ->", "Some ('e' | 'F') ->"),
            ("Some ('-' | '+') -> advance", "Some ('-' | '*') -> advance"),
            (
                "reader.at + width <= String.length",
                "reader.at + width < String.length",
            ),
            (
                "(String.sub reader.text reader.at width) word",
                "(String.sub reader.text reader.at width) (String.uppercase_ascii word)",
            ),
            (
                "reader.at <- reader.at + width;",
                "reader.at <- reader.at + width - 1;",
            ),
        ]
    }

    fn ocaml_value_changes() -> [(&'static str, &'static str); 18] {
        [
            (
                "reader.at < String.length reader.text then Some",
                "reader.at <= String.length reader.text then Some",
            ),
            ("reader.at <- reader.at + 1", "reader.at <- reader.at + 2"),
            (
                "Some character -> is_space character",
                "Some character -> not (is_space character)",
            ),
            (
                "Some found when found = character",
                "Some found when found <> character",
            ),
            (
                "Some ('{' | '[') when depth = 0",
                "Some ('{' | '[') when depth = 1",
            ),
            ("read_object reader (depth - 1)", "read_object reader depth"),
            ("read_array reader (depth - 1)", "read_array reader depth"),
            (
                "literal reader \"true\" (Bool true)",
                "literal reader \"true\" (Bool false)",
            ),
            ("Some ('-' | '0' .. '9')", "Some ('-' | '0' .. '8')"),
            (
                "read_value reader depth :: !items",
                "read_value reader (depth + 1) :: !items",
            ),
            (
                "Array (List.rev !items)",
                "Array (List.rev (List.rev !items))",
            ),
            ("Hashtbl.mem names name then", "Hashtbl.mem names \"\" then"),
            ("reader.repeated <- true", "reader.repeated <- false"),
            ("Hashtbl.add names name ()", "Hashtbl.add names \"\" ()"),
            ("expect reader ':';", "expect reader ';';"),
            (
                "let value = read_value reader depth in",
                "let value = read_value reader (depth + 1) in",
            ),
            (
                "fields := (name, value) :: !fields",
                "fields := (name, value) :: []",
            ),
            (
                "Object (List.rev !fields)",
                "Object (List.rev (List.rev !fields))",
            ),
        ]
    }

    fn ocaml_string_changes() -> [(&'static str, &'static str); 16] {
        [
            ("expect reader '\"';", "expect reader '!';"),
            ("value <= Char.code '9' then", "value < Char.code '9' then"),
            ("value <= Char.code 'f' then", "value < Char.code 'f' then"),
            ("value <= Char.code 'F' then", "value < Char.code 'F' then"),
            ("(a lsl 12) lor (b lsl 8)", "(a lsl 11) lor (b lsl 8)"),
            ("code < 0x80 then", "code <= 0x80 then"),
            ("0xC0 lor (code lsr 6)", "0xC0 lor (code lsr 7)"),
            ("0xE0 lor (code lsr 12)", "0xE0 lor (code lsr 11)"),
            ("0xF0 lor (code lsr 18)", "0xF0 lor (code lsr 17)"),
            (
                "'f' -> Buffer.add_char buffer '\\012'",
                "'f' -> Buffer.add_char buffer '\\013'",
            ),
            (
                "first >= 0xD800 && first <= 0xDBFF",
                "first >= 0xD800 && first < 0xDBFF",
            ),
            (
                "second < 0xDC00 || second > 0xDFFF",
                "second <= 0xDC00 || second > 0xDFFF",
            ),
            ("((first - 0xD800) lsl 10)", "((first - 0xD800) lsl 11)"),
            (
                "first >= 0xDC00 && first <= 0xDFFF",
                "first > 0xDC00 && first <= 0xDFFF",
            ),
            (
                "Char.code character < 0x20 then",
                "Char.code character <= 0x20 then",
            ),
            (
                "Buffer.add_char buffer character;\n      advance reader",
                "Buffer.add_char buffer 'x';\n      advance reader",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn the_typed_cursor_checks_every_value_and_decimal_conversion() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-grammar").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let file = project.join("engines/ocaml/proto/json.ml");
        let source = fs::read_to_string(&file).expect("reader");
        let extract = |mode| typed_json_reader(project, mode);
        let original = extract("json").expect("typed JSON parser");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in ocaml_number_changes()
            .into_iter()
            .chain(ocaml_value_changes())
            .chain(ocaml_string_changes())
        {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change parser");
            assert!(
                extract("json")
                    .expect_err("unchecked grammar")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore grammar");
        assert_eq!(extract("json").expect("restored grammar"), original);
        let program = extract("decimal").expect("integer token limit");
        assert_eq!(program, "decimal\t20\n");
        let reader = crate::reader_proof::Reader::OcamlWidth;
        reader
            .check(project, &program, crate::reader_proof::Outcome::Accepted)
            .expect("prove decimal conversion");
        let (before, after) = ocaml_number_changes()[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reduce token width");
        let short = extract("decimal").expect("changed token width");
        assert_eq!(short, "decimal\t19\n");
        reader
            .check(
                project,
                &short,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("minimum integer no longer fits");
        write::file(&file, source.as_bytes()).expect("restore width");
        let restored = extract("decimal").expect("restored token width");
        assert_eq!(restored, program);
        reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove restored token bound");
    }

    fn ocaml_json_changes() -> [(&'static str, &'static str); 11] {
        [
            ("text; at = 0; repeated", "text; at = 1; repeated"),
            (
                "repeated = false; outside = false",
                "repeated = true; outside = false",
            ),
            ("read_value reader 127", "read_value {reader with at=0} 127"),
            (
                "skip_space reader;\n      if reader.at",
                "skip_space {reader with at=0};\n      if reader.at",
            ),
            (
                "reader.at <> String.length text",
                "reader.at > String.length text",
            ),
            ("with Invalid _ -> fail", "with _ -> fail"),
            ("invalid JSON\" number", "invalid JSON\" 1"),
            (
                "if reader.repeated then",
                "if reader.repeated || reader.outside then",
            ),
            ("if reader.outside then", "if not reader.outside then"),
            (
                "expected a protocol integer\" number",
                "expected a number\" number",
            ),
            (
                "integer\" number;\n  value",
                "integer\" number;\n  Array [value]",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned OCaml compiler and Lean"]
    fn the_typed_json_reader_reports_only_the_first_failed_check() {
        use crate::reader_proof::{Outcome, Reader};

        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("ocaml-json").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        super::prepare_ocaml(project).expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let file = project.join("engines/ocaml/proto/json.ml");
        let source = fs::read_to_string(&file).expect("reader");
        let extract = || typed_json_reader(project, "json");
        let original = extract().expect("resolved checks in the JSON parser");
        let reader = Reader::OcamlJson;
        reader
            .check(project, &original, Outcome::Accepted)
            .expect("prove JSON order");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in ocaml_json_changes() {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("alter check");
            assert!(
                extract()
                    .expect_err("unsupported guard")
                    .to_string()
                    .contains("Failure(\"reader:"),
                "{after}"
            );
        }
        let keys =
            "if reader.repeated then fail \"line %d: object key appears more than once\" number;";
        let numbers =
            "if reader.outside then fail \"line %d: expected a protocol integer\" number;";
        let both = format!("{keys}\n  {numbers}");
        let reversed = format!("{numbers}\n  {keys}");
        for (before, after, expected) in [
            (
                "read_value reader 127",
                "read_value reader 128",
                "json\t128\t1\t2\n",
            ),
            (both.as_str(), reversed.as_str(), "json\t127\t2\t1\n"),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes())
                .expect("alter guard order");
            let altered = extract().expect("changed checks");
            assert_eq!(altered, expected);
            reader
                .check(project, &altered, Outcome::Counterexample)
                .expect("detect JSON change");
        }
        write::file(&file, source.as_bytes()).expect("restore");
        let restored = extract().expect("restored JSON checks");
        assert_eq!(restored, original);
        reader
            .check(project, &restored, Outcome::Accepted)
            .expect("prove restored JSON order");
    }

    fn racket_json_changes() -> [(&'static str, &'static str); 9] {
        [
            ("[repeated-name? #f]", "[repeated-name? #t]"),
            ("(parse-value text 0 0)", "(parse-value text 0 1)"),
            (
                "(= (skip-whitespace text next)",
                "(<= (skip-whitespace text next)",
            ),
            ("(when (repeated-name?)", "(when (outside-integers?)"),
            (
                "(when (outside-integers?)",
                "(when (not (outside-integers?))",
            ),
            ("invalid JSON\" number", "invalid JSON\" 1"),
            ("a protocol integer\" number", "a protocol integer\" 1"),
            ("appears more than once\" number", "repeats\" number"),
            ("    result))", "    (list result)))"),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn the_expanded_parser_preserves_json_error_priority() {
        use crate::reader_proof::{Outcome, Reader};

        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-json").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/json.rkt");
        let source = fs::read_to_string(&file).expect("JSON reader");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = || super::checked(project, "racket", &[frontend, "json"]);
        let original = extract().expect("expanded JSON checks");
        let reader = Reader::RacketJson;
        reader
            .check(project, &original, Outcome::Accepted)
            .expect("prove JSON order");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in racket_json_changes() {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change guard");
            assert!(
                extract()
                    .expect_err("unsupported check")
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}"
            );
        }
        let keys =
            "(when (repeated-name?) (fail \"line ~a: object key appears more than once\" number))";
        let numbers =
            "(when (outside-integers?) (fail \"line ~a: expected a protocol integer\" number))";
        let both = format!("{keys}\n    {numbers}");
        let reversed = format!("{numbers}\n    {keys}");
        for (before, after, expected) in [
            ("(= depth 127)", "(= depth 126)", "json\t126\t1\t2\n"),
            (both.as_str(), reversed.as_str(), "json\t127\t2\t1\n"),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes())
                .expect("change JSON order");
            let altered = extract().expect("changed JSON guard");
            assert_eq!(altered, expected);
            reader
                .check(project, &altered, Outcome::Counterexample)
                .expect("detect JSON change");
        }
        write::file(&file, source.as_bytes()).expect("restore");
        let restored = extract().expect("restored checks");
        assert_eq!(restored, original);
        reader
            .check(project, &restored, Outcome::Accepted)
            .expect("prove restored JSON order");
    }

    fn racket_envelope_changes() -> [(&'static str, &'static str); 23] {
        [
            (
                "\"jlreq.conformance.paragraph/1\"",
                "\"jlreq.conformance.paragraph/8\"",
            ),
            (
                "\"jlreq.conformance.document/1\"",
                "\"jlreq.conformance.paragraph/1\"",
            ),
            (
                "\"jlreq-2020-08-11+unicode-17.0.0\"",
                "\"jlreq-2020-08-11+unicode-16.0.0\"",
            ),
            (
                "(hash-ref object name (lambda () absent))",
                "(hash-ref object 'spec (lambda () absent))",
            ),
            (
                "(list? value) (pair? value)\n       (let ([seen",
                "(list? value) (list? value)\n       (let ([seen",
            ),
            (
                "(positive? (string-length label))",
                "(> (string-length label) 1)",
            ),
            (
                "(not (hash-has-key? seen label))",
                "(hash-has-key? seen label)",
            ),
            ("(hash-set! seen label #t)", "(hash-set! seen \"label\" #t)"),
            (
                "(member* envelope 'protocol)",
                "(member* envelope 'version)",
            ),
            (
                "(or document? (equal? version protocol))",
                "(and document? (equal? version protocol))",
            ),
            ("(member* envelope 'spec)", "(member* envelope 'protocol)"),
            ("(member* envelope 'id)", "(member* envelope 'request)"),
            (
                "(positive? (string-length id)))\n    (fail \"line",
                "(> (string-length id) 1))\n    (fail \"line",
            ),
            (
                "(member* envelope 'request)",
                "(member* envelope 'expected)",
            ),
            (
                "\"line ~a: request is required\"",
                "\"line ~a: missing request\"",
            ),
            ("(hash-keys envelope)", "(hash-keys body)"),
            (
                "protocol spec id request expected rules",
                "protocol spec id request expected extra",
            ),
            (
                "(hash-has-key? envelope 'expected)",
                "(hash-has-key? envelope 'request)",
            ),
            (
                "(suite-rules? (hash-ref envelope 'rules))",
                "(suite-rules? (hash-ref envelope 'expected))",
            ),
            (
                "(suite-document? body expected)",
                "(suite-document? body body)",
            ),
            ("(suite-response? expected)", "(suite-response? body)"),
            (
                "(document-request id body number)",
                "(wire-request id body number)",
            ),
            (
                "(wire-request id body number)",
                "(wire-request id envelope number)",
            ),
        ]
    }

    fn racket_paragraph_changes() -> [(&'static str, &'static str); 19] {
        [
            (
                "(cons 'inline_extent recorded-length)",
                "(cons 'inline_extent recorded-positive)",
            ),
            (
                "\"compose.tab-stop-limit\" \"compose.transition-limit\"))",
                "\"compose.tab-stop-limit\" \"compose.search-limit\"))",
            ),
            (
                "([first : Integer] [_ : Integer]) (zero? first)",
                "([first : Integer] [_ : Integer]) (positive? first)",
            ),
            (
                "recorded-choice \"compose.construct-limit\" \"compose.tab-stop-limit\"",
                "recorded-choice \"compose.construct-limit\" \"compose.tab-limit\"",
            ),
            (
                "(= (hash-count value) (length checks))",
                "(<= (hash-count value) (length checks))",
            ),
            (
                "(not (missing? field)) ((cdr check) field)",
                "(not (missing? field)) ((cdr check) value)",
            ),
            ("(andmap check value)", "(ormap check value)"),
            (
                "(if (member value names) #t #f)",
                "(if (member value names) #f #t)",
            ),
            (
                "(recorded-text? value)\n  (and (string? value) (positive? (string-length value)))",
                "(recorded-text? value)\n  (and (string? value) (> (string-length value) 1))",
            ),
            (
                "(order (car value) (cadr value))",
                "(order (cadr value) (car value))",
            ),
            ("(<= 0 v 2147483647)", "(<= 1 v 2147483647)"),
            (
                "(recorded-ordinal v) (exact-nonnegative-integer? v)",
                "(recorded-ordinal v) (exact-integer? v)",
            ),
            (
                "(cons 'block recorded-positive)",
                "(cons 'block recorded-length)",
            ),
            (
                "(cons 'origin recorded-origin)",
                "(cons 'origin recorded-ordinal)",
            ),
            ("(= 1 (string-length v))", "(= 2 (string-length v))"),
            (
                "(recorded-range <) (recorded-range =)",
                "(recorded-range <) (recorded-range <=)",
            ),
            (
                "(recorded-choice \"before\" \"after\")",
                "(recorded-choice \"before\" \"below\")",
            ),
            (
                "(eq? v 'null) ((recorded-range <) v)",
                "(eq? v 'null) ((recorded-range <=) v)",
            ),
            (
                "(cons 'range (recorded-range <=))",
                "(cons 'range (recorded-range <))",
            ),
        ]
    }

    fn racket_record_errors() -> [(&'static str, &'static str); 9] {
        [
            ("(unless ok? (reject-record))", "(when ok? (reject-record))"),
            (
                "(bad-record \"invalid expected response\" (current-continuation-marks))",
                "(exn:fail \"invalid expected response\" (current-continuation-marks))",
            ),
            (
                "(if (json-object? value) value (reject-record))",
                "(if (json-object? value) value (ann (hasheq) JsonObject))",
            ),
            (
                "(hash-ref (result-object item) key (lambda () (reject-record)))",
                "(hash-ref (result-object item) key (lambda () 'null))",
            ),
            (
                "(if (list? field) field (reject-record))",
                "(if (list? field) field '())",
            ),
            (
                "(define id (result-value value 'block_id))",
                "(define id (result-value value 'id))",
            ),
            (
                "(positive? (string-length id))) id (reject-record)",
                "(>= (string-length id) 0)) id (reject-record)",
            ),
            (
                "(values (car xs) (cadr xs)))",
                "(values (cadr xs) (car xs)))",
            ),
            (
                "(check-record (= (hash-count (result-object item)) count))",
                "(check-record (<= (hash-count (result-object item)) count))",
            ),
        ]
    }

    fn racket_refusal_changes() -> [(&'static str, &'static str); 14] {
        [
            (
                "\"layout.heading-does-not-fit\")) (zero? start)",
                "\"layout.heading-does-not-fit\")) (not (zero? start))",
            ),
            (
                "(or (equal? code \"compose.transition-limit\")",
                "(or (equal? code \"compose.search-limit\")",
            ),
            (
                "(equal? code \"compose.construct-limit\") (equal? code \"compose.tab-stop-limit\")",
                "(equal? code \"compose.tab-stop-limit\")",
            ),
            (
                "[(hash-has-key? (result-object value) 'refusal)",
                "[(hash-has-key? (result-object value) 'lines)",
            ),
            (
                "(result-count value 1)\n       (document-refusal?",
                "(result-count value 2)\n       (document-refusal?",
            ),
            (
                "(document-refusal? (result-value value 'refusal))",
                "(document-refusal? (result-value value 'response))",
            ),
            (
                "[bad-record? (lambda ([_ : bad-record]) #f)]",
                "[bad-record? (lambda ([_ : bad-record]) #t)]",
            ),
            (
                "(result-count value 3)\n  (result-label value)",
                "(result-count value 2)\n  (result-label value)",
            ),
            (
                "(define code (result-value value 'code))",
                "(define code (result-value value 'reason))",
            ),
            (
                "(define-values (start end) (result-bounds value 'range))",
                "(define-values (start end) (result-bounds value 'offsets))",
            ),
            (
                "\"input.break-inside-construct\") (<= start end)",
                "\"input.break-inside-construct\") (< start end)",
            ),
            (
                "\"layout.line-does-not-fit\"))\n         (< start end)",
                "\"layout.line-does-not-fit\"))\n         (<= start end)",
            ),
            (
                "(= 0 start end)]\n        [else #f]",
                "(= 0 start end)]\n        [else #t]",
            ),
            (
                "(= 0 start end)]\n        [else #f]",
                "(= 1 start end)]\n        [else #f]",
            ),
        ]
    }

    fn racket_continuous_changes() -> [(&'static str, &'static str); 12] {
        [
            (
                "(and (null? spreads) (andmap",
                "(and (not (null? spreads)) (andmap",
            ),
            (
                "(result-count value 4)\n       (define grid",
                "(result-count value 3)\n       (define grid",
            ),
            (
                "(define spreads (result-array value 'spreads))",
                "(define spreads (result-array value 'lines))",
            ),
            (
                "(cons 'diagnostic recorded-diagnostic)))",
                "(cons 'diagnostic recorded-line)))",
            ),
            (
                "((recorded-items message) (result-value value 'diagnostics))",
                "((recorded-items message) (result-value value 'lines))",
            ),
            (
                "(and (equal? grid (result-geometry layout))",
                "(and (equal? lines (result-geometry layout))",
            ),
            (
                "(< (result-index row 'column) (page-grid-columns layout))",
                "(<= (result-index row 'column) (page-grid-columns layout))",
            ),
            (
                "[(eq? grid 'null)\n          (and",
                "[(eq? value 'null)\n          (and",
            ),
            (
                "(cons 'line recorded-line)) lines))]",
                "(cons 'line recorded-line)) spreads))]",
            ),
            (
                "(cons 'line recorded-line)) lines))]",
                "(cons 'line recorded-diagnostic)) lines))]",
            ),
            (
                "(record-spreads spreads lines)\n          (record-rows lines)",
                "(record-spreads lines spreads)\n          (record-rows lines)",
            ),
            (
                "(record-rows lines)\n          #t])",
                "(record-rows spreads)\n          #t])",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn the_expanded_continuous_result_checks_spreads_and_row_bindings() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-continuous").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("continuous");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = racket_continuous_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked continuous");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore continuous");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let empty_reader = crate::reader_proof::Reader::RacketSpreads;
        let empty = extract("empty-spreads").expect("empty spread check");
        assert_eq!(empty, "empty-spreads\t0\n");
        empty_reader
            .check(project, &empty, crate::reader_proof::Outcome::Accepted)
            .expect("prove the empty predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse empty");
        let flipped = extract("empty-spreads").expect("reversed empty");
        assert_eq!(flipped, "empty-spreads\t1\n");
        empty_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed spread predicate");
        write::file(&file, source.as_bytes()).expect("restore empty");
        let restored = extract("empty-spreads").expect("restored predicate");
        assert_eq!(restored, empty);
        empty_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    fn racket_partition_changes() -> [(&'static str, &'static str); 17] {
        [
            (
                "(pair? (result-array page 'columns))",
                "(null? (result-array page 'columns))",
            ),
            (
                "(exact-nonnegative-integer? field) field (reject-record)",
                "(and (exact-nonnegative-integer? field) (positive? field)) field (reject-record)",
            ),
            (
                "(<= lower index) (= cursor a)",
                "(< lower index) (= cursor a)",
            ),
            (
                "(< a b) (<= b (vector-length rows))",
                "(<= a b) (<= b (vector-length rows))",
            ),
            ("(in-range a b)", "(in-range a (sub1 b))"),
            (
                "(result-index row 'column) index",
                "(result-index row 'column) number",
            ),
            ("(values (add1 index) b)", "(values index b)"),
            (
                "(result-index spread 'index) index",
                "(result-index spread 'index) 0",
            ),
            ("(pair? pages)))", "(null? pages)))"),
            ("[previous : Json prior]", "[previous : Json 'null]"),
            ("'(running_head page_number)", "'(running_head number)"),
            (
                "(result-count page (+ 3 (length labels)))",
                "(result-count page (+ 2 (length labels)))",
            ),
            (
                "(cons 'x recorded-int) (cons 'y recorded-int)))",
                "(cons 'x recorded-int) (cons 'y recorded-positive)))",
            ),
            ("(quotient number 2) index", "(quotient number 3) index"),
            ("(not (equal? side previous))", "(equal? side previous)"),
            (
                "(record-columns page number start rows)",
                "(record-columns page number 0 rows)",
            ),
            (
                "(= last (vector-length rows))",
                "(<= last (vector-length rows))",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn the_expanded_page_folds_bind_labels_and_each_column_range() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-partition").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("partition");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = racket_partition_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked partition");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore partition");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let label_reader = crate::reader_proof::Reader::RacketLabel;
        let label = extract("blank-label").expect("blank page check");
        assert_eq!(label, "blank-label\t0\n");
        label_reader
            .check(project, &label, crate::reader_proof::Outcome::Accepted)
            .expect("prove the label predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse label check");
        let flipped = extract("blank-label").expect("reversed label");
        assert_eq!(flipped, "blank-label\t1\n");
        label_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed label predicate");
        write::file(&file, source.as_bytes()).expect("restore label");
        let restored = extract("blank-label").expect("restored predicate");
        assert_eq!(restored, label);
        label_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    const RACKET_PROTOCOL: &str = "engines/racket/protocol.rkt";
    const RACKET_REFUSAL: &str = "engines/racket/refusal.rkt";

    #[test]
    fn each_object_control_changes_one_expression() -> std::io::Result<()> {
        crate::reader_proof::check_targets(RACKET_PROTOCOL, &racket_object_changes())
    }

    fn racket_object_changes() -> [(&'static str, &'static str); 15] {
        [
            (
                "(eq? #t v)))\n    (cons 'trailing_rule",
                "(eq? #f v)))\n    (cons 'trailing_rule",
            ),
            (
                "(cons 'offset recorded-ordinal)",
                "(cons 'offset recorded-positive)",
            ),
            (
                "\"column-foot\" \"next-column\" \"inline-start\" \"inline-end\"",
                "\"column-foot\" \"next-column\" \"inline-start\" \"end\"",
            ),
            ("(and (>= a 0) (>= b 0))", "(and (>= a 0) (> b 0))"),
            (
                "(eq? 'null (result-value value 'previous))",
                "(eq? 'null (result-value value 'next))",
            ),
            (
                "(eq? 'null (result-value value 'next))",
                "(eq? 'null (result-value value 'previous))",
            ),
            (
                "(< a b) (eq? first? (zero? a))",
                "(<= a b) (eq? first? (zero? a))",
            ),
            ("(or first? (not v))", "(or first? v)"),
            ("(cons 'header boolean?)", "(cons 'leading boolean?)"),
            ("(or (not last?) v)", "(or last? v)"),
            (
                "(recorded-length (result-value row 'x))",
                "(recorded-positive (result-value row 'x))",
            ),
            (
                "(hash-has-key? fields 'illustration)",
                "(hash-has-key? fields 'table)",
            ),
            (
                "(recorded-table (result-value row 'table))",
                "(recorded-picture (result-value row 'table))",
            ),
            (
                "(recorded-picture (result-value row 'illustration))) (values margin ending parallel)",
                "(recorded-picture (result-value row 'illustration))) (values ending margin parallel)",
            ),
            (
                "(result-count row 6)\n         (check-record (recorded-table",
                "(result-count row 7)\n         (check-record (recorded-table",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn the_expanded_object_rows_check_both_links_and_keep_the_note_channels() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-object").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let file = project.join(RACKET_PROTOCOL);
        let source = fs::read_to_string(&file).expect("object");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = racket_object_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked object");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore object");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let leading_reader = crate::reader_proof::Reader::RacketLeading;
        let leading = extract("leading-rule").expect("leading rule");
        assert_eq!(leading, "leading-rule\t0\n");
        leading_reader
            .check(project, &leading, crate::reader_proof::Outcome::Accepted)
            .expect("prove the leading predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse leading rule");
        let flipped = extract("leading-rule").expect("reversed leading");
        assert_eq!(flipped, "leading-rule\t1\n");
        leading_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed leading rule predicate");
        write::file(&file, source.as_bytes()).expect("restore leading");
        let restored = extract("leading-rule").expect("restored predicate");
        assert_eq!(restored, leading);
        leading_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    fn racket_geometry_changes() -> [(&'static str, &'static str); 22] {
        [
            (
                "(if vertical? block inline) (if vertical? inline block)",
                "(if vertical? inline inline) (if vertical? block block)",
            ),
            ("(* (sub1 count) gap)", "(* count gap)"),
            (
                "(unless (i32? result) (fail-input \"page dimension exceeds i32\"))",
                "(unless (positive? result) (fail-input \"page dimension exceeds i32\"))",
            ),
            (
                "orphan_minimum_lines widow_minimum_lines labels))",
                "orphan_minimum_lines widow_minimum_lines labels extra))",
            ),
            (
                "(define characters (count 'characters_per_line))",
                "(define characters (count 'lines_per_column))",
            ),
            (
                "(define column-gap (gap 'column_gap))",
                "(define column-gap (count 'column_gap))",
            ),
            ("(grid-span em characters 0)", "(grid-span em characters 1)"),
            (
                "(grid-span measure columns column-gap)",
                "(grid-span measure lines line-gap)",
            ),
            (
                "(grid-span em lines line-gap)",
                "(grid-span em columns column-gap)",
            ),
            (
                "(want-count (symbol->string name) value) 1",
                "(want-count (symbol->string name) value) 2",
            ),
            ("(<= 1 number 65535)", "(<= 1 number 65536)"),
            (
                "(minimum 'orphan_minimum_lines)",
                "(minimum 'widow_minimum_lines)",
            ),
            (
                "(measured-field line \"invalid page labels\" (lambda () (page-labels body)))",
                "(measured-field line \"invalid page labels\" (lambda () (page-labels request)))",
            ),
            (
                "(+ em line-gap) (+ (car dimensions) column-gap)",
                "(+ em column-gap) (+ (car dimensions) line-gap)",
            ),
            ("(if vertical? block inline)", "(if vertical? inline block)"),
            ("(if vertical? inline block)", "(if vertical? block inline)"),
            (
                "(< cell em) (i32? (+ across measure clearance))",
                "(<= cell em) (i32? (+ across measure clearance))",
            ),
            ("(gap 'clearance (* 2 em))", "(gap 'clearance em)"),
            (
                "(parallel-area-clearance area)",
                "(parallel-area-note-gap area)",
            ),
            ("'(\"head\" \"foot\")", "'(\"head\" \"right\")"),
            ("(gap 'note_gap leading)", "(gap 'note_gap 0)"),
            (
                "(and vertical? (equal? adjustment \"spread\"))",
                "(and (not vertical?) (equal? adjustment \"spread\"))",
            ),
        ]
    }

    fn racket_label_changes() -> [(&'static str, &'static str); 13] {
        [
            (
                "(in-list '(omit_heads_on omit_numbers_on bottom_center_numbers_on))",
                "(in-list '(omit_heads_on omit_numbers_on))",
            ),
            (
                "(when (hash-has-key? seen page) (fail-input \"repeated page number\"))",
                "(unless (hash-has-key? seen page) (fail-input \"repeated page number\"))",
            ),
            ("(hash-set! seen page #t)", "(hash-set! seen 1 #t)"),
            (
                "(want-positive \"physical page\" v)",
                "(want-positive \"physical page\" 1)",
            ),
            (
                "\"top-outer\" \"top-center\" \"bottom-outer\" \"bottom-center\" \"fore-edge\"",
                "\"top-outer\" \"top-center\" \"bottom-outer\" \"bottom-center\" \"right\"",
            ),
            (
                "(want-non-negative \"gap\" (require-field copy 'gap))",
                "(want-positive \"gap\" (require-field copy 'gap))",
            ),
            ("\"double\" \"one-and-half\"", "\"double\" \"single\""),
            ("\"adjacent\" \"overlap\"", "\"adjacent\" \"other\""),
            (
                "(not (hash-has-key? copy 'even_head))",
                "(hash-has-key? copy 'even_head)",
            ),
            ("(in-list '(odd_head even_head))", "(in-list '(odd_head))"),
            ("(identifier title 'text)", "(identifier title 'size)"),
            (
                "(want-positive (format \"~a block\" what) block)",
                "(want-positive (format \"~a block\" what) inline)",
            ),
            (
                "(fail-input \"line ~a: ~a\" line reason))])\n        (read))",
                "(fail-input \"line ~a: ~a\" line \"unknown\"))])\n        (read))",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_cluster_coverage_uses_the_last_byte_and_checks_each_utf8_prefix() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-cluster-coverage").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/model.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(< offset last) (utf8-boundary? source last)",
                "(<= offset last) (utf8-boundary? source last)",
            ),
            (
                "(subbytes source 0 offset))\n    #t",
                "(subbytes source 0 offset))\n    #f",
            ),
            (
                "(unless (= end limit) (fail-input \"incomplete source coverage\"))",
                "(unless (<= end limit) (fail-input \"incomplete source coverage\"))",
            ),
            (
                "(= offset (cluster-start item))",
                "(<= offset (cluster-start item))",
            ),
            (
                "(utf8-boundary? source last)",
                "(utf8-boundary? source offset)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked cluster coverage");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_constructs_check_the_document_flag_and_both_ruby_ranges() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-construct-inputs").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/model.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(\"tate-chu-yoko\" . tate-chu-yoko)",
                "(\"tate-chu-yoko\" . warichu)",
            ),
            ("(\"mono\" . mono)", "(\"mono\" . group)"),
            (
                "(when (and line\n                     (not (and (< (construct-start item) (construct-end item))",
                "(when (and line\n                     (not (and (<= (construct-start item) (construct-end item))",
            ),
            (
                "(parse-construct one source document?)",
                "(parse-construct one source #t)",
            ),
            (
                "(closed! \"a construct\" object '(kind range cells))",
                "(closed! \"a construct\" object '(kind range mark))",
            ),
            (
                "(and document? (eq? kind 'script))",
                "(or document? (eq? kind 'script))",
            ),
            (
                "(hash-ref object 'position (lambda () \"superscript\"))",
                "(hash-ref object 'position (lambda () \"subscript\"))",
            ),
            (
                "(shaped-value source size frame clusters)",
                "(shaped-value #\"\" size frame clusters)",
            ),
            (
                "(utf8-boundary? annotation annotation-end)",
                "(utf8-boundary? source annotation-end)",
            ),
            (
                "(<= first base-start) (< base-start base-end)",
                "(< first base-start) (< base-start base-end)",
            ),
            (
                "(ruby-run-input base-start base-end annotation-start annotation-end)",
                "(ruby-run-input annotation-start base-end base-start annotation-end)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked construct inputs");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_options_keep_the_earliest_bad_setting_and_internal_offsets() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-paragraph-options").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/model.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(and (< 0 offset limit) (utf8-boundary? source offset))",
                "(and (<= 0 offset limit) (utf8-boundary? source offset))",
            ),
            ("(\"mandatory\" . mandatory)", "(\"mandatory\" . allowed)"),
            ("(eq? alignment 'character)", "(eq? alignment 'end)"),
            (
                "(want-scalar \"a tab stop character\" character)",
                "(want-scalar \"a tab stop character\" value)",
            ),
            ("(field body 'tab_stops)", "(field body 'breaks)"),
            (
                "(<= 0 value (sub1 line-extent))",
                "(<= 0 value line-extent)",
            ),
            ("(field body 'alignment))", "(field body 'frame))"),
            (
                "(want-count \"widow_minimum_clusters\" stated)",
                "(want-positive \"widow_minimum_clusters\" stated)",
            ),
            (
                "(if (string? stated-mode) \"invalid writing_mode\"",
                "(if (string? stated-mode) \"invalid first_line_indent\"",
            ),
            (
                "(check-style stated) stated",
                "(check-style \"jlreq-2020\") stated",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked paragraph options");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_styles_check_permitted_answers_and_both_exclusion_operands() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-style-choices").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/style.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(check-exclusions answers)\n  answers)",
                "(check-exclusions defaults)\n  answers)",
            ),
            (
                "(define default-profile \"jlreq-2020\")",
                "(define default-profile \"book-2020\")",
            ),
            (
                "(assoc stated profile-columns)",
                "(assoc default-profile profile-columns)",
            ),
            ("(hash-ref stated 'profile)", "(hash-ref stated 'preset)"),
            (
                "(assoc named profile-columns)",
                "(assoc default-profile profile-columns)",
            ),
            (
                "(member value (question-permits one))",
                "(member \"strict\" (question-permits one))",
            ),
            (
                "(hash-set answers (car pair) value)",
                "(hash-set answers (car pair) (car pair))",
            ),
            (
                "(string=? chosen when-answer)",
                "(string=? chosen forbidden)",
            ),
            (
                "(hash-ref answers other) forbidden",
                "(hash-ref answers other) when-answer",
            ),
            (
                "(hash-ref question-index name #f)",
                "(hash-ref question-index \"kinsoku.level\" #f)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked style values");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_settings_read_the_columns_index_the_questions_and_lookup_answers() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-style-settings").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/style.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(values (question-name one) one)",
                "(values \"kinsoku.level\" one)",
            ),
            (
                "(not (string=? piece \"\"))",
                "(not (string=? piece \" \"))",
            ),
            (
                "(string-split text separator #:trim? #t)",
                "(string-split text separator #:trim? #f)",
            ),
            (
                "(tsv-column file \"question\")",
                "(tsv-column file \"permits\")",
            ),
            (
                "(tsv-field row name-column)",
                "(tsv-field row permits-column)",
            ),
            (
                "(tsv-field-of file row (cdr pair))",
                "(tsv-field-of file row (car pair))",
            ),
            (
                "(tsv-field row excludes-column) \";\"",
                "(tsv-field row excludes-column) \"|\"",
            ),
            (
                "(string-split rule \"|\" #:trim? #f)",
                "(string-split rule \"|\" #:trim? #t)",
            ),
            (
                "(exclusion when-answer other forbidden)]",
                "(exclusion forbidden other when-answer)]",
            ),
            (
                "(hash-ref style name (lambda",
                "(hash-ref style \"kinsoku.level\" (lambda",
            ),
            (
                "(string=? (answer style name) value)",
                "(string=? (answer style name) name)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked style settings");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_key_checks_use_the_measured_slice_frame_and_full_key() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-cluster-key-admission").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/model.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            ("(> (length key) 1)", "(> (length key) 2)"),
            ("(= (length key) 2)", "(= (length key) 3)"),
            (
                "(hash-has-key? tables:appendix-a-keys key)",
                "(hash-has-key? tables:appendix-a-keys (reverse key))",
            ),
            (
                "(or (cluster-frame held) default-frame) 'proportional",
                "(or (cluster-frame held) default-frame) 'full-em",
            ),
            (
                "(source-slice source (cluster-start held) (cluster-end held))",
                "(source-slice source (cluster-start held) (cluster-start held))",
            ),
            (
                "(subbytes source start end) #\\uFFFD",
                "(subbytes source start start) #\\uFFFD",
            ),
            (
                "(unless (= (cluster-start held) cursor)",
                "(unless (<= (cluster-start held) cursor)",
            ),
            (
                "(unless (< (cluster-start held) (cluster-end held))",
                "(unless (<= (cluster-start held) (cluster-end held))",
            ),
            (
                "(utf8-boundary? source (cluster-end held))",
                "(utf8-boundary? source (cluster-start held))",
            ),
            (
                "(cluster-end held)))\n  (unless (= cursor",
                "(cluster-start held)))\n  (unless (= cursor",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked cluster key admission");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_association_checks_keep_the_reading_and_the_base_separate() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-ruby-association").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/model.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(= base-start base-cursor)",
                "(= base-start annotation-cursor)",
            ),
            (
                "(= annotation-start annotation-cursor)",
                "(= annotation-start base-cursor)",
            ),
            (
                "(values base-end annotation-end)",
                "(values annotation-end base-end)",
            ),
            (
                "(hash-ref edges annotation-start #f)",
                "(hash-ref edges annotation-end #f)",
            ),
            (
                "(= annotation-cursor (bytes-length source))",
                "(<= annotation-cursor (bytes-length source))",
            ),
            (
                "(when (and (eq? kind 'group) (not (= (length runs) 1)))",
                "(when (and (eq? kind 'group) (not (= (length runs) 2)))",
            ),
            (
                "(for-each validate-annotation (paragraph-constructs para))",
                "(for-each validate-annotation (reverse (paragraph-constructs para)))",
            ),
            (
                "(validate-ruby-bases para one boundaries)",
                "(validate-ruby-bases para one (hash-set boundaries 0 #f))",
            ),
            (
                "(eq? (ruby-payload-kind payload) 'mono)",
                "(eq? (ruby-payload-kind payload) 'group)",
            ),
            (
                "(= (cluster-start held) start) (= (cluster-end held) end)",
                "(= (cluster-start held) start) (= (cluster-end held) start)",
            ),
            ("(list before after))))", "(list after before))))"),
            (
                "(if (splits-appendix-pair? source offset) (hash-remove kept offset) kept)",
                "(if (splits-appendix-pair? source offset) kept (hash-remove kept offset))",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked ruby association");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_break_checks_require_valid_edges_and_count_each_measured_cluster() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-furiwake-validation").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/model.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(construct-start one) (construct-start other) (construct-end one) (construct-end other)",
                "(construct-start other) (construct-start one) (construct-end one) (construct-end other)",
            ),
            (
                "hash-ref boundaries (brk-offset one) #f",
                "hash-ref boundaries (brk-offset one) (lambda () #t)",
            ),
            (
                "#:unless (zero? (brk-offset one))",
                "#:when (zero? (brk-offset one))",
            ),
            (
                "hash-set seen (brk-offset one) #t",
                "hash-set seen (brk-offset one) #f",
            ),
            (
                "(hash-ref seen (brk-offset one) #f)",
                "(hash-ref seen (brk-offset one) (lambda () #t))",
            ),
            (
                "#:when (eq? (construct-kind one) 'furiwake)",
                "#:unless (eq? (construct-kind one) 'furiwake)",
            ),
            (
                "(< (construct-start one) (brk-offset each) (construct-end one))",
                "(<= (construct-start one) (brk-offset each) (construct-end one))",
            ),
            (
                "(>= (cluster-start held) (construct-start one))",
                "(> (cluster-start held) (construct-start one))",
            ),
            (
                "(<= (cluster-end held) (construct-end one))",
                "(< (cluster-end held) (construct-end one))",
            ),
            ("(when (> columns clusters)", "(when (>= columns clusters)"),
            (
                "(unless (= splits (sub1 columns))",
                "(unless (= splits (add1 columns))",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked furiwake validation");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_tab_checks_count_line_signs_on_measured_clusters() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-tab-validation").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/tabs.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(define tab-character #\\tab)",
                "(define tab-character #\\space)",
            ),
            ("(= (string-length text) 1)", "(= (string-length text) 2)"),
            ("'(warichu furiwake)", "'(warichu)"),
            (
                "(eq? (paragraph-writing-mode para) 'vertical-rl)",
                "(eq? (paragraph-writing-mode para) 'horizontal-tb)",
            ),
            (
                "(>= start (construct-start each))",
                "(> start (construct-start each))",
            ),
            (
                "(<= end (construct-end each))",
                "(< end (construct-end each))",
            ),
            (
                "(< (tab-stop-position left) (tab-stop-position right))",
                "(> (tab-stop-position left) (tab-stop-position right))",
            ),
            (
                "(< (tab-stop-position stop) measure)",
                "(<= (tab-stop-position stop) measure)",
            ),
            (
                "(when (equal? previous position)",
                "(unless (equal? previous position)",
            ),
            (
                "(eq? (brk-kind one) 'mandatory)",
                "(eq? (brk-kind one) 'allowed)",
            ),
            (
                "(memv (cluster-start one) mandatory)",
                "(memv (cluster-end one) mandatory)",
            ),
            ("(if cut? 0 signs)", "(if cut? signs 0)"),
            (
                "(if (line-tab-cluster? para one) 1 0)",
                "(if (line-tab-cluster? para one) 0 1)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked tab validation");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    fn paragraph_limit_controls_leave_the_transition_limit_unchanged() -> std::io::Result<()> {
        crate::reader_proof::check_targets(RACKET_REFUSAL, &racket_paragraph_limit_changes())
    }

    fn racket_paragraph_limit_changes() -> [(&'static str, &'static str); 4] {
        [
            (
                "(> (length (paragraph-constructs para)) 4096)",
                "(>= (length (paragraph-constructs para)) 4096)",
            ),
            (
                "(> (length (paragraph-tab-stops para)) 4096)",
                "(>= (length (paragraph-tab-stops para)) 4096)",
            ),
            ("\"compose.construct-limit\"", "\"compose.tab-stop-limit\""),
            (
                "reason\n                    0 (bytes-length (paragraph-source para))",
                "reason\n                    1 (bytes-length (paragraph-source para))",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_refusals_keep_the_least_internal_blocked_break() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-construct-refusal").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join(RACKET_REFUSAL);
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(min least (brk-offset one))",
                "(max least (brk-offset one))",
            ),
            ("(< start offset end)", "(<= start offset end)"),
            (
                "(refused-at? para (brk-offset one))",
                "(refused-at? para (add1 (brk-offset one)))",
            ),
            (
                "(row-refuses? para (car rest) offset)",
                "(row-refuses? para (car rest) (add1 offset))",
            ),
            (
                "[(tate-chu-yoko script reference-mark jidori) #t]",
                "[(tate-chu-yoko script reference-mark jidori) #f]",
            ),
            (
                "[(ruby) (inside-a-run? one offset)]",
                "[(ruby) (inside-a-run? one (add1 offset))]",
            ),
            (
                "(ruby-run-input-base-end (car runs))",
                "(ruby-run-input-base-start (car runs))",
            ),
            (
                "(not (beside-math-token? para offset))",
                "(beside-math-token? para offset)",
            ),
            ("(cluster-end one) offset", "(cluster-start one) offset"),
            (
                "(math-token-class (cluster-text para one))",
                "(not (math-token-class (cluster-text para one)))",
            ),
            (
                "[(emphasis-dots warichu furiwake) #f]",
                "[(emphasis-dots warichu furiwake) #t]",
            ),
            (
                "(define found (least-refused-offset para))",
                "(define found (or (least-refused-offset para) 0))",
            ),
            (
                "\"input.break-inside-construct\"",
                "\"input.break-inside-constructs\"",
            ),
            ("found found))))", "found (add1 found)))))"),
        ]
        .into_iter()
        .chain(racket_paragraph_limit_changes())
        {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked construct refusal");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    const RACKET_FORMULA_RATES: &[(&str, &str)] = &[
        (
            "[(18) formula-operator-charge]",
            "[(18) formula-other-charge]",
        ),
        ("[(17) 0]", "[(17) 1]"),
        (
            "(define formula-operator-charge 5184000000)",
            "(define formula-operator-charge 5184000001)",
        ),
        (
            "(define formula-other-charge 10368000000)",
            "(define formula-other-charge 10368000001)",
        ),
    ];

    const RACKET_FORMULA_RANGES: &[(&str, &str)] = &[
        (
            "#:when (eq? (construct-kind one) 'formula)",
            "#:when (eq? (construct-kind one) 'warichu)",
        ),
        (
            "(<= (construct-start one) (cluster-start (vector-ref clusters 0)))",
            "(>= (construct-start one) (cluster-start (vector-ref clusters 0)))",
        ),
        (
            "(>= (construct-end one) (cluster-end (vector-ref clusters (sub1 (vector-length clusters)))))",
            "(>= (construct-end one) (cluster-end (vector-ref clusters 0)))",
        ),
    ];

    const RACKET_FORMULA_TEXT: &[(&str, &str)] = &[(
        "(source-slice (paragraph-source para) (cluster-start one) (cluster-end one))",
        "(source-slice (paragraph-source para) 0 (cluster-end one))",
    )];

    const RACKET_FORMULA_BREAKS: &[(&str, &str)] = &[
        (
            "(and (display-formula? each para) (< (construct-start each) offset (construct-end each)))",
            "(and (display-formula? each para) (<= (construct-start each) offset (construct-end each)))",
        ),
        (
            "(for/or : Boolean ([each : construct (in-list (formula-constructs para))])\n       (and (display-formula?",
            "(for/and : Boolean ([each : construct (in-list (formula-constructs para))])\n       (and (display-formula?",
        ),
        (
            "(formula-charge (math-token-class (cluster-text para (cluster-at para offset))))",
            "(formula-charge (math-token-class (cluster-text para (cluster-at para 0))))",
        ),
        (
            "[(= (cluster-start (vector-ref clusters index)) offset)",
            "[(= (cluster-end (vector-ref clusters index)) offset)",
        ),
        (
            "(vector-ref clusters index)]\n      [else (walk (add1 index))])))",
            "(vector-ref clusters 0)]\n      [else (walk (add1 index))])))",
        ),
    ];

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_math_tokens_accept_only_one_scalar_with_a_matching_listing() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-math-lookup").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let lookup = &[
            (
                "(= (string-length text) 1) (math-class-of (folded-key text))",
                "(>= (string-length text) 1) (math-class-of (folded-key text))",
            ),
            (
                "(and (memv (car one) '(17 18)) (car one))",
                "(and (memv (car one) '(17 19)) (car one))",
            ),
            (
                "(and (memv (car one) '(17 18)) (car one))",
                "(and (memv (car one) '(16 18)) (car one))",
            ),
            (
                "(if (hash-has-key? listings-by-key raw)",
                "(if (not (hash-has-key? listings-by-key raw))",
            ),
            (
                "(hash-ref folding-map scalar (lambda () scalar))",
                "(hash-ref folding-map scalar (lambda () 0))",
            ),
            (
                "(define stated (hash-ref listings-by-key key (lambda () '())))",
                "(define stated (hash-ref listings-by-key key (lambda () (list (cons 18 \"\")))))",
            ),
            (
                "(append stated (list (cons 19 \"\")))",
                "(append stated (list (cons 17 \"\")))",
            ),
        ][..];
        for (path, changes) in [
            ("engines/racket/cost.rkt", RACKET_FORMULA_RATES),
            ("engines/racket/structure.rkt", RACKET_FORMULA_RANGES),
            ("engines/racket/model.rkt", RACKET_FORMULA_TEXT),
            ("engines/racket/compose.rkt", RACKET_FORMULA_BREAKS),
            ("engines/racket/classes.rkt", lookup),
        ] {
            let file = project.join(path);
            let source = fs::read_to_string(&file).expect("input");
            for &(before, after) in changes {
                assert_eq!(source.matches(before).count(), 1, "{before}");
                write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
                let failure = extract("json").expect_err("unchecked formula break");
                assert!(
                    failure
                        .to_string()
                        .contains("reference-tab-proof: reader expression differs"),
                    "{after}: {failure}"
                );
            }
            write::file(&file, source.as_bytes()).expect("restore input");
            assert_eq!(extract("json").expect("restored decoder"), original);
        }
    }

    const RACKET_REGULAR_WORK: &[(&str, &str)] = &[
        (
            "(if special? used (regular-search-work para style items permitted kinds alignment held))",
            "(if special? (regular-search-work para style items permitted kinds alignment held) used)",
        ),
        ("(zero? best)", "(positive? best)"),
        ("(bounded+ prior", "(bounded+ 0"),
        (
            "(line-cost para style items start index #f alignment 0 #f held)",
            "(line-cost para style items index index #f alignment 0 #f held)",
        ),
        ("(- before (car (cdr slot)))", "(- before (cdr (cdr slot)))"),
        ("[paid (add1 seen)]", "[paid seen]"),
        (
            "(< next (line-overrun low available))",
            "(<= next (line-overrun low available))",
        ),
        (
            "(inspect remaining best paid)",
            "(inspect remaining best seen)",
        ),
        (
            "(inspect remaining next paid)",
            "(inspect remaining best paid)",
        ),
        ("(cons paid next)", "(cons seen next)"),
        ("(> used 8000000)", "(>= used 8000000)"),
        (
            "(if (sets-nothing-at-line-head? items index) 0",
            "(if (sets-nothing-at-line-head? items index) 1",
        ),
        ("[through (+ before own)]", "[through own]"),
        (
            "(inspect-regular para style items index before slots",
            "(inspect-regular para style items index through slots",
        ),
        ("(cons through (cdr result))", "(cons before (cdr result))"),
        (
            "(list start) (cons start slots)",
            "(cons start slots) (list start)",
        ),
        ("(+ used (car result))", "(+ used (cdr result))"),
        (
            "(if (hash-has-key? kinds end) (cons #f slots) slots)",
            "(if (hash-has-key? kinds end) slots (cons #f slots))",
        ),
        (
            "(or (word-space? (vector-ref items first)) (carried-one-em? items first))",
            "(and (word-space? (vector-ref items first)) (carried-one-em? items first))",
        ),
    ];

    fn racket_candidate_charges() -> [(&'static str, &'static str); 10] {
        [
            (
                "(breakable? para style\n                                    (vector-ref items (sub1 index))",
                "(breakable? para style\n                                    (vector-ref items index)",
            ),
            (
                "(define work (paragraph-search-work para style items permitted kinds alignment held))",
                "(define work (paragraph-search-work para style items kinds permitted alignment held))",
            ),
            (
                "(or kind (hash-has-key? kinds end))",
                "(or kind (hash-has-key? permitted end))",
            ),
            ("(held index index)", "(held 0 index)"),
            ("(if tab? active tagged)", "(if tab? tagged active)"),
            ("(* active constructs)", "(+ active constructs)"),
            (
                "(visit end 0 1 0 0 0 total seen?)",
                "(visit end 0 1 0 0 0 used seen?)",
            ),
            (
                "(refuse-search-work para amount)",
                "(refuse-search-work para 0)",
            ),
            ("(attempt wanted (+ work work))", "(attempt wanted work)"),
            (
                "(not (widow-satisfied? natural wanted held))",
                "(widow-satisfied? natural wanted held)",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_paragraph_search_charges_raw_starts_tabs_and_both_attempts() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-paragraph-budget").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let extract = || super::checked(project, "racket", &[frontend, "json"]);
        let original = extract().expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (path, changes) in [
            (
                "engines/racket/kinsoku.rkt",
                &[
                    ("[(not cell) #t]", "[(not cell) #f]"),
                    (
                        "(define table2 (tables:matrix-of 2))",
                        "(define table2 (tables:matrix-of 1))",
                    ),
                    (
                        "(or base (relaxed? para style before after))",
                        "(and base (relaxed? para style before after))",
                    ),
                ][..],
            ),
            (
                "engines/racket/compose.rkt",
                &racket_candidate_charges()[..],
            ),
            ("engines/racket/compose.rkt", RACKET_REGULAR_WORK),
            (
                "engines/racket/refusal.rkt",
                &[
                    ("(> amount 8000000)", "(>= amount 8000000)"),
                    (
                        "(define reason \"compose.transition-limit\")",
                        "(define reason \"compose.construct-limit\")",
                    ),
                    (
                        "reason 0 (bytes-length (paragraph-source para))",
                        "reason 1 (bytes-length (paragraph-source para))",
                    ),
                ][..],
            ),
        ] {
            let file = project.join(path);
            let source = fs::read_to_string(&file).expect("input");
            for &(before, after) in changes {
                assert_eq!(source.matches(before).count(), 1, "{before}");
                write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
                let failure = extract().expect_err("unverified paragraph budget");
                assert!(
                    failure
                        .to_string()
                        .contains("reference-tab-proof: reader expression differs"),
                    "{after}: {failure}"
                );
            }
            write::file(&file, source.as_bytes()).expect("restore input");
            assert_eq!(extract().expect("restored decoder"), original);
        }
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_paragraphs_check_tabs_and_refusals_before_any_lines() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-construct-break-callers").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/compose.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(validate-tabs para)\n  (refuse-construct-breaks para)",
                "(void)\n  (refuse-construct-breaks para)",
            ),
            (
                "(refuse-construct-breaks para)\n  (refuse-composition-limits para)",
                "(void)\n  (refuse-composition-limits para)",
            ),
            (
                "(refuse-composition-limits para)\n  (define count",
                "(void)\n  (define count",
            ),
            (
                "(pair? (paragraph-tab-stops para))\n            (for/or",
                "(null? (paragraph-tab-stops para))\n            (for/or",
            ),
            (
                "(in-bytes (paragraph-source para))]) (= byte 9)",
                "(in-bytes (paragraph-source para))]) (= byte 10)",
            ),
            (
                "(validate-tabs para)))\n\n(: prepare-page-source",
                "(void)))\n\n(: prepare-page-source",
            ),
            (
                "(struct-copy paragraph body [alignment 'start]) body",
                "(struct-copy paragraph body [alignment 'start] [breaks '()]) body",
            ),
            (
                "(validate-tabs para)\n    (refuse-construct-breaks para)",
                "(refuse-construct-breaks para)\n    (validate-tabs para)",
            ),
            (
                "(refuse-construct-breaks para)\n    (refuse-composition-limits para)",
                "(void)\n    (refuse-composition-limits para)",
            ),
            (
                "(refuse-composition-limits para)\n    (define own",
                "(void)\n    (define own",
            ),
            (
                "(define items (normalize-frames para (with-ruby para style (items-of para style))))\n    (validate-tabs",
                "(define items (normalize-frames body (with-ruby para style (items-of para style))))\n    (validate-tabs",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked construct break callers");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_replies_preserve_the_raised_refusal_and_original_id() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-refusal-fields").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "'code (refusal-code one)\n                  'range",
                "'code \"input.break\"\n                  'range",
            ),
            (
                "'range (list (refusal-offset one) (refusal-end one))",
                "'range (list (refusal-offset one) (add1 (refusal-end one)))",
            ),
            (
                "'protocol protocol 'spec specification 'id id 'response response",
                "'protocol protocol 'spec specification 'id specification 'response response",
            ),
            (
                "'protocol protocol 'spec specification 'id id 'response response",
                "'protocol document-protocol 'spec specification 'id id 'response response",
            ),
            (
                "(lambda ([raised : refusal]) raised)",
                "(lambda ([raised : refusal]) (raise raised))",
            ),
            (
                "(cons lines diagnostics)))",
                "(cons lines (reverse diagnostics))))",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked refusal fields");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_writer_preserves_scalar_values_and_uses_decimal_indices() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-response-bytes").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/json.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(sort (hash-keys value) symbol<?)",
                "(reverse (sort (hash-keys value) symbol<?))",
            ),
            (
                "(write-string (symbol->string key) out)",
                "(display (symbol->string key) out)",
            ),
            (
                "(write-json (hash-ref value key) out)",
                "(write-string (symbol->string key) out)",
            ),
            (
                "(for ([item (in-list value)] [index (in-naturals)])",
                "(for ([item (in-list (reverse value))] [index (in-naturals)])",
            ),
            (
                "(integer? value) (display value out)",
                "(integer? value) (display (abs value) out)",
            ),
            (
                "[(#\\page) (display \"\\\\f\" out)]",
                "[(#\\page) (display \"\\\\b\" out)]",
            ),
            (
                "(if (char<? character #\\space)",
                "(if (char<=? character #\\space)",
            ),
            ("(if (< code 16)", "(if (< code 15)"),
            ("(number->string code 16)", "(number->string code 10)"),
            (
                "(write-char character out))]))",
                "(write-char (char-upcase character) out))]))",
            ),
            ("(write-char #\\: out)", "(write-char #\\, out)"),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked response bytes");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_document_notes_preserve_references_and_complete_cells() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-note-inputs").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/model.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(max 1 (- measure inset)) line check-style",
                "(max 1 (+ measure inset)) line check-style",
            ),
            ("(items 'notes)", "(items 'tables)"),
            (
                "(parse-note item grid line check-style)",
                "(parse-note item #f line check-style)",
            ),
            (
                "(and parallel? grid (page-grid-band grid))",
                "(and grid (page-grid-band grid))",
            ),
            (
                "(if side? 'vertical-rl 'horizontal-tb)",
                "(if side? 'horizontal-tb 'vertical-rl)",
            ),
            (
                "(want-offset \"offset\" (require-field anchor 'offset))\n              text",
                "0\n              text",
            ),
            (
                "(not (= (parallel-area-em area) em))",
                "(= (parallel-area-em area) em)",
            ),
            (
                "(zero? (vector-length (paragraph-clusters (measured-block-text block))))",
                "(positive? (vector-length (paragraph-clusters (measured-block-text block))))",
            ),
            (
                "(measured-note block target index inset parallel?)",
                "(measured-note block target inset index parallel?)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked note inputs");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_document_attachments_preserve_weights_rows_and_repeat_choices() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-document-attachments").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/model.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(hash-ref obj 'weight (lambda () '(2 1)))",
                "(hash-ref obj 'weight (lambda () '(1 2)))",
            ),
            ("(items 'illustrations)", "(items 'tables)"),
            (
                "(unless grid (bad-field line \"a table requires a page\"))",
                "(when grid (bad-field line \"a table requires a page\"))",
            ),
            (
                "(want-positive \"outside\" (cadr weights))",
                "(want-positive \"outside\" (car weights))",
            ),
            (
                "(hash-ref opts 'minimum_cells (lambda () 9))",
                "(hash-ref opts 'minimum_cells (lambda () 8))",
            ),
            ("(hash-has-key? opts 'gap)", "(hash-has-key? opts 'side)"),
            ("(apply + (depths 'caption))", "(apply + (depths 'header))"),
            ("(when (null? row-depths)", "(when (pair? row-depths)"),
            (
                "(alternative? 'repeat_header \"page\" \"every\")",
                "(alternative? 'repeat_header \"every\" \"page\")",
            ),
            (
                "(alternative? 'split_rule \"continuation\" \"both\")",
                "(alternative? 'split_rule \"both\" \"continuation\")",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked illustration and table fields");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_document_marks_require_distinct_names_and_real_body_clusters() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-document-marks").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/model.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(hash-has-key? seen (measured-table-id item))",
                "(hash-has-key? seen (measured-table-target item))",
            ),
            (
                "(ormap measured-block-heading blocks)",
                "(ormap measured-block-note blocks)",
            ),
            (
                "(define ends (ormap measured-block-note blocks))",
                "(define ends (ormap measured-block-heading blocks))",
            ),
            (
                "(or ends (pair? notes) (pair? pictures) (pair? tables))",
                "(or ends (pair? notes) (pair? pictures))",
            ),
            (
                "(cons (endnote-target note) (endnote-offset note))",
                "(cons (endnote-target note) 0)",
            ),
            (
                "(cons (measured-block-id one) (cluster-start item))",
                "(cons (measured-block-id one) (cluster-end item))",
            ),
            (
                "(cons (picture-target pic) (picture-offset pic))",
                "(cons (picture-id pic) (picture-offset pic))",
            ),
            (
                "(cons (measured-table-target item) (measured-table-offset item))",
                "(cons (measured-table-target item) 0)",
            ),
            (
                "(cons (measured-note-target note) (measured-note-offset note))",
                "(cons (measured-note-target note) 0)",
            ),
            (
                "[(eq? mode 'vertical-rl) \"a sidenote must reference the start of a body cluster\"]",
                "[(eq? mode 'horizontal-tb) \"a sidenote must reference the start of a body cluster\"]",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked document references");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_dispatch_keeps_the_grid_and_requires_nonempty_blocks() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-document-preflight").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(if grid\n        (hasheq 'width (page-grid-width grid) 'height (page-grid-height grid)",
                "(if grid\n        (hasheq 'width (page-grid-height grid) 'height (page-grid-width grid)",
            ),
            (
                "'line_extent (page-grid-measure grid))\n        'null))\n  (define pictures",
                "'line_extent (page-grid-width grid))\n        'null))\n  (define pictures",
            ),
            (
                "(if (and grid (pair? (measured-document-blocks document)))",
                "(if (and grid (null? (measured-document-blocks document)))",
            ),
            (
                "(paginated-answer document grid geometry pictures)\n        (continuous-answer",
                "(paginated-answer document grid geometry '())\n        (continuous-answer",
            ),
            (
                "(continuous-answer (measured-document-blocks document) geometry)",
                "(continuous-answer (measured-document-blocks document) 'null)",
            ),
            (
                "(hash-has-key? result 'spreads)) (label-pages",
                "(hash-has-key? result 'lines)) (label-pages",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked document validation and routing");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_continuous_layout_tags_every_row_and_discards_the_prefix_on_refusal() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-continuous-document").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "'diagnostics (reverse notes) 'lines (reverse rows) 'spreads '()",
                "'diagnostics (reverse notes) 'lines rows 'spreads '()",
            ),
            (
                "'range (list at (refusal-end result))",
                "'range (list at (add1 (refusal-end result)))",
            ),
            (
                "(loop (cdr remaining)\n                (for/fold ([acc : (Listof Json) rows])",
                "(loop (reverse (cdr remaining))\n                (for/fold ([acc : (Listof Json) rows])",
            ),
            (
                "(cons (hasheq 'block_id id 'line (line->json one)) acc)",
                "(cons (hasheq 'block_id id 'diagnostic (line->json one)) acc)",
            ),
            (
                "(cons (hasheq 'block_id id 'diagnostic (diagnostic->json note)) acc)",
                "(cons (hasheq 'block_id id 'line (diagnostic->json note)) acc)",
            ),
            (
                "[acc : (Listof Json) notes]) ([note (in-list (cdr result))]",
                "[acc : (Listof Json) rows]) ([note (in-list (cdr result))]",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked continuous document responses");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_paragraph_output_binds_geometry_trims_and_diagnostic_tags() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-paragraph-output").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "([one : line (in-list lines)]) (line->json one)",
                "([one : line (in-list (reverse lines))]) (line->json one)",
            ),
            (
                "'inline_origin (clamp-i32 (line-inline-origin one))",
                "'inline_origin (clamp-i32 (line-block-origin one))",
            ),
            (
                "'advance (clamp-i32 (placed-advance one))",
                "'advance (clamp-i32 (placed-inline one))",
            ),
            (
                "'origin (hasheq 'cluster (placed-index one))",
                "'origin (hasheq 'construct (placed-index one))",
            ),
            (
                "(if found (string found) 'null)",
                "(if found (string found) \"\")",
            ),
            (
                "(if (trimmed-before? one) \"before\" \"after\")",
                "(if (trimmed-before? one) \"after\" \"before\")",
            ),
            (
                "'range (list (widow-diagnostic-start one) (widow-diagnostic-end one))",
                "'range (list (widow-diagnostic-end one) (widow-diagnostic-start one))",
            ),
            (
                "[(tate-chu-yoko) \"tate-chu-yoko\"]",
                "[(tate-chu-yoko) \"identity\"]",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked paragraph output");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_page_preparation_preserves_heading_bounds_and_body_before_notes() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-page-admission").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(> (+ (or (block-heading-first title) 0) (or (block-heading-columns title) 0)) (page-grid-columns grid))",
                "(>= (+ (or (block-heading-first title) 0) (or (block-heading-columns title) 0)) (page-grid-columns grid))",
            ),
            (
                "(or (block-heading-first title) 0) (or (block-heading-columns title) 0)",
                "(or (block-heading-first title) 1) (or (block-heading-columns title) 0)",
            ),
            (
                "(prepare-page-source block pictures tables)",
                "(prepare-page-source block (reverse pictures) tables)",
            ),
            (
                "'code (refusal-code item) 'range (list at (refusal-end item))",
                "'code (refusal-code item) 'range (list at at)",
            ),
            (
                "(and title (or outside? (zero? size)))",
                "(and title (and outside? (zero? size)))",
            ),
            (
                "'code \"layout.heading-does-not-fit\" 'range (list 0 size)",
                "'code \"layout.heading-does-not-fit\" 'range (list 0 0)",
            ),
            (
                "(prepare (cdr rest) (cons item inputs))",
                "(prepare (reverse (cdr rest)) (cons item inputs))",
            ),
            (
                "(define plan (prepare-notes doc grid))",
                "(define plan (let () (prepare-notes doc grid)))",
            ),
            (
                "[notes : (Listof measured-note) (measured-document-notes doc)]",
                "[notes : (Listof measured-note) (reverse (measured-document-notes doc))]",
            ),
            (
                "'block_id key 'code (refusal-code answer) 'range (list at (refusal-end answer))",
                "'block_id key 'code (refusal-code answer) 'range (list at at)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked body and note refusal order");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_note_gap_rounds_the_marked_line_up_before_capacity_checks() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-note-depth").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(define (note-gap row) (quotient (add1 (line-block-extent (marked-line-item row))) 2))",
                "(define (note-gap row) (quotient (line-block-extent (marked-line-item row)) 2))",
            ),
            (
                "(define (note-gap row) (quotient (add1 (line-block-extent (marked-line-item row))) 2))",
                "(define (note-gap row) (quotient (add1 (line-block-extent (marked-line-item row))) 3))",
            ),
            (
                "(>= (measured-note-inset (mark row)) (page-grid-measure grid))",
                "(> (measured-note-inset (mark row)) (page-grid-measure grid))",
            ),
            (
                "(> (+ (line-block-extent (marked-line-item row)) (note-gap row) 2)",
                "(>= (+ (line-block-extent (marked-line-item row)) (note-gap row) 2)",
            ),
            (
                "(> (line-block-extent (marked-line-item r)) cap)) band",
                "(>= (line-block-extent (marked-line-item r)) cap)) band",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked note depth");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_table_checks_keep_the_first_refusal_and_shared_search_inputs() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-table-admission").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(> (measured-table-width item) width)",
                "(>= (measured-table-width item) width)",
            ),
            (
                "(hash-has-key? titles (measured-table-target item))",
                "(hash-has-key? titles (measured-table-id item))",
            ),
            (
                "(ormap (lambda ([height : Integer]) (> height depth)) rows)",
                "(andmap (lambda ([height : Integer]) (> height depth)) rows)",
            ),
            (
                "(+ (measured-table-caption item) (measured-table-header item) (car rows))",
                "(+ (measured-table-caption item) (measured-table-caption item) (car rows))",
            ),
            (
                "(findf invalid-table? tables)",
                "(findf invalid-table? (reverse tables))",
            ),
            (
                "'code \"layout.table-does-not-fit\" 'range (list 0 0)",
                "'code \"layout.table-does-not-fit\" 'range (list 0 1)",
            ),
            (
                "(compose-pages (reverse inputs) grid (note-plan-margin plan))",
                "(compose-pages inputs grid (note-plan-margin plan))",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked table admission");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_page_failure_reads_the_reached_block_and_the_entire_byte_range() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-reached-block").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(vector-ref (list->vector blocks) results)",
                "(vector-ref (list->vector blocks) 0)",
            ),
            (
                "'code (if (measured-block-heading block)",
                "'code (if (not (measured-block-heading block))",
            ),
            (
                "(bytes-length (paragraph-source (measured-block-text block))))\n             (hasheq 'refusal",
                "(add1 (bytes-length (paragraph-source (measured-block-text block)))))\n             (hasheq 'refusal",
            ),
            (
                "'range (list 0 end)))])])]))]",
                "'range (list 1 end)))])])]))]",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked page search refusal");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_inline_placement_requires_the_next_block_to_supply_text() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-heading-pair").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/compose.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(and paired? (inline-strip grid title",
                "(and (not paired?) (inline-strip grid title",
            ),
            (
                "(let ([next (vector-ref sources (add1 source))])",
                "(let ([next (vector-ref sources source)])",
            ),
            (
                "(and (< (add1 source) (vector-length sources))",
                "(and (<= (add1 source) (vector-length sources))",
            ),
            (
                "(not (page-source-heading next))",
                "(page-source-heading next)",
            ),
            ("(not (page-source-note next))", "(page-source-note next)"),
            (
                "(positive? (vector-length (page-source-items next)))",
                "(zero? (vector-length (page-source-items next)))",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked heading pairing");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_table_refusals_scan_the_failed_keys_in_reverse_anchor_order() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-failed-table-choice").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/compose.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(reverse tables))\n           source)]",
                "tables)\n           source)]",
            ),
            (
                "(hash-set! failed (list source first (measured-table-id found)) #t)",
                "(hash-set! failed (list first source (measured-table-id found)) #t)",
            ),
            (
                "(hash-has-key? failed (list source start (measured-table-id t)))",
                "(hash-has-key? failed (list source start (measured-table-target t)))",
            ),
            (
                "(filter (lambda ([t : measured-table]) (and (<= from (measured-table-offset t)) (< (measured-table-offset t) to))) tables)",
                "(filter (lambda ([t : measured-table]) (and (< from (measured-table-offset t)) (< (measured-table-offset t) to))) tables)",
            ),
            (
                "(release-tables closed grid tables from to (if tab?",
                "(release-tables closed grid tables to from (if tab?",
            ),
            (
                "(< (measured-table-offset a) (measured-table-offset b))",
                "(> (measured-table-offset a) (measured-table-offset b))",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked failed table selection");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_pagination_keeps_illustration_bounds_and_refusal_priority() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-illustration-refusals").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(> (extent-inline (picture-size pic)) width)",
                "(>= (extent-inline (picture-size pic)) width)",
            ),
            (
                "(> (extent-block (picture-size pic)) depth)",
                "(>= (extent-block (picture-size pic)) depth)",
            ),
            (
                "(hash-has-key? titles (picture-target pic))))) pictures))",
                "(hash-has-key? titles (picture-target pic))))) (reverse pictures)))",
            ),
            (
                "(and (not invalid) (pair? blocks))",
                "(and (not invalid) (pair? blocks) (pair? pictures))",
            ),
            (
                "'code \"layout.illustration-does-not-fit\" 'range (list 0 0)",
                "'code \"layout.illustration-does-not-fit\" 'range (list 0 1)",
            ),
            (
                "(or invalid (and (pair? pictures) (car pictures))",
                "(or (and (pair? pictures) (car pictures)) invalid",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked illustration refusal order");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_measurements_retain_cluster_roles_and_request_field_priority() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-measured-clusters").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/model.rkt");
        let source = fs::read_to_string(&file).expect("input");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(want-non-negative (format \"cluster ~a advance\" index)",
                "(want-positive (format \"cluster ~a advance\" index)",
            ),
            (
                "(\"digit-group-separator\" . digit-group-separator)",
                "(\"digit-group-separator\" . decimal-point)",
            ),
            (
                "(values start end)]\n    [_ (fail-input \"~a is not a pair of offsets\"",
                "(values end start)]\n    [_ (fail-input \"~a is not a pair of offsets\"",
            ),
            (
                "(read 'inline \"invalid size inline\")",
                "(read 'block \"invalid size inline\")",
            ),
            (
                "(measured-field line \"invalid request clusters\" (lambda () (measured-clusters body source)))",
                "(measured-field line \"invalid request frame\" (lambda () (measured-clusters body source)))",
            ),
            (
                "(parse-size (format \"cluster ~a size\" index) stated)",
                "(parse-size (format \"cluster ~a size\" index) value)",
            ),
            (
                "(validate-paragraph (paragraph-fields body line check-style #f))",
                "(validate-paragraph (paragraph-fields body line check-style #t))",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked measured cluster fields");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn expanded_documents_pass_the_selected_measure_through_the_block_readers() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-document-measure").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/model.rkt");
        let source = fs::read_to_string(&file).expect("grid");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            ("(and columns (< columns 2))", "(and columns (< columns 1))"),
            (
                "(when (> indent 2) (fail-input \"invalid endnote indent\"))",
                "(when (>= indent 2) (fail-input \"invalid endnote indent\"))",
            ),
            (
                "(define cut? (equal? (require-field body 'kind) \"cut-in-heading\"))",
                "(define cut? (equal? (require-field body 'kind) \"run-in-heading\"))",
            ),
            (
                "(hash-set (hash-set text 'line_extent measure) 'writing_mode mode)",
                "(hash-set (hash-set text 'line_extent 1) 'writing_mode mode)",
            ),
            (
                "(identifier body 'id))))\n  (define text",
                "(identifier body 'kind))))\n  (define text",
            ),
            (
                "(equal? (hash-has-key? request 'page) (hash-has-key? request 'line_extent))",
                "(equal? (hash-has-key? request 'page) (hash-has-key? request 'blocks))",
            ),
            (
                "(want-positive \"line_extent\" (require-field request 'line_extent))",
                "(want-positive \"line_extent\" (require-field request 'page))",
            ),
            (
                "(eq? name 'blocks) (require-field request name)",
                "(eq? name 'notes) (require-field request name)",
            ),
            (
                "(parse-block value (symbol->string mode) measure line check-style)",
                "(parse-block value (symbol->string mode) 1 line check-style)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked document measure");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore grid");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn expanded_page_geometry_preserves_the_axes_boundaries_and_label_exceptions() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-page-geometry").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let file = project.join("engines/racket/model.rkt");
        let source = fs::read_to_string(&file).expect("grid");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = racket_geometry_changes();
        for (before, after) in changes.into_iter().chain(racket_label_changes()) {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked page geometry");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore grid");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let direction = extract("page-direction").expect("axes");
        assert_eq!(direction, "page-direction\t0\n");
        let page_reader = crate::reader_proof::Reader::RacketPage;
        page_reader
            .check(project, &direction, crate::reader_proof::Outcome::Accepted)
            .expect("prove the page axis selection");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse axes");
        let flipped = extract("page-direction").expect("reversed axes");
        assert_eq!(flipped, "page-direction\t1\n");
        page_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed selection");
        write::file(&file, source.as_bytes()).expect("restore axes");
        let restored = extract("page-direction").expect("restored axes");
        assert_eq!(restored, direction);
        page_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored selection");
    }

    fn racket_grid_model_changes() -> [(&'static str, &'static str); 4] {
        [
            (
                "(struct page-grid ([width : Positive-Integer] [height : Positive-Integer]",
                "(struct page-grid ([height : Positive-Integer] [width : Positive-Integer]",
            ),
            (
                "(and (hash-has-key? request 'page)\n       (parse-page",
                "(and (hash-has-key? request 'layout)\n       (parse-page",
            ),
            (
                "(parse-page request (want-enum \"writing_mode\" (require-field request 'writing_mode) writing-modes) #f)",
                "(parse-page request (want-enum \"writing_mode\" (require-field request 'mode) writing-modes) #f)",
            ),
            (
                "(parse-page request (want-enum \"writing_mode\" (require-field request 'writing_mode) writing-modes) #f)",
                "(parse-page request (want-enum \"writing_mode\" (require-field request 'writing_mode) writing-modes) 1)",
            ),
        ]
    }

    fn racket_grid_changes() -> [(&'static str, &'static str); 13] {
        [
            (
                "(< (result-index row 'column) (page-grid-columns layout))",
                "(<= (result-index row 'column) (page-grid-columns layout))",
            ),
            (
                "(< (result-index row 'column) (page-grid-columns layout))",
                "(< (result-index row 'page) (page-grid-columns layout))",
            ),
            (
                "(< (result-index row 'column) (page-grid-columns layout))",
                "(> (result-index row 'column) (page-grid-columns layout))",
            ),
            (
                "(< (result-index row 'column) (page-grid-columns layout))",
                "(< (result-index row 'column) (page-grid-measure layout))",
            ),
            (
                "(define layout (recorded-page request))",
                "(define layout (recorded-page (result-object value)))",
            ),
            (
                "(equal? grid (result-geometry layout))",
                "(equal? value (result-geometry layout))",
            ),
            (
                "(lambda ([_ : exn:fail]) #t)])\n          (define layout",
                "(lambda ([_ : exn:fail]) #f)])\n          (define layout",
            ),
            (
                "(for/and : Boolean ([row (in-list lines)])\n                     (<",
                "(for/and : Boolean ([row (in-list spreads)])\n                     (<",
            ),
            (
                "(for/and : Boolean ([row (in-list lines)])\n                     (<",
                "(for/or : Boolean ([row (in-list lines)])\n                     (<",
            ),
            (
                "(if grid\n      (hasheq 'width (page-grid-width grid) 'height",
                "(if grid\n      (hasheq 'width (page-grid-height grid) 'height",
            ),
            (
                "'height (page-grid-height grid) 'line_extent (page-grid-measure grid)",
                "'height (page-grid-width grid) 'line_extent (page-grid-measure grid)",
            ),
            (
                "'line_extent (page-grid-measure grid))\n      'null",
                "'line_extent (page-grid-measure grid))\n      #f",
            ),
            (
                "'line_extent (page-grid-measure grid))\n      'null",
                "'line_extent (page-grid-width grid))\n      'null",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn expanded_document_checks_use_the_page_geometry_and_exclusive_column_limit() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-grid").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("grid");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = racket_grid_changes();
        for (before, after) in changes.into_iter().rev() {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked grid");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore grid");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let model = project.join("engines/racket/model.rkt");
        let page = fs::read_to_string(&model).expect("page model");
        for (before, after) in racket_grid_model_changes() {
            assert_eq!(page.matches(before).count(), 1, "{before}");
            write::file(&model, page.replace(before, after).as_bytes()).expect("change page");
            let failure = extract("json").expect_err("unchecked request grid");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&model, page.as_bytes()).expect("restore page");
        let limit = extract("column-limit").expect("column comparison");
        assert_eq!(limit, "column-limit\t0\n");
        let limit_reader = crate::reader_proof::Reader::RacketColumn;
        limit_reader
            .check(project, &limit, crate::reader_proof::Outcome::Accepted)
            .expect("prove the limit predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse limit");
        let flipped = extract("column-limit").expect("reversed limit");
        assert_eq!(flipped, "column-limit\t1\n");
        limit_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed limit predicate");
        write::file(&file, source.as_bytes()).expect("restore limit");
        let restored = extract("column-limit").expect("restored predicate");
        assert_eq!(restored, limit);
        limit_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    fn racket_note_row_changes() -> [(&'static str, &'static str); 20] {
        [
            (
                "(if (and moved? (not end?))",
                "(if (and (not moved?) (not end?))",
            ),
            (
                "(result-count note (if end? 3 4))",
                "(result-count note (if end? 4 3))",
            ),
            (
                "(define moved? (not (and prior (equal? (note-part-at prior) at))))",
                "(define moved? (not (and prior (equal? (note-part-next prior) at))))",
            ),
            (
                "(eq? (note-part-side prior) side?)",
                "(eq? (note-part-side prior) (not side?))",
            ),
            (
                "(positive? depth) (<= (+ (result-index row 'x) depth)",
                "(zero? depth) (<= (+ (result-index row 'x) depth)",
            ),
            (
                "(<= (+ (result-index row 'x) (result-index line 'block_extent))",
                "(< (+ (result-index row 'x) (result-index line 'block_extent))",
            ),
            (
                "(<= (+ (result-index rule 'y) (result-index rule 'thickness))",
                "(< (+ (result-index rule 'y) (result-index rule 'thickness))",
            ),
            ("(= a (note-part-end prior))", "(= b (note-part-end prior))"),
            (
                "(equal? back (if moved? (note-part-at prior) 'null))",
                "(equal? back (if moved? at 'null))",
            ),
            (
                "(note-part key mark b at next side?)",
                "(note-part key mark a at next side?)",
            ),
            (
                "(define prior (if band? parallel (if end? ending margin)))",
                "(define prior (if band? parallel (if end? margin ending)))",
            ),
            (
                "(if note? 1 0) (if before? 1 0)",
                "(if note? 1 0) (if before? 0 1)",
            ),
            (
                "(not measure?) (recorded-positive",
                "(not measure?) (recorded-length",
            ),
            ("(and measure? body-open?)", "(or measure? body-open?)"),
            ("(not (hash-has-key? ids id))", "(hash-has-key? ids id)"),
            ("(hash-set! ids id 'footnote)", "(hash-set! ids id 'body)"),
            (
                "(values margin part parallel) (values part ending parallel)",
                "(values part margin parallel) (values part ending parallel)",
            ),
            ("(cons id a) #t", "(cons id _end) #t"),
            (
                "(values margin #f parallel)])",
                "(values margin ending parallel)])",
            ),
            (
                "(list final-margin final-endnote final-parallel)",
                "(list final-margin final-margin final-parallel)",
            ),
        ]
    }

    fn racket_parallel_link_changes() -> [(&'static str, &'static str); 6] {
        [
            ("(and band? (even? page))", "(and band? (odd? page))"),
            (
                "(list (add1 page) target start)",
                "(list page target start)",
            ),
            (
                "(hash-remove! pending (list (result-index row 'page) id a))",
                "(hash-remove! pending (list (result-index row 'column) id a))",
            ),
            (
                "(zero? (hash-count pending))",
                "(positive? (hash-count pending))",
            ),
            (
                "(if band? (values margin ending part)",
                "(if band? (values margin part ending)",
            ),
            (
                "(if band? parallel (if end? ending margin))",
                "(if band? ending (if end? ending margin))",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn the_expanded_note_fold_checks_its_source_marks_and_pending_links() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-note-row").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("note row");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = racket_note_row_changes();
        for (before, after) in changes.into_iter().chain(racket_parallel_link_changes()) {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked note row");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore note row");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let separator_reader = crate::reader_proof::Reader::RacketSeparator;
        let separator = extract("first-separator").expect("separator");
        assert_eq!(separator, "first-separator\t0\n");
        separator_reader
            .check(project, &separator, crate::reader_proof::Outcome::Accepted)
            .expect("prove the separator predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse separator");
        let flipped = extract("first-separator").expect("reversed separator");
        assert_eq!(flipped, "first-separator\t1\n");
        separator_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed separator predicate");
        write::file(&file, source.as_bytes()).expect("restore separator");
        let restored = extract("first-separator").expect("restored predicate");
        assert_eq!(restored, separator);
        separator_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn the_expanded_refusal_checks_the_exception_and_ordered_endpoints() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-refusal").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("refusal");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = racket_refusal_changes();
        for (before, after) in changes.into_iter().chain(racket_record_errors()) {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked refusal");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore refusal");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let heading_reader = crate::reader_proof::Reader::RacketHeading;
        let heading = extract("heading-start").expect("heading start comparison");
        assert_eq!(heading, "heading-start\t0\n");
        heading_reader
            .check(project, &heading, crate::reader_proof::Outcome::Accepted)
            .expect("prove the heading predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reverse start");
        let flipped = extract("heading-start").expect("reversed heading");
        assert_eq!(flipped, "heading-start\t1\n");
        heading_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the reversed heading predicate");
        write::file(&file, source.as_bytes()).expect("restore heading");
        let restored = extract("heading-start").expect("restored predicate");
        assert_eq!(restored, heading);
        heading_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn the_expanded_paragraph_preserves_the_field_checks_and_line_width() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-paragraph").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("paragraph");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = racket_paragraph_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked paragraph");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore paragraph");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let width_reader = crate::reader_proof::Reader::RacketLine;
        let width = extract("line-width").expect("width predicate");
        assert_eq!(width, "line-width\t0\n");
        width_reader
            .check(project, &width, crate::reader_proof::Outcome::Accepted)
            .expect("prove the width predicate");
        let (before, after) = changes[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("exclude zero");
        let flipped = extract("line-width").expect("positive width");
        assert_eq!(flipped, "line-width\t1\n");
        width_reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reject the positive width predicate");
        write::file(&file, source.as_bytes()).expect("restore width");
        let restored = extract("line-width").expect("restored predicate");
        assert_eq!(restored, width);
        width_reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored predicate");
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn the_expanded_envelope_preserves_rule_names_and_metadata_presence() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-envelope").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        super::prepare_lean(project).expect("pinned Lean");
        let file = project.join("engines/racket/protocol.rkt");
        let source = fs::read_to_string(&file).expect("envelope");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in racket_envelope_changes() {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change field");
            let failure = extract("json").expect_err("unchecked envelope");
            assert!(
                failure
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore envelope");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let pair = extract("metadata").expect("field presence comparison");
        assert_eq!(pair, "metadata\t1\n");
        let reader = crate::reader_proof::Reader::RacketPair;
        reader
            .check(project, &pair, crate::reader_proof::Outcome::Accepted)
            .expect("prove the paired assertion");
        let test = "(unless (equal? expected? (hash-has-key? envelope 'rules))";
        assert_eq!(source.matches(test).count(), 1);
        write::file(
            &file,
            source
                .replace(test, &test.replace("unless", "when"))
                .as_bytes(),
        )
        .expect("reverse assertion");
        let flipped = extract("metadata").expect("reversed assertion");
        assert_eq!(flipped, "metadata\t0\n");
        reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reversing equality must break the proof");
        write::file(&file, source.as_bytes()).expect("restore assertion");
        let restored = extract("metadata").expect("restored assertion");
        assert_eq!(restored, pair);
        reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored assertion");
    }

    fn racket_scalar_changes() -> [(&'static str, &'static str); 13] {
        [
            ("(<= (- end start) 20)", "(<= (- end start) 19)"),
            ("(= end whole)", "(<= whole end)"),
            (
                "(substring text start end) 10",
                "(substring text start end) 16",
            ),
            (
                "-9223372036854775808 n 9223372036854775807",
                "-9223372036854775807 n 9223372036854775807",
            ),
            ("(outside-integers? #t)", "(outside-integers? #f)"),
            (
                "(define (digit? character)\n  (char<=? #\\0 character #\\9)",
                "(define (digit? character)\n  (char<=? #\\0 character #\\8)",
            ),
            (
                "(= at start) (fail \"expected a digit\")",
                "(= at 0) (fail \"expected a digit\")",
            ),
            ("(at? first '(#\\0))", "(at? start '(#\\0))"),
            ("(at? fraction '(#\\e #\\E))", "(at? fraction '(#\\e))"),
            ("(digits-end text (add1 whole))", "(digits-end text whole)"),
            (
                "(string=? (substring text start end) literal)",
                "(string=? literal literal)",
            ),
            ("(values value end))", "(values value start))"),
            (
                "(define repeated-name? : (Parameterof Boolean) (make-parameter #f))",
                "(define repeated-name? : (Parameterof Boolean) outside-integers?)",
            ),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn the_expanded_reader_preserves_json_numbers_and_literal_boundaries() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-scalars").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(
            project,
            "raco",
            &["make", frontend, "engines/racket/main.rkt"],
        )
        .expect("typed modules");
        let file = project.join("engines/racket/json.rkt");
        let source = fs::read_to_string(&file).expect("JSON reader");
        super::prepare_lean(project).expect("pinned Lean");
        let extract = |mode| super::checked(project, "racket", &[frontend, mode]);
        let original = extract("json").expect("expanded guard program");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in racket_scalar_changes() {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change scalar");
            assert!(
                extract("json")
                    .expect_err("unchecked scalar")
                    .to_string()
                    .contains("reference-tab-proof: reader expression differs"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore");
        assert_eq!(extract("json").expect("restored program"), original);
        let program = extract("decimal").expect("digit conversion bound");
        assert_eq!(program, "decimal\t20\n");
        let reader = crate::reader_proof::Reader::RacketWidth;
        reader
            .check(project, &program, crate::reader_proof::Outcome::Accepted)
            .expect("prove decimal conversion");
        let (before, after) = racket_scalar_changes()[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reduce token width");
        let short = extract("decimal").expect("changed token width");
        assert_eq!(short, "decimal\t19\n");
        reader
            .check(
                project,
                &short,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("minimum integer no longer fits");
        write::file(&file, source.as_bytes()).expect("restore width");
        let restored = extract("decimal").expect("restored token width");
        assert_eq!(restored, program);
        reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove restored token bound");
    }

    fn racket_frame_controls() -> [FramingChange; 9] {
        [
            (
                "= byte 10",
                "= byte 13",
                Some("byte-loop\t268435456\t13\t1048576\n"),
            ),
            (
                "= used 268435456",
                "= used 268435457",
                Some("byte-loop\t268435457\t10\t1048576\n"),
            ),
            (
                "= size 1048576",
                "= size 1048577",
                Some("byte-loop\t268435456\t10\t1048577\n"),
            ),
            ("positive? size", "positive? used", None),
            ("write-byte byte out", "write-byte 0 out", None),
            ("loop (add1 size)", "loop size", None),
            (
                "(get-output-bytes out) (add1 used)",
                "(get-output-bytes out) used",
                None,
            ),
            ("read-byte in", "peek-byte in", None),
            ("exit 2", "exit 1", None),
        ]
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler and Lean"]
    fn the_expanded_byte_loop_preserves_each_record_and_counter() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("racket-byte-loop").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let main = "engines/racket/main.rkt";
        let frontend = "engines/racket/proof/reader.rkt";
        super::checked(project, "raco", &["make", frontend, main]).expect("typed modules");
        let file = project.join(main);
        let original = fs::read_to_string(&file).expect("source");
        let extract = || super::checked(project, "racket", &[frontend, "framing"]);
        super::prepare_lean(project).expect("pinned Lean");
        let reader = crate::reader_proof::Reader::RacketLoop;
        let native = extract().expect("expanded byte loop");
        reader
            .check(project, &native, crate::reader_proof::Outcome::Accepted)
            .expect("prove the original loop");
        assert_eq!(native, "byte-loop\t268435456\t10\t1048576\n");
        for (before, after, expected) in racket_frame_controls() {
            assert_eq!(original.matches(before).count(), 1, "{before}");
            write::file(&file, original.replace(before, after).as_bytes()).expect("changed reader");
            match expected {
                Some(program) => {
                    let changed = extract().expect("changed bound");
                    assert_eq!(changed, program);
                    reader
                        .check(
                            project,
                            &changed,
                            crate::reader_proof::Outcome::Counterexample,
                        )
                        .expect("reject altered byte step");
                },
                None => assert!(
                    extract()
                        .expect_err("unverified loop")
                        .to_string()
                        .contains("reference-tab-proof: reader expression differs"),
                    "{after}"
                ),
            }
        }
        write::file(&file, original.as_bytes()).expect("restore");
        let restored = extract().expect("restored byte loop");
        assert_eq!(restored, native);
        reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("reprove the restored loop");
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn group_ruby_dispatch_rejects_an_inverted_width_guard() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("group-ruby").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production files");
        let path = "engines/racket/ruby.rkt";
        let frontend = "engines/racket/proof/frontend.rkt";
        super::checked(project, "raco", &["make", frontend, path]).expect("typed modules");
        let file = project.join(path);
        let original = fs::read_to_string(&file).expect("ruby planner");
        let extract = || super::checked(project, "racket", &[frontend, "ruby-producers"]);
        extract().expect("production ruby dispatch");
        let guard =
            "(> (total-of (map annotation-advance reading)) (base-advance (vector-ref bases 0)))";
        assert_eq!(original.matches(guard).count(), 1);
        let inverted = original.replace(guard, &guard.replace('>', "<"));
        write::file(&file, inverted.as_bytes()).expect("inverted width guard");
        let message = extract().expect_err("different group distribution");
        assert!(
            message
                .to_string()
                .contains("group ruby must distribute a shorter reading even on one base"),
            "{message}"
        );
        write::file(&file, original.as_bytes()).expect("restore ruby");
        extract().expect("restored ruby dispatch");
    }

    #[test]
    #[ignore = "requires the pinned Racket compiler"]
    fn line_depth_uses_the_expanded_paragraph_and_maximum() {
        let root = shared::workspace_root().expect("root");
        let program = super::checked(
            &root,
            "racket",
            &["engines/racket/proof/frontend.rkt", "line-depth"],
        )
        .expect("expanded line depth");
        assert_eq!(program, "depth\tparagraph\tmax\n");
    }

    #[test]
    fn line_depth_rejects_unknown_and_ambiguous_terms() {
        for report in [
            "",
            "depth\tcell\tmax\n",
            "depth\tparagraph\tplus\n",
            "depth\tparagraph\tmax",
            "depth\tparagraph\tmax\ndepth\tzero\tmax\n",
        ] {
            super::depth_definition(report).expect_err("not a single closed depth term");
        }
    }

    #[test]
    fn line_depth_has_a_kernel_statement_and_two_native_controls() {
        let theorem = "ReferenceTabs.racket_line_depth";
        assert!(THEOREMS.contains(&theorem));
        assert_eq!(
            super::MUTATIONS
                .iter()
                .filter(|control| control.4 == "racket_line_depth")
                .count(),
            2
        );
    }

    #[test]
    fn the_orientation_control_discards_the_result_but_still_calls_the_helper() {
        assert!(super::SOURCE_REFUSALS.contains(&super::ORNAMENT_CONTROL));
        let (_, before, after, _) = super::ORNAMENT_CONTROL;
        let term = before
            .strip_prefix("Layout.attachment_transform = ")
            .and_then(|field| field.strip_suffix(';'))
            .expect("attachment transform expression");
        assert_ne!(before, after);
        assert_eq!(after.matches(term).count(), 1, "{term}");
    }

    #[test]
    fn annotation_inventory_requires_every_option_and_grouping_case() {
        let mut report = String::new();
        for state in ["ordinary", "tcy"] {
            for kind in ["none", "some"] {
                writeln!(&mut report, "priority.{state}.{kind}\tfalse").expect("priority fixture");
            }
        }
        for mode in ["horizontal-tb", "vertical-rl"] {
            for kind in [
                "ruby",
                "tate-chu-yoko",
                "warichu",
                "formula",
                "emphasis-dots",
                "furiwake",
                "jidori",
                "reference-mark",
                "script",
            ] {
                writeln!(&mut report, "grouping.{mode}.{kind}\tfalse").expect("grouping fixture");
            }
        }
        let rendered =
            annotation_order_definition(&report).expect("complete native annotation inventory");
        assert!(rendered.contains("false, some _previous, _candidate"));
        assert!(rendered.contains(".vertical, .tcy"));
        for (input, expected) in [
            (
                String::new(),
                "native annotation priority inventory incomplete",
            ),
            (
                format!("{report}priority.ordinary.none\tfalse\n"),
                "native annotation decision inventory differs",
            ),
            (
                format!("{report}extra\tfalse\n"),
                "native annotation decision inventory differs",
            ),
            (
                report.replace("grouping.vertical-rl.tate-chu-yoko\tfalse\n", ""),
                "native grouping inventory incomplete",
            ),
            (
                report.replace(
                    "grouping.vertical-rl.tate-chu-yoko\tfalse",
                    "grouping.vertical-rl.tate-chu-yoko\t0",
                ),
                "native grouping result is not Boolean",
            ),
        ] {
            let refusal = annotation_order_definition(&input)
                .expect_err("native annotation inventory must fail closed");
            assert_eq!(refusal.to_string(), expected);
        }
    }

    #[test]
    fn reference_arguments_reject_unknown_and_mixed_leaf_scope() {
        for arguments in [
            vec![String::from("--unknown")],
            vec![String::from("--annotation-leaf"), String::from("--unknown")],
            vec![String::from("--attachment-leaf"), String::from("--unknown")],
            vec![String::from("--line-depth-leaf"), String::from("--unknown")],
            vec![String::from("--parallel-leaf"), String::from("--unknown")],
            vec![
                String::from("--annotation-leaf"),
                String::from("--attachment-leaf"),
            ],
            vec![
                String::from("--parallel-leaf"),
                String::from("--annotation-leaf"),
            ],
        ] {
            let refusal = run(&arguments)
                .expect_err("unsupported arguments must refuse before proof execution");
            assert_eq!(
                refusal.to_string(),
                "reference-tab-proof accepts no arguments, --annotation-leaf, --attachment-leaf, --line-depth-leaf, or --parallel-leaf"
            );
        }
        assert!(THEOREMS.contains(&"ReferenceTabs.completion"));
        for theorem in ANNOTATION_THEOREMS {
            assert!(THEOREMS.contains(&theorem));
        }
    }

    #[test]
    fn parallel_inventory_requires_checked_operations_and_both_option_cases() {
        let report = "admission\tfalse\nchecked\tnone\nchk+\tnone\nchk-\tnone\nparallel-reading-origin.0\tnone\nparallel-clearance.0\tnone\nparallel-envelope-step.0\tnone\nparallel-envelope-step.1\tnone\n";
        parallel_definition(report).expect("complete native scalar inventory");
        for broken in [
            String::new(),
            report.replace("chk-\tnone\n", ""),
            report.replace("parallel-envelope-step.1\tnone\n", ""),
            format!("{report}checked\tnone\n"),
            format!("{report}extra\tnone\n"),
            report.replace("admission\tfalse", "admission\t"),
        ] {
            parallel_definition(&broken).expect_err("incomplete or ambiguous scalar inventory");
        }
    }

    #[test]
    fn character_option_inventory_requires_both_defined_variants() {
        let empty = character_definition("").expect_err("missing native option cases");
        assert_eq!(
            empty.to_string(),
            "native character option inventory incomplete"
        );
        let report = "character-tab-offset.none\t_whole\ncharacter-tab-offset.some\t_found\ncharacter-tab-exposure.none\tExposure.whole\ncharacter-tab-exposure.some\t(if _found < _high then Exposure.unaffected else Exposure.whole)\n";
        let definitions = character_definition(report).expect("complete native option cases");
        assert!(definitions.contains("| some _found, _whole => _found"));
        let duplicate = character_definition(&format!("{report}character-tab-offset.none\t0\n"))
            .expect_err("duplicate native option case");
        assert_eq!(
            duplicate.to_string(),
            "native character option inventory differs"
        );
        let unknown = character_definition(&format!("{report}unknown.none\t0\n"))
            .expect_err("unknown native option case");
        assert_eq!(
            unknown.to_string(),
            "native character option inventory differs"
        );
    }

    #[test]
    fn native_inventory_requires_every_language_branch_and_intermediate() {
        let empty = translate("", "").expect_err("empty native inventory");
        assert_eq!(empty.to_string(), "native exposure inventory incomplete");
        let mut branches = String::new();
        for exposure in EXPOSURES {
            writeln!(&mut branches, "{exposure}\t0").expect("fixture row");
        }
        let absent = translate(&branches, &branches).expect_err("absent intermediates");
        assert_eq!(
            absent.to_string(),
            "native intermediate inventory incomplete"
        );
        let duplicate = format!("{branches}even\t0\n");
        let repeated = translate(&duplicate, &branches).expect_err("duplicate native branch");
        assert_eq!(repeated.to_string(), "native exposure inventory differs");
    }

    #[test]
    fn native_ruby_inventory_is_complete_unique_and_closed() {
        let report = "solid_boundary\tfalse\ninterior_weight\tweight\nouter_fallback\tfalse\nannotation_transform\tAnnotationTransform.identity\nattachment_order\t0\n";
        assert!(
            ruby_definition(report)
                .expect("complete native report")
                .contains("def ocamlAnnotation")
        );
        for (input, expected) in [
            (String::new(), "native ruby inventory incomplete"),
            (
                format!("{report}solid_boundary\ttrue\n"),
                "native ruby inventory differs",
            ),
            (
                format!("{report}extra\tfalse\n"),
                "native ruby inventory differs",
            ),
            (
                report.replace("outer_fallback\tfalse\n", ""),
                "native ruby inventory incomplete",
            ),
        ] {
            let refusal = ruby_definition(&input).expect_err("native inventory must fail closed");
            assert_eq!(refusal.to_string(), expected);
        }
    }

    #[test]
    fn attachment_leaf_inventory_requires_exactly_its_native_comparator() {
        let report = "attachment_order\t0\n";
        let definition = attachment_order_definition(report).expect("one actual comparator row");
        assert!(definition.contains("def ocamlAttachmentOrder"));
        for (input, expected) in [
            ("", "native attachment comparator absent"),
            (
                "attachment_order",
                "native attachment comparator row differs",
            ),
            (
                "attachment_order\t",
                "native attachment comparator inventory differs",
            ),
            (
                "unknown\t0\n",
                "native attachment comparator inventory differs",
            ),
            (
                "attachment_order\t0\nattachment_order\t0\n",
                "native attachment comparator inventory differs",
            ),
        ] {
            let refusal = attachment_order_definition(input)
                .expect_err("leaf comparator inventory must fail closed");
            assert_eq!(refusal.to_string(), expected);
        }
    }

    #[test]
    fn racket_ruby_inventory_requires_every_orientation_and_scalar() {
        let mut report = String::from("solid_boundary\tfalse\n");
        for mode in ["horizontal-tb", "vertical-rl"] {
            for frame in ["full-em", "half-em", "proportional"] {
                writeln!(
                    &mut report,
                    "annotation.{mode}.{frame}\tAnnotationTransform.identity"
                )
                .expect("orientation fixture");
            }
        }
        assert!(
            racket_ruby_definition(&report)
                .expect("closed native report")
                .contains("def racketAnnotation")
        );
        for (input, expected) in [
            (String::new(), "native Racket solid predicate absent"),
            (
                format!("{report}solid_boundary\ttrue\n"),
                "native Racket ruby inventory differs",
            ),
            (
                format!("{report}extra\ttrue\n"),
                "native Racket ruby inventory differs",
            ),
            (
                report.replace(
                    "annotation.vertical-rl.proportional\tAnnotationTransform.identity\n",
                    "",
                ),
                "native Racket orientation inventory incomplete",
            ),
        ] {
            let rejected = racket_ruby_definition(&input).expect_err("incomplete native report");
            assert_eq!(rejected.to_string(), expected);
        }
    }

    #[test]
    fn kernel_inventory_requires_exact_statements_and_nonempty_work() {
        let report = AUDIT
            .lines()
            .filter(|line| !line.starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        audit_inventory(&report).expect("frozen kernel audit");
        let empty = audit_inventory("").expect_err("empty kernel audit");
        assert_eq!(empty.to_string(), "reference theorem inventory differs");
        let changed = report.replacen("Int", "Nat", 1);
        assert_ne!(changed, report);
        let drift = audit_inventory(&changed).expect_err("changed kernel theorem type");
        assert_eq!(
            drift.to_string(),
            "reference theorem types, axioms or witnesses differ"
        );
    }

    #[test]
    fn negative_control_requires_failure_in_the_named_theorem() {
        let source = "theorem completion (x : Int) : x = x := by\n  omega\n\ntheorem bounded (x : Int) : x = x := by\n  omega\n";
        assert!(theorem_failure(
            source,
            "ReferenceTabs.lean:2:2: error: omega could not prove",
            "completion"
        ));
        assert!(!theorem_failure(
            source,
            "ReferenceTabs.lean:5:2: error: omega could not prove",
            "completion"
        ));
        assert!(!theorem_failure(
            source,
            "compiler unavailable",
            "completion"
        ));
    }

    #[test]
    fn shared_field_errors_match_the_racket_reader_across_protocols() {
        let root = shared::workspace_root().expect("workspace root");
        let source = |path: &str| fs::read_to_string(root.join(path)).expect("source");
        let model = source("engines/racket/model.rkt");
        let reader = source("engines/racket/proof/reader.rkt");
        let ocaml = source("engines/ocaml/proto/protocol.ml");
        let field = "~a contains the unknown field `~a`";
        for message in [field, "~a has the unsupported value `~a`"] {
            assert_eq!(model.matches(message).count(), 1);
            assert_eq!(reader.matches(message).count(), 1);
        }
        assert!(ocaml.contains(&field.replace("~a", "%s")));
    }

    #[test]
    fn every_control_names_text_that_its_source_holds() {
        let root = shared::workspace_root().expect("workspace root");
        let source = |path: &str| fs::read_to_string(root.join(path)).expect("production source");
        let ocaml = source("engines/ocaml/proto/protocol.ml");
        for (before, after) in ocaml_header_changes()
            .into_iter()
            .chain(ocaml_suite_changes())
        {
            assert_ne!(before, after);
            assert_eq!(ocaml.matches(before).count(), 1, "{before}");
        }
        let racket = source("engines/racket/protocol.rkt");
        for (before, after) in racket_envelope_changes() {
            assert_ne!(before, after);
            assert_eq!(racket.matches(before).count(), 1, "{before}");
        }
        for (path, controls) in ocaml_formula_controls() {
            let text = source(path);
            for &(before, after) in controls {
                assert_ne!(before, after);
                assert_eq!(text.matches(before).count(), 1, "{path}: {before}");
            }
        }
        for (path, before, _, refusal) in super::SOURCE_REFUSALS {
            assert!(source(path).contains(before), "{path}: {refusal}");
        }
        for (path, before, _, occurrences, theorem, _) in super::MUTATIONS {
            let found = source(path).matches(before).count();
            assert_eq!(found, occurrences, "{path}: {theorem}");
        }
    }

    #[test]
    fn the_proof_accepts_both_production_builds() {
        let root = shared::workspace_root().expect("workspace root");
        build_identity(&root).expect("the OCaml and Racket recipes match their proof inputs");
    }

    #[test]
    fn changed_entrypoint_cannot_verify_existing_old_source() {
        let root = shared::workspace_root().expect("workspace root");
        let scratch = write::Scratch::empty("reference-proof-entrypoint").expect("fixture");
        let recipe = fs::read_to_string(root.join("Justfile")).expect("actual recipes");
        write::file(
            &scratch.path().join("Justfile"),
            recipe
                .replace("engines/racket/main.rkt", "engines/racket/other.rkt")
                .as_bytes(),
        )
        .expect("changed entrypoint");
        let source = fs::read(root.join("engines/racket/main.rkt")).expect("old entrypoint");
        write::file(&scratch.path().join("engines/racket/main.rkt"), &source)
            .expect("old source remains");
        let error = build_identity(scratch.path()).expect_err("different production entrypoint");
        assert_eq!(
            error.to_string(),
            "production compiler entrypoint or flags differ"
        );
    }
}
