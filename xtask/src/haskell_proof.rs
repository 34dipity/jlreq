// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Kernel proofs over restricted production AST fragments read by the native GHC frontend.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

use crate::generate::sha256;
use crate::shared::Gate;
use crate::{process, shared, write};

pub(crate) const GATE: Gate = Gate {
    name: "haskell-proof",
    purpose: "the explicitly selected source-bound Haskell proof scope holds",
    reference: "engines/haskell/proof/README.md",
    run,
};

const MODULES: [&str; 10] = [
    "Arithmetic",
    "Constructs",
    "Core",
    "Embed",
    "Main",
    "Model",
    "Normalize",
    "Protocol",
    "Spacing",
    "Spec",
];
const KINDS: [&str; 9] = [
    "Ruby",
    "TateChuYoko",
    "Warichu",
    "Formula",
    "EmphasisDots",
    "Furiwake",
    "Jidori",
    "ReferenceMark",
    "Script",
];
const FORMULA_LOOKUP: &str = "find ((==end) . rangeStart . atomRange) allAtoms >>= mathClass";
const COST_BASELINE: &str = "engines/haskell/proof/LineCostBefore.hs";
const COST_BASELINE_SHA: &str = "052d571d91d2749e50c9c147b6d86d557ff7ad0fa8a12f5cb8cec8f2ca89e99e";
const ARCHIVED_ROTATION: &str = "                   | requestWritingMode req == VerticalRl && placementFrame q == Proportional = RotateClockwise";
const SCRIPT_ROTATION: &str = "                   | requestWritingMode req == VerticalRl &&\n                     (placementFrame q == Proportional || or [contains r (placementRange q) | Script r _ _ <- requestConstructs req]) = RotateClockwise";
const ARCHIVED_SPACE: &str = r"    carriedSpace a = atomClass a == 14 && any (\b -> rangeEnd (atomRange b) == rangeStart (atomRange a) && atomClass b == 4 && atomRole b == SentenceTerminator) allAtoms";
const SUBLINE_SPACE: &str = "    carriedSpace a = atomClass a == 14 && any precedingMark allAtoms\n      where\n        precedingMark :: Atom -> Bool\n        precedingMark b = rangeEnd (atomRange b) == rangeStart (atomRange a)\n          && atomClass b == 4 && atomRole b == SentenceTerminator && sameLineContext req b a";
const THEOREMS: [&str; 42] = [
    "HaskellClassification.adjacent_correct",
    "HaskellClassification.annotation_first_exact",
    "HaskellClassification.annotation_first_prefix",
    "HaskellClassification.annotation_leaf_exact",
    "HaskellClassification.annotation_orientation",
    "HaskellClassification.block_offset_balance",
    "HaskellClassification.block_offset_exact",
    "HaskellClassification.center_fixed",
    "HaskellClassification.center_minimal",
    "HaskellClassification.center_nonnegative",
    "HaskellClassification.center_ordinary",
    "HaskellClassification.classification",
    "HaskellClassification.cluster_key_exact",
    "HaskellClassification.construct_class_exact",
    "HaskellClassification.construct_coverage_exact",
    "HaskellClassification.distinct_positions",
    "HaskellClassification.end_fixed",
    "HaskellClassification.end_minimal",
    "HaskellClassification.end_nonnegative",
    "HaskellClassification.gap_exact",
    "HaskellClassification.gap_nonnegative",
    "HaskellClassification.gap_shift",
    "HaskellClassification.layout_cost_context_shared",
    "HaskellClassification.line_cost_shared",
    "HaskellClassification.payload_erasure",
    "HaskellClassification.prepared_source_equivalent",
    "HaskellClassification.residual_completion",
    "HaskellClassification.residual_exact",
    "HaskellClassification.residual_minimal",
    "HaskellClassification.residual_nonnegative",
    "HaskellClassification.ruby_slot_exact",
    "HaskellClassification.ruby_solid_exact",
    "HaskellClassification.sorted_adjacent_nodup",
    "HaskellClassification.sorted_checker_nodup",
    "HaskellClassification.source_slice_compatible",
    "HaskellClassification.tcy_extent_least",
    "HaskellClassification.tcy_extent_nonnegative",
    "HaskellClassification.tcy_extent_upper_bound",
    "HaskellClassification.tcy_margins",
    "HaskellClassification.trim_balanced",
    "HaskellClassification.trim_before_exact",
    "HaskellClassification.trim_conservation",
];
const REMOVED: [&str; 8] = [
    "GHC_ENVIRONMENT",
    "GHC_PACKAGE_PATH",
    "GHC_FLAGS",
    "GHC_OPTIONS",
    "LEAN_PATH",
    "LEAN_SRC_PATH",
    "LAKE_PACKAGES_DIR",
    "ELAN_TOOLCHAIN",
];
const CABAL_MANIFEST: &str = "engines/haskell/jlreq-engine-haskell.cabal";
const FRONTEND: &str = "engines/haskell/proof/Main.hs";
const CLASSIFIER: &str = "engines/haskell/src/Model.hs";
const CONSTRUCTS: &str = "engines/haskell/src/Constructs.hs";
const TEMPLATE: &str = include_str!("../../engines/haskell/proof/Classification.lean");
const PRODUCTION_DEFAULTS: &str = "def production (_ : Kind) : Expression := .constant false\ndef productionGap : Gap := .unclamped\ndef productionResidual : Gap := .unclamped\ndef productionEnd (_ _ _ _ _ : Int) : Int := 0\ndef productionCenter (_ _ _ _ _ : Int) : Int := 0";
const RUNTIME_DEFAULTS: &str = "def productionTrimBefore (_ : Int) : Int := 0\ndef productionTrimAfter (_ : Int) : Int := 0\ndef productionBlockOffset (_ _ : Int) : Int := 0\ndef productionTcyRightMargin (_ : Int) : Int := 0\ndef productionAdjacent : List Int → Bool\n  | [] => false\n  | [_] => false\n  | _ :: second :: rest => productionAdjacent (second :: rest)\ndef productionDistinct (sorter : List Int → List Int) (values : List Int) : Bool :=\n  productionAdjacent (sorter values)";
const KEY_DEFAULT: &str = "def productionKey (_ : KeyFrame) (_ : Int) (_ : Bool) : Bool := false";
const RUBY_DEFAULT: &str = "def productionRubySolid (_ _ : Int) : Bool := false\ndef productionRubyWeight (_ _ _ : Int) : Int := 0\ndef productionAnnotation (_ : Mode) (_ : KeyFrame) : AnnotationTransform := .identity";
const TCY_DEFAULT: &str = "def productionTcyExtent : List Int → Int\n  | [] => 0\n  | _ :: rest => productionTcyExtent rest";
const CLASS_DEFAULT: &str = "def productionAnnotationClass (_ : ClassConstruct) : Option Int := none\ndef productionTcyKind (_ : ClassConstruct) : Bool := false\ndef productionFormulaKind (_ : ClassConstruct) : Bool := false\ndef productionFirstAnnotation : List ClassConstruct → Option Int\n  | [] => none\n  | _ :: rest => productionFirstAnnotation rest\ndef productionConstructClass (_ : Mode) (ordinary : Int) (_ : Option Int)\n    (_ : List ClassConstruct) : Int := ordinary\ndef productionContains (_ _ _ _ : Int) : Bool := false";
const CLASS_CONSTRUCTS: [&str; 11] = [
    "RubyMono",
    "RubyGroup",
    "RubyJukugo",
    "TateChuYoko",
    "Warichu",
    "Formula",
    "EmphasisDots",
    "Furiwake",
    "Jidori",
    "ReferenceMark",
    "Script",
];
const SOURCE_DEFAULTS: &str = "def productionPrepareSource {Text Bytes Offset : Type} (ops : SourceOperations Text Bytes Offset) (text : Text) : PreparedBytes Bytes := PreparedBytes.mk (ops.encode text)\ndef productionPreparedSlice {Text Bytes Offset : Type} (ops : SourceOperations Text Bytes Offset) (source : PreparedBytes Bytes) (range : SourceRange Offset) : Text := ops.decode (ops.drop range.start source.bytes)\ndef productionSourceSlice {Text Bytes Offset : Type} (ops : SourceOperations Text Bytes Offset) (text : Text) (range : SourceRange Offset) : Text := ops.decode (ops.drop range.start (ops.encode text))";
const NORMALIZE: &str = "engines/haskell/src/Normalize.hs";
const SOURCE_WRAPPER: &str = "sourceSlice txt range = preparedSlice (prepareSource txt) range";
const HISTORICAL_SOURCE: &str = "sourceSlice txt (Range a b) = Encoding.decodeUtf8 (BS.take (b-a) (BS.drop a (Encoding.encodeUtf8 txt)))";
const AUDIT: &str = include_str!("../../engines/haskell/proof/audit.tsv");
const BUILD: &str = "ghc --make -O1 -Wall -Wcompat -Werror -Wincomplete-uni-patterns -Wincomplete-record-updates -Wmissing-export-lists -odir target/haskell/engine -hidir target/haskell/engine -iengines/haskell/src -o {{ haskell_engine }} engines/haskell/app/Main.hs";

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn command(
    directory: &Path,
    executable: &Path,
    arguments: &[&OsStr],
) -> io::Result<process::Finished> {
    process::verifier(directory, executable.as_os_str(), arguments, &REMOVED)
}

fn checked(directory: &Path, executable: &str, arguments: &[&str]) -> io::Result<String> {
    let arguments: Vec<_> = arguments.iter().map(OsStr::new).collect();
    let output = command(directory, Path::new(executable), &arguments)?;
    require_success(&output, executable)?;
    Ok(output.stdout_text()?.to_owned())
}

fn require_success(output: &process::Finished, stage: &str) -> io::Result<()> {
    if output.succeeded() {
        Ok(())
    } else {
        Err(invalid(format!(
            "{stage} failed ({:?}): {}{}",
            output.code,
            output.stdout_text()?,
            output.stderr_text()?
        )))
    }
}

fn module_path(name: &str) -> String {
    let directory = if name == "Main" { "app" } else { "src" };
    format!("engines/haskell/{directory}/{name}.hs")
}

fn pragmas(source: &str) -> io::Result<()> {
    for part in source.split("{-#").skip(1) {
        let (pragma, _) = part
            .split_once("#-}")
            .ok_or_else(|| invalid("unterminated pragma"))?;
        let normalized = pragma.split_whitespace().collect::<Vec<_>>().join(" ");
        if !matches!(
            normalized.as_str(),
            "LANGUAGE OverloadedStrings" | "LANGUAGE TemplateHaskell"
        ) {
            return Err(invalid(format!(
                "unsupported production pragma: {normalized}"
            )));
        }
    }
    Ok(())
}

fn build_identity(root: &Path) -> io::Result<()> {
    let recipe = fs::read_to_string(root.join("Justfile"))?;
    let (_, rest) = recipe
        .split_once("haskell-build: _target-dir\n")
        .ok_or_else(|| invalid("production Haskell build recipe is absent"))?;
    let block = rest
        .split("\n\n")
        .next()
        .ok_or_else(|| invalid("build recipe is empty"))?;
    if block.lines().map(str::trim).collect::<Vec<_>>() != ["mkdir -p target/haskell/engine", BUILD]
    {
        return Err(invalid(
            "production Haskell compiler entrypoint or flags differ",
        ));
    }
    let manifest = fs::read_to_string(root.join(CABAL_MANIFEST))?;
    if manifest.lines().next() != Some("cabal-version: 3.0") {
        return Err(invalid("expected the Cabal version on the first line"));
    }
    let (_, strict) = manifest
        .split_once("common strict\n")
        .ok_or_else(|| invalid("production Cabal compiler settings are absent"))?;
    let settings = "  default-language: Haskell2010\n  ghc-options: -Wall -Wcompat -Werror -Wincomplete-uni-patterns -Wincomplete-record-updates -Wmissing-export-lists\n  build-depends: base ==4.22.*, bytestring ==0.12.*, containers ==0.8.*, directory ==1.3.*, filepath ==1.5.*, process ==1.6.*, template-haskell ==2.24.*, text ==2.1.*";
    if strict.split("\n\n").next() != Some(settings) {
        return Err(invalid("production Cabal compiler settings differ"));
    }
    let (_, executable) = manifest
        .split_once("executable jlreq-engine-haskell\n")
        .ok_or_else(|| invalid("production Cabal executable is absent"))?;
    let expected = "  import: strict\n  hs-source-dirs: app, src\n  main-is: Main.hs\n  other-modules: Arithmetic, Constructs, Core, Embed, Model, Normalize, Protocol, Spacing, Spec";
    if executable.split("\n\n").next() != Some(expected) {
        return Err(invalid("production Cabal module graph differs"));
    }
    Ok(())
}

fn snapshot(root: &Path, destination: &Path) -> io::Result<String> {
    build_identity(root)?;
    let mut paths: Vec<String> = MODULES.iter().map(|name| module_path(name)).collect();
    paths.push(FRONTEND.into());
    paths.extend(
        [
            "appendix-a",
            "folding",
            "ideographs",
            "scripts",
            "questions",
        ]
        .map(|name| format!("spec/derived/{name}.tsv")),
    );
    paths.extend(
        ["table1", "table2", "table3", "table4", "table5", "table6"]
            .map(|name| format!("spec/captured/{name}.en.tsv")),
    );
    paths.extend(
        [
            "Justfile",
            CABAL_MANIFEST,
            "engines/haskell/proof/Classification.lean",
            "engines/haskell/proof/audit.tsv",
            "proofs/lean/Audit.lean",
            "proofs/lean/lean-toolchain",
            "xtask/src/haskell_proof.rs",
            "xtask/src/process.rs",
            COST_BASELINE,
        ]
        .map(str::to_owned),
    );
    let mut identity = String::new();
    for path in paths {
        let source = fs::read(root.join(&path))?;
        if path == COST_BASELINE && sha256(&source) != COST_BASELINE_SHA {
            return Err(invalid("authenticated historical Core source differs"));
        }
        if path == "engines/haskell/proof/Classification.lean" && source != TEMPLATE.as_bytes() {
            return Err(invalid("compiled Lean template is stale; rebuild xtask"));
        }
        if path == "engines/haskell/proof/audit.tsv" && source != AUDIT.as_bytes() {
            return Err(invalid(
                "compiled theorem inventory is stale; rebuild xtask",
            ));
        }
        if path.starts_with("engines/haskell/src/") || path == module_path("Main") {
            pragmas(std::str::from_utf8(&source).map_err(|error| invalid(error.to_string()))?)?;
        }
        if path == module_path("Embed")
            && sha256(&source) != "550ab6203487a73135d3ae76caa662cd0df8ed807ff957099587d9d98e4368f8"
        {
            return Err(invalid("trusted literal embedder differs"));
        }
        writeln!(&mut identity, "{path}\t{}", sha256(&source)).map_err(io::Error::other)?;
        write::file(&destination.join(path), &source)?;
    }
    Ok(sha256(identity.as_bytes()))
}

struct NativeFragments<'a> {
    branches: BTreeMap<&'a str, &'a str>,
    arithmetic: BTreeMap<&'a str, &'a str>,
    reserved: BTreeMap<&'a str, &'a str>,
    runtime: BTreeMap<&'a str, &'a str>,
}

fn parse_native(report: &str) -> io::Result<NativeFragments<'_>> {
    let mut branches = BTreeMap::new();
    let mut arithmetic = BTreeMap::new();
    let mut reserved = BTreeMap::new();
    let mut runtime = BTreeMap::new();
    for line in report.lines() {
        let (kind, term) = line
            .split_once('\t')
            .ok_or_else(|| invalid("malformed native AST report"))?;
        if matches!(
            kind,
            "Normalize.middleDotTrimBefore"
                | "Normalize.middleDotTrimAfter"
                | "Constructs.centeredBlockOffset"
                | "Constructs.tateChuYokoRightMargin"
                | "adjacentEmpty"
                | "adjacentSingleton"
                | "adjacentStep"
                | "distinctPositions"
                | "rubySolid"
                | "rubyWeight"
                | "costSharing"
                | "tcyConsumers"
                | "tcyEmpty"
                | "tcyStep"
                | "classConsumers"
        ) || kind.starts_with("key.")
            || kind.starts_with("annotation.")
            || kind.starts_with("source.")
            || kind.starts_with("class.")
        {
            if term.is_empty() || runtime.insert(kind, term).is_some() {
                return Err(invalid("empty or duplicate native runtime fragment"));
            }
            continue;
        }
        if matches!(kind, "reservedEndGap" | "reservedCenterGap") {
            if term.is_empty() || reserved.insert(kind, term).is_some() {
                return Err(invalid("empty or duplicate native AST reservation"));
            }
            continue;
        }
        if matches!(kind, "tabGap" | "extentResidual") {
            if !matches!(term, "clamped" | "unclamped") || arithmetic.insert(kind, term).is_some() {
                return Err(invalid("unknown or duplicate native AST arithmetic"));
            }
            continue;
        }
        if !KINDS.contains(&kind)
            || !matches!(term, "true" | "false" | "vertical")
            || branches.insert(kind, term).is_some()
        {
            return Err(invalid("unknown or duplicate native AST branch"));
        }
    }
    if branches.len() != KINDS.len() {
        return Err(invalid("native AST branch inventory is incomplete"));
    }
    if runtime.get("costSharing") != Some(&"checked") {
        return Err(invalid("native complete cost-sharing bridge is absent"));
    }
    if runtime.get("tcyConsumers") != Some(&"checked") {
        return Err(invalid(
            "native TCY metric and consumed group bridge is absent",
        ));
    }
    if runtime.get("classConsumers") != Some(&"checked") {
        return Err(invalid(
            "native annotation class and ordered declaration bridge is absent",
        ));
    }
    Ok(NativeFragments {
        branches,
        arithmetic,
        reserved,
        runtime,
    })
}

fn translate(report: &str) -> io::Result<String> {
    let NativeFragments {
        branches,
        arithmetic,
        reserved,
        runtime,
    } = parse_native(report)?;
    let mut definition = String::from("def production : Kind → Expression\n");
    for (kind, term) in branches {
        let expression = if term == "vertical" {
            ".vertical".into()
        } else {
            format!(".constant {term}")
        };
        writeln!(&mut definition, "  | .{kind} => {expression}").map_err(io::Error::other)?;
    }
    for (function, translated) in [
        ("tabGap", "productionGap"),
        ("extentResidual", "productionResidual"),
    ] {
        let shape = arithmetic
            .get(function)
            .ok_or_else(|| invalid("native AST arithmetic inventory is incomplete"))?;
        writeln!(&mut definition, "\ndef {translated} : Gap := .{shape}")
            .map_err(io::Error::other)?;
    }
    for (function, translated) in [
        ("reservedEndGap", "productionEnd"),
        ("reservedCenterGap", "productionCenter"),
    ] {
        let expression = reserved
            .get(function)
            .ok_or_else(|| invalid("native AST reservation inventory is incomplete"))?;
        writeln!(
            &mut definition,
            "\ndef {translated} (position cursor inner outer reserve : Int) : Int := {expression}"
        )
        .map_err(io::Error::other)?;
    }
    if TEMPLATE.matches(PRODUCTION_DEFAULTS).count() != 1 {
        return Err(invalid("Lean production insertion point differs"));
    }
    let source = TEMPLATE.replace(PRODUCTION_DEFAULTS, &definition);
    let source = source.replace(RUNTIME_DEFAULTS, &runtime_definitions(&runtime)?);
    let source = source.replace(KEY_DEFAULT, &key_definition(&runtime)?);
    let source = source.replace(RUBY_DEFAULT, &ruby_definitions(&runtime)?);
    let source = source.replace(TCY_DEFAULT, &tcy_definition(&runtime)?);
    let source = source.replace(CLASS_DEFAULT, &class_definitions(&runtime)?);
    Ok(source.replace(SOURCE_DEFAULTS, &source_definitions(&runtime)?))
}

fn class_definitions(terms: &BTreeMap<&str, &str>) -> io::Result<String> {
    if TEMPLATE.matches(CLASS_DEFAULT).count() != 1 {
        return Err(invalid("native annotation class insertion point differs"));
    }
    let mut expected = Vec::new();
    let mut output = String::new();
    for (native, production, result) in [
        ("annotationClass", "productionAnnotationClass", "Option Int"),
        ("isTateChuYoko", "productionTcyKind", "Bool"),
        ("isFormula", "productionFormulaKind", "Bool"),
    ] {
        writeln!(&mut output, "def {production} : ClassConstruct → {result}")
            .map_err(io::Error::other)?;
        for kind in CLASS_CONSTRUCTS {
            let key = format!("class.{native}.{kind}");
            let term = terms
                .get(key.as_str())
                .ok_or_else(|| invalid("native annotation leaf inventory is incomplete"))?;
            if result == "Bool" {
                if !matches!(*term, "true" | "false") {
                    return Err(invalid("native annotation Boolean fragment differs"));
                }
            } else {
                class_option(term)?;
            }
            writeln!(&mut output, "  | .{kind} => {term}").map_err(io::Error::other)?;
            expected.push(key);
        }
    }
    for key in [
        "class.firstEmpty",
        "class.firstSome",
        "class.firstNone",
        "class.assembly",
        "class.coverage",
    ] {
        expected.push(key.to_owned());
    }
    let actual: Vec<_> = terms
        .keys()
        .filter(|key| key.starts_with("class."))
        .map(|key| (*key).to_owned())
        .collect();
    expected.sort();
    if actual != expected {
        return Err(invalid(
            "native annotation class fragment inventory differs",
        ));
    }
    let empty = terms["class.firstEmpty"];
    class_option(empty)?;
    let some = terms["class.firstSome"];
    let none = terms["class.firstNone"];
    if ![some, none].iter().all(|term| {
        matches!(
            *term,
            "some value"
                | "productionFirstAnnotation rest"
                | "some ((productionFirstAnnotation rest).getD value)"
        )
    }) {
        return Err(invalid("native annotation recursive fragment differs"));
    }
    writeln!(&mut output, "def productionFirstAnnotation : List ClassConstruct → Option Int\n  | [] => {empty}\n  | construct :: rest => match productionAnnotationClass construct with\n    | some value => {some}\n    | none => {none}\ndef productionConstructClass (mode : Mode) (ordinary : Int) (math : Option Int)\n    (constructs : List ClassConstruct) : Int := {}\ndef productionContains (start finish innerStart innerFinish : Int) : Bool := {}", terms["class.assembly"], terms["class.coverage"])
        .map_err(io::Error::other)?;
    Ok(output.trim_end().to_owned())
}

fn class_option(term: &str) -> io::Result<()> {
    let accepted = match term.strip_prefix("some ") {
        Some(number) => match number.parse::<u32>() {
            Ok(value) => i32::try_from(value).is_ok(),
            Err(_) => false,
        },
        None => term == "none",
    };
    if accepted {
        Ok(())
    } else {
        Err(invalid("native annotation optional Int fragment differs"))
    }
}

fn tcy_definition(terms: &BTreeMap<&str, &str>) -> io::Result<String> {
    if TEMPLATE.matches(TCY_DEFAULT).count() != 1 {
        return Err(invalid("native TCY aggregate insertion point differs"));
    }
    let empty = terms
        .get("tcyEmpty")
        .ok_or_else(|| invalid("native TCY empty fragment absent"))?;
    let step = terms
        .get("tcyStep")
        .ok_or_else(|| invalid("native TCY recursive fragment absent"))?;
    Ok(format!(
        "def productionTcyExtent : List Int → Int\n  | [] => {empty}\n  | block :: rest => {step}"
    ))
}

fn source_definitions(terms: &BTreeMap<&str, &str>) -> io::Result<String> {
    const FUNCTIONS: [(&str, &str, &str, &str); 3] = [
        (
            "prepareSource",
            "productionPrepareSource",
            "(text : Text)",
            "PreparedBytes Bytes",
        ),
        (
            "preparedSlice",
            "productionPreparedSlice",
            "(source : PreparedBytes Bytes) (range : SourceRange Offset)",
            "Text",
        ),
        (
            "sourceSlice",
            "productionSourceSlice",
            "(text : Text) (range : SourceRange Offset)",
            "Text",
        ),
    ];
    if TEMPLATE.matches(SOURCE_DEFAULTS).count() != 1
        || terms
            .keys()
            .filter(|name| name.starts_with("source."))
            .count()
            != FUNCTIONS.len()
    {
        return Err(invalid(
            "native source fragment inventory or insertion point differs",
        ));
    }
    let mut definitions = String::new();
    for (function, translated, arguments, result) in FUNCTIONS {
        let key = format!("source.{function}");
        let expression = terms
            .get(key.as_str())
            .ok_or_else(|| invalid("native source fragment absent"))?;
        writeln!(&mut definitions, "def {translated} {{Text Bytes Offset : Type}} (ops : SourceOperations Text Bytes Offset) {arguments} : {result} := {expression}").map_err(io::Error::other)?;
    }
    Ok(definitions)
}

fn ruby_definitions(terms: &BTreeMap<&str, &str>) -> io::Result<String> {
    const ORIENTATIONS: usize = 6;
    let solid = terms
        .get("rubySolid")
        .ok_or_else(|| invalid("native ruby predicate absent"))?;
    let weight = terms
        .get("rubyWeight")
        .ok_or_else(|| invalid("native ruby weight absent"))?;
    let mut definition = format!(
        "def productionRubySolid (before after : Int) : Bool := {solid}\ndef productionRubyWeight (before after weight : Int) : Int := {weight}\ndef productionAnnotation : Mode → KeyFrame → AnnotationTransform\n"
    );
    for mode in ["horizontal", "vertical"] {
        for frame in ["full", "proportional", "half"] {
            let key = format!("annotation.{mode}.{frame}");
            let term = terms
                .get(key.as_str())
                .ok_or_else(|| invalid("native annotation branch absent"))?;
            if !matches!(*term, ".identity" | ".clockwise") {
                return Err(invalid("native annotation result differs"));
            }
            writeln!(&mut definition, "  | .{mode}, .{frame} => {term}")
                .map_err(io::Error::other)?;
        }
    }
    if TEMPLATE.matches(RUBY_DEFAULT).count() != 1
        || terms
            .keys()
            .filter(|name| name.starts_with("annotation."))
            .count()
            != ORIENTATIONS
    {
        return Err(invalid(
            "native annotation inventory or insertion point differs",
        ));
    }
    Ok(definition)
}

fn key_definition(terms: &BTreeMap<&str, &str>) -> io::Result<String> {
    const FRAME_COUNT: usize = 3;
    const MEMBERSHIP_COUNT: usize = 2;
    let mut definition = String::from("def productionKey : KeyFrame → Int → Bool → Bool\n");
    for frame in ["full", "proportional", "half"] {
        for listed in ["false", "true"] {
            let name = format!("key.{frame}.{listed}");
            let term = terms
                .get(name.as_str())
                .ok_or_else(|| invalid("native key fragment absent"))?;
            writeln!(&mut definition, "  | .{frame}, count, {listed} => {term}")
                .map_err(io::Error::other)?;
        }
    }
    if TEMPLATE.matches(KEY_DEFAULT).count() != 1
        || terms.keys().filter(|name| name.starts_with("key.")).count()
            != FRAME_COUNT * MEMBERSHIP_COUNT
    {
        return Err(invalid("native key inventory or insertion point differs"));
    }
    Ok(definition)
}

fn runtime_definitions(terms: &BTreeMap<&str, &str>) -> io::Result<String> {
    let term = |name| {
        terms
            .get(name)
            .copied()
            .ok_or_else(|| invalid("native runtime fragment absent"))
    };
    let mut definitions = String::new();
    for (name, function, parameters) in [
        (
            "Normalize.middleDotTrimBefore",
            "productionTrimBefore",
            "surplus",
        ),
        (
            "Normalize.middleDotTrimAfter",
            "productionTrimAfter",
            "surplus",
        ),
        (
            "Constructs.centeredBlockOffset",
            "productionBlockOffset",
            "lineDepth blockDepth",
        ),
        (
            "Constructs.tateChuYokoRightMargin",
            "productionTcyRightMargin",
            "surplus",
        ),
    ] {
        writeln!(
            &mut definitions,
            "def {function} ({parameters} : Int) : Int := {}",
            term(name)?
        )
        .map_err(io::Error::other)?;
    }
    writeln!(&mut definitions, "def productionAdjacent : List Int → Bool\n  | [] => {}\n  | [_] => {}\n  | first :: second :: rest => {}", term("adjacentEmpty")?, term("adjacentSingleton")?, term("adjacentStep")?).map_err(io::Error::other)?;
    let input = match term("distinctPositions")? {
        "sorted" => "(sorter values)",
        "input" => "values",
        _ => return Err(invalid("unknown native sorting composition")),
    };
    writeln!(&mut definitions, "def productionDistinct (sorter : List Int → List Int) (values : List Int) : Bool :=\n  productionAdjacent {input}").map_err(io::Error::other)?;
    if TEMPLATE.matches(RUNTIME_DEFAULTS).count() != 1 {
        return Err(invalid("Lean runtime insertion point differs"));
    }
    Ok(definitions)
}

fn frontend(root: &Path) -> io::Result<String> {
    let output = extract(root)?;
    require_success(&output, "native GHC AST frontend")?;
    translate(output.stdout_text()?)
}

fn extract(root: &Path) -> io::Result<process::Finished> {
    let libdir = checked(root, "ghc", &["--print-libdir"])?;
    let executable = root.join("frontend");
    command(
        root,
        &executable,
        &[OsStr::new(libdir.trim()), OsStr::new("load")],
    )
}

const REJECTIONS: [(&str, &str, &str, &str); 95] = [
    (
        CONSTRUCTS,
        "tateChuYokoRightMargin (max 0 (baseHeight-sum",
        "tateChuYokoRightMargin (max 0 (room-sum",
        "TCY right margin must consume the line depth",
    ),
    (
        CONSTRUCTS,
        "baseHeight-sum [atomRaw a | a <- atoms,contains r",
        "baseHeight-sum [atomOwn a | a <- atoms,contains r",
        "TCY right margin must consume the line depth",
    ),
    (
        CLASSIFIER,
        "data RubyKind = Mono | Group | Jukugo deriving (Eq, Show)",
        "data RubyKind = Mono | Group | Jukugo | ExtraRubyKind deriving (Eq, Show)",
        "RubyKind domain differs",
    ),
    (
        NORMALIZE,
        "{ atomIndex :: !Int, atomRange :: !Range, atomText :: !Text\n  , atomSize :: !Size, atomFrame :: !Frame, atomRole :: !Role\n  , atomClass :: !Int",
        "{ atomClass :: !Int, atomRange :: !Range, atomText :: !Text\n  , atomSize :: !Size, atomFrame :: !Frame, atomRole :: !Role\n  , atomIndex :: !Int",
        "prepared atom native field layout differs",
    ),
    (
        NORMALIZE,
        "class' = constructClass (requestWritingMode request) ordinary (mathClass txt) (map snd constructs)",
        "class' = constructClass VerticalRl ordinary (mathClass txt) (map snd constructs)",
        "annotation consumed class must use actual mode, ordinary class, math text and memberships",
    ),
    (
        NORMALIZE,
        "class' = constructClass (requestWritingMode request) ordinary (mathClass txt) (map snd constructs)",
        "class' = constructClass (requestWritingMode request) ordinary (mathClass \"+\") (map snd constructs)",
        "annotation consumed class must use actual mode, ordinary class, math text and memberships",
    ),
    (
        NORMALIZE,
        "class' = constructClass (requestWritingMode request) ordinary (mathClass txt) (map snd constructs)",
        "class' = constructClass (requestWritingMode request) ordinary (mathClass txt) (map snd (reverse constructs))",
        "annotation consumed class must use actual mode, ordinary class, math text and memberships",
    ),
    (
        NORMALIZE,
        "class' = constructClass (requestWritingMode request) ordinary (mathClass txt) (map snd constructs)",
        "class' = const ordinary (constructClass (requestWritingMode request) ordinary (mathClass txt) (map snd constructs))",
        "annotation consumed class must use actual mode, ordinary class, math text and memberships",
    ),
    (
        NORMALIZE,
        "ordinary = classify (requestStyle request) (requestWritingMode request) frame size role txt",
        "ordinary = classify (requestStyle request) (requestWritingMode request) frame size role \"\"",
        "annotation ordinary fallback must classify the actual Atom inputs",
    ),
    (
        NORMALIZE,
        "zip [0..] (requestConstructs request)",
        "zip [0..] (reverse (requestConstructs request))",
        "annotation memberships must traverse actual request declarations in order",
    ),
    (
        NORMALIZE,
        "constructRange k `contains` r",
        "r `contains` constructRange k",
        "annotation memberships must retain actual covering construct ranges",
    ),
    (
        NORMALIZE,
        "constructs = [(i,k) |",
        "constructs = [(0,k) |",
        "annotation memberships must preserve the actual declaration and index pair",
    ),
    (
        NORMALIZE,
        "normalize request = zipWith atom [0..] (shapedClusters shape)",
        "normalize request = const [] $ zipWith atom [0..] (shapedClusters shape)",
        "annotation class must be consumed by the actual normalized cluster loop",
    ),
    (
        NORMALIZE,
        "else case firstAnnotationClass constructs of",
        "else case firstAnnotationClass (reverse constructs) of",
        "annotation assembly operation is outside the native scalar fragment",
    ),
    (
        NORMALIZE,
        "firstAnnotationClass (construct:rest) = case annotationClass construct of",
        "firstAnnotationClass (construct:rest) = case annotationClass (Formula (Range 0 0)) of",
        "annotation search must classify its actual head construct",
    ),
    (
        NORMALIZE,
        "Nothing -> firstAnnotationClass rest",
        "Nothing -> firstAnnotationClass (construct:rest)",
        "annotation search result must preserve its selected head class or actual tail recursion",
    ),
    (
        NORMALIZE,
        "Just value -> Just value",
        "Just value -> Just 0",
        "annotation search result must preserve its selected head class or actual tail recursion",
    ),
    (
        NORMALIZE,
        "role = clusterRole c",
        "role = TextRole",
        "annotation ordinary role must use the actual cluster role",
    ),
    (
        CLASSIFIER,
        "rangeStart :: !Int, rangeEnd :: !Int",
        "rangeEnd :: !Int, rangeStart :: !Int",
        "source range offsets must retain builtin Int",
    ),
    (
        CLASSIFIER,
        "Ruby r _ _ _ -> r",
        "Ruby r _ _ _ -> Range 0 0",
        "annotation range projection must return its actual first range field",
    ),
    (
        CLASSIFIER,
        "sizeInline :: !Unit, sizeBlock :: !Unit",
        "sizeBlock :: !Unit, sizeInline :: !Unit",
        "TCY Size native axis layout or Integer domain differs",
    ),
    (
        "engines/haskell/src/Protocol.hs",
        "Size <$> required \"inline\" positive fields <*> required \"block\" positive fields",
        "Size <$> required \"block\" positive fields <*> required \"inline\" positive fields",
        "TCY protocol Size must consume its actual inline and block wire fields",
    ),
    (
        CONSTRUCTS,
        "tateChuYokoExtent (atom:rest) = max (sizeBlock (atomSize atom))",
        "tateChuYokoExtent (atom:rest) = max (sizeInline (atomSize atom))",
        "TCY aggregate must read the actual member effective block size",
    ),
    (
        CONSTRUCTS,
        "(tateChuYokoExtent rest)",
        "(tateChuYokoExtent [])",
        "TCY aggregate recursion must consume the strict actual tail",
    ),
    (
        CONSTRUCTS,
        "tateChuYokoExtent atoms,max baseHeight",
        "sizeInline (shapedSize (requestText req)),max baseHeight",
        "TCY returned width must consume its actual members' aggregate",
    ),
    (
        CONSTRUCTS,
        "tateChuYokoExtent atoms,max baseHeight",
        "tateChuYokoExtent (take 1 atoms),max baseHeight",
        "TCY returned width must consume its actual members' aggregate",
    ),
    (
        CONSTRUCTS,
        "TateChuYoko {} -> (zipWith tcy atoms (tailSums (map atomRaw atoms)),tateChuYokoExtent atoms,max baseHeight (sum (map atomRaw atoms)),Nothing)",
        "TateChuYoko {} -> let _unusedWidth = tateChuYokoExtent atoms in (zipWith tcy atoms (tailSums (map atomRaw atoms)),1000,max baseHeight (sum (map atomRaw atoms)),Nothing)",
        "TCY geometry must be a complete tuple",
    ),
    (
        CONSTRUCTS,
        "Piece members ps w h a lastAtom",
        "Piece members ps (w+1) h a lastAtom",
        "TCY returned Piece fields must consume actual geometry names",
    ),
    (
        CONSTRUCTS,
        "offLineConstruct (requestWritingMode req) k ||",
        "offLineConstruct VerticalRl k ||",
        "TCY structure mode must come from its actual request",
    ),
    (
        CONSTRUCTS,
        "span (any ((==index) . fst) . atomConstructs) allAtoms",
        "span (any ((/=index) . fst) . atomConstructs) allAtoms",
        "TCY member span must test its actual construct index",
    ),
    (
        CONSTRUCTS,
        "x { atomConstructs = filter keepInRow (atomConstructs x) }",
        "x { atomConstructs = filter keepInRow (atomConstructs x),atomSize=Size 1000 1000 }",
        "TCY member stripping must preserve every effective metric field",
    ),
    (
        NORMALIZE,
        "size = fromMaybe (shapedSize shape) (clusterSize c)",
        "size = shapedSize shape",
        "TCY member metrics must retain actual cluster size overrides",
    ),
    (
        CONSTRUCTS,
        "pieceWidth :: !Unit, pieceHeight :: !Unit",
        "pieceHeight :: !Unit, pieceWidth :: !Unit",
        "TCY Piece native field layout differs",
    ),
    (
        CONSTRUCTS,
        "case filter (structural . snd) cs of",
        "case cs of",
        "TCY group filter must consume actual construct membership",
    ),
    (
        CONSTRUCTS,
        "Just (foldl (\\outer candidate -> if constructRange (snd candidate) `contains` constructRange (snd outer) then candidate else outer) c rest)",
        "Just (0,snd c)",
        "TCY outer group must select from the actual filtered memberships",
    ),
    (
        "engines/haskell/src/Core.hs",
        "atoms = normalize req",
        "atoms = normalize (req { requestText = (requestText req) { shapedSource = Text.reverse (shapedSource (requestText req)) } })",
        "layout must share its unique outer normalization of the same request",
    ),
    (
        "engines/haskell/src/Core.hs",
        "lineCost req atoms selected geometry e (candidateKind c) widow",
        "lineCost (req { requestWidowMinimum = Nothing }) atoms selected geometry e (candidateKind c) widow",
        "actual layout cost call must receive the same request and full shared atoms",
    ),
    (
        "engines/haskell/src/Core.hs",
        "lineCost req allAtoms atoms geometry end kind widow = (overrun,",
        "lineCost req allAtoms atoms geometry end kind widow = allAtoms `seq` (overrun,",
        "complete lineCost Core differs from the authenticated let lift",
    ),
    (
        "engines/haskell/src/Core.hs",
        "in (totalV,totalR,s,Kept totalV totalR",
        "in (totalV,totalR,e,Kept totalV totalR",
        "complete layout Core differs beyond the authenticated shared argument",
    ),
    (
        "engines/haskell/src/Core.hs",
        "let members = filter (contains r . atomRange) allAtoms",
        "let members = filter (contains r . atomRange) atoms",
        "complete lineCost Core differs from the authenticated let lift",
    ),
    (
        "engines/haskell/src/Core.hs",
        "inside end whole && Formula whole `elem` requestConstructs req",
        "inside end whole || Formula whole `elem` requestConstructs req",
        "complete lineCost Core differs from the authenticated let lift",
    ),
    (
        "engines/haskell/src/Core.hs",
        "Formula whole `elem` requestConstructs req",
        "length (filter (==Formula whole) (requestConstructs req)) == 1",
        "complete lineCost Core differs from the authenticated let lift",
    ),
    (
        "engines/haskell/src/Core.hs",
        "let whole = Range 0 (sourceEnd req) in",
        "let whole = Range 0 end in",
        "complete lineCost Core differs from the authenticated let lift",
    ),
    (
        "engines/haskell/src/Core.hs",
        "Just 18 -> 5184000000",
        "Just 18 -> 10368000000",
        "complete lineCost Core differs from the authenticated let lift",
    ),
    (
        "engines/haskell/src/Core.hs",
        "Just 17 -> 0\n        Just 18 -> 5184000000",
        "Just 17 -> 5184000000\n        Just 18 -> 0",
        "complete lineCost Core differs from the authenticated let lift",
    ),
    (
        "engines/haskell/src/Core.hs",
        FORMULA_LOOKUP,
        "find ((==end) . rangeStart . atomRange) atoms >>= mathClass",
        "complete lineCost Core differs from the authenticated let lift",
    ),
    (
        "engines/haskell/src/Core.hs",
        "if kind == Discretionary && not final then 5184000 else 0",
        "if kind == Discretionary && not final then 5184001 else 0",
        "complete lineCost Core differs from the authenticated let lift",
    ),
    (
        "engines/haskell/src/Core.hs",
        "lineCost req atoms selected geometry e (candidateKind c) widow",
        "lineCost req selected selected geometry e (candidateKind c) widow",
        "actual layout cost call must receive the same request and full shared atoms",
    ),
    (
        "engines/haskell/src/Core.hs",
        "lineCost req atoms selected geometry e (candidateKind c) widow",
        "lineCost req atoms atoms geometry e (candidateKind c) widow",
        "complete layout Core differs beyond the authenticated shared argument",
    ),
    (
        "engines/haskell/src/Core.hs",
        "totalR = costBound (keptBadness prefix+r)",
        "totalR = costBound (keptBadness prefix)\n                              _unusedCost = r",
        "complete layout Core differs beyond the authenticated shared argument",
    ),
    (
        "engines/haskell/src/Core.hs",
        "placementInline = clamp32 (placementInline p+origin)",
        "placementInline = clamp32 (placementInline p)",
        "Core source outside the authenticated cost and layout functions changed",
    ),
    (
        "engines/haskell/src/Core.hs",
        SCRIPT_ROTATION,
        ARCHIVED_ROTATION,
        "Core source outside the authenticated cost and layout functions changed",
    ),
    (
        "engines/haskell/src/Core.hs",
        SUBLINE_SPACE,
        ARCHIVED_SPACE,
        "Core source outside the authenticated cost and layout functions changed",
    ),
    (
        "engines/haskell/src/Core.hs",
        "gaps = holdReadings req atoms pieces (zipWith gap pieces (map Just (drop 1 pieces) ++ [Nothing]))",
        "gaps = zipWith gap pieces (map Just (drop 1 pieces) ++ [Nothing])",
        "Core source outside the authenticated cost and layout functions changed",
    ),
    (
        "engines/haskell/src/Core.hs",
        "texts = map (preparedSlice source . clusterRange) (shapedClusters shape)",
        "texts = []\n    _texts = map (preparedSlice source . clusterRange) (shapedClusters shape)",
        "pair validation must map its actual shaped clusters",
    ),
    (
        "engines/haskell/src/Core.hs",
        "source = prepareSource (shapedSource shape)",
        "source = prepareSource Text.empty",
        "prepared source must encode the actual shaped owner",
    ),
    (
        "engines/haskell/src/Core.hs",
        "zip texts (drop 1 texts)",
        "zip texts (drop 2 texts)",
        "pair validation must compare immediate text neighbors",
    ),
    (
        "engines/haskell/src/Core.hs",
        "pairedEdges shape = map splits (zip texts (drop 1 texts))",
        "pairedEdges shape = []",
        "pair validation must return its actual predicate",
    ),
    (
        "engines/haskell/src/Core.hs",
        "Map.member (Text.pack [left,right]) listings",
        "Map.member (Text.pack [left,left]) listings",
        "pair predicate must inspect the actual boundary key",
    ),
    (
        CONSTRUCTS,
        "source = prepareSource (shapedSource (requestText req))",
        "source = prepareSource Text.empty",
        "ruby prepared cache must encode its actual shaped owner",
    ),
    (
        CONSTRUCTS,
        "let source = prepareSource (shapedSource shape)\n                       in concatMap",
        "let source = prepareSource (shapedSource (requestText req))\n                       in concatMap",
        "ruby prepared cache must encode its actual shaped owner",
    ),
    (
        CONSTRUCTS,
        "concatMap (ruby i kind shape source)",
        "concatMap (ruby i kind shape (prepareSource Text.empty))",
        "ruby run callback must receive its actual reading cache and run producer",
    ),
    (
        CONSTRUCTS,
        "let source = prepareSource (shapedSource shape)\n                       in concatMap (ruby i kind shape source)",
        "concatMap (ruby i kind shape (prepareSource (shapedSource shape)))",
        "ruby reading cache must be bound outside the actual run callback",
    ),
    (
        CONSTRUCTS,
        "internal = rubyWeights (if jis then 2 else 1) (map (rubyTextClass req shape source) cs)",
        "internal = []\n                  _internal = rubyWeights (if jis then 2 else 1) (map (rubyTextClass req shape source) cs)",
        "ruby slot production call differs",
    ),
    (
        CONSTRUCTS,
        "internal = rubyWeights (if jis then 2 else 1) (map (rubyTextClass req (requestText req) source) (annotationClusters (requestText req) (rubyBase r)))",
        "internal = []\n        _internal = rubyWeights (if jis then 2 else 1) (map (rubyTextClass req (requestText req) source) (annotationClusters (requestText req) (rubyBase r)))",
        "ruby slot production call differs",
    ),
    (
        CONSTRUCTS,
        "(fromMaybe (shapedFrame shape) (clusterFrame cluster)) (fromMaybe (shapedSize shape) (clusterSize cluster)) TextRole",
        "(shapedFrame shape) (fromMaybe (shapedSize shape) (clusterSize cluster)) TextRole",
        "ruby classification must use ordinary TextRole and effective cluster metrics",
    ),
    (
        CONSTRUCTS,
        "preparedSlice source (clusterRange cluster)",
        "preparedSlice source (Range 0 1)",
        "ruby classification must read the actual neighboring source cluster",
    ),
    (
        "engines/haskell/src/Protocol.hs",
        "ensure (clusterKeyAdmitted (fromMaybe (shapedFrame text) (clusterFrame one)) (toInteger (Text.length piece)) (Map.member piece listings)) \"input.cluster-covers-multiple-keys: a non-proportional shaped cluster may cover only one Appendix A key\"",
        "let _validation = ensure (clusterKeyAdmitted (fromMaybe (shapedFrame text) (clusterFrame one)) (toInteger (Text.length piece)) (Map.member piece listings)) \"input.cluster-covers-multiple-keys: a non-proportional shaped cluster may cover only one Appendix A key\"\n      pure ()",
        "cluster key production call differs",
    ),
    (
        "engines/haskell/src/Protocol.hs",
        "mapM_ validateKey (shapedClusters text)",
        "let _validation = mapM_ validateKey (shapedClusters text)\n  pure ()",
        "prepared key callback must traverse the actual shaped clusters",
    ),
    (
        NORMALIZE,
        "txt = preparedSlice source r",
        "txt = \"\"\n        _prepared = preparedSlice source r",
        "prepared atom source call differs",
    ),
    (
        "engines/haskell/src/Protocol.hs",
        "preparedSlice source r == Text.singleton '\\t'",
        "let _prepared=preparedSlice source r,True",
        "prepared tab predicate must consume the sliced text",
    ),
    (
        NORMALIZE,
        "Atom (..), PreparedSource,",
        "Atom (..), PreparedSource (..),",
        "prepared source representation or constructor export differs",
    ),
    (
        "engines/haskell/src/Protocol.hs",
        "source = prepareSource (shapedSource text)\n    validateKey",
        "source = prepareSource Text.empty\n    validateKey",
        "prepared source must encode the actual shaped owner",
    ),
    (
        "engines/haskell/src/Protocol.hs",
        "preparedSlice source (clusterRange one)",
        "preparedSlice source (Range 0 1)",
        "cluster key must inspect the actual prepared source and cluster range",
    ),
    (
        "engines/haskell/src/Protocol.hs",
        "mapM_ validateKey (shapedClusters text)",
        "mapM_ validateKey []",
        "prepared key callback must traverse the actual shaped clusters",
    ),
    (
        NORMALIZE,
        "txt = preparedSlice source r",
        "txt = preparedSlice source (Range 0 1)",
        "prepared atom source call differs",
    ),
    (
        "engines/haskell/src/Protocol.hs",
        "preparedSlice source r ==",
        "preparedSlice source (Range 0 1) ==",
        "prepared tab source call differs",
    ),
    (
        CONSTRUCTS,
        "TextRole (preparedSlice source (clusterRange cluster))",
        "(clusterRole cluster) (preparedSlice source (clusterRange cluster))",
        "ruby classification must use ordinary TextRole and effective cluster metrics",
    ),
    (
        CONSTRUCTS,
        "TextRole (preparedSlice source (clusterRange cluster))",
        "TextRole \"a\"",
        "ruby classification must read the actual neighboring source cluster",
    ),
    (
        CONSTRUCTS,
        "zipWith boundary classes (drop 1 classes)",
        "zipWith boundary classes (drop 2 classes)",
        "ruby weights must pair each class with its immediate successor",
    ),
    (
        CONSTRUCTS,
        "annotationTransform (requestWritingMode req) (fromMaybe (shapedFrame shape) (clusterFrame c))",
        "annotationTransform (requestWritingMode req) (shapedFrame shape)",
        "annotation transform must use paragraph mode and the actual cluster effective frame",
    ),
    (
        CLASSIFIER,
        "Identity | RotateClockwise | TateChuYokoTransform",
        "Identity | RotateClockwise | TateChuYokoTransform | ExtraTransform",
        "Transform domain differs",
    ),
    (
        "engines/haskell/src/Model.hs",
        "data WritingMode = HorizontalTb | VerticalRl deriving (Eq, Show)",
        "data WritingMode = HorizontalTb | VerticalRl deriving (Show)\ninstance Eq WritingMode where\n  (==) _ _ = True",
        "WritingMode domain or derived equality differs",
    ),
    (
        "engines/haskell/src/Model.hs",
        "type Unit = Integer",
        "type Unit = Int",
        "Model.Unit must resolve to builtin Integer",
    ),
    (
        "engines/haskell/src/Model.hs",
        "HorizontalTb | VerticalRl",
        "HorizontalTb | VerticalRl | ExtraMode",
        "WritingMode domain or derived equality differs",
    ),
    (
        "engines/haskell/src/Model.hs",
        "| Script !Range !ShapedText",
        "| Script !Range !ShapedText | ExtraConstruct",
        "Construct domain differs",
    ),
    (
        CLASSIFIER,
        "Warichu {} -> True",
        "Warichu payload -> True",
        "classifier patterns must ignore every payload",
    ),
    (
        CLASSIFIER,
        "Warichu {} -> True",
        "Warichu {} -> not False",
        "expression is outside the classifier fragment",
    ),
    (
        CLASSIFIER,
        "Script {} -> False",
        "Script {} -> False\n  where\n    (==) _ _ = True",
        "local bindings are outside the classifier fragment",
    ),
    (
        "engines/haskell/src/Protocol.hs",
        "adjacentDifferent (b:rest)",
        "adjacentDifferent (a:b:rest)",
        "adjacent recursive argument must be the strict list tail",
    ),
    (
        "engines/haskell/src/Protocol.hs",
        "adjacentDifferent (sort positions)",
        "adjacentDifferent (reverse positions)",
        "distinct checker must use the standard sort over its input",
    ),
    (
        "engines/haskell/src/Normalize.hs",
        "surplus = max 0 (raw-half)",
        "surplus = min 0 (raw-half)",
        "middle-dot surplus must be clamped nonnegative",
    ),
    (
        "engines/haskell/src/Protocol.hs",
        "Map.member piece listings",
        "False",
        "cluster key membership must use the same text and actual Appendix A listings",
    ),
    (
        CLASSIFIER,
        "FullEm | Proportional | HalfEm",
        "FullEm | Proportional | HalfEm | ExtraFrame",
        "Frame domain or derived equality differs",
    ),
    (
        "engines/haskell/src/Protocol.hs",
        "positions = map tabPosition (requestTabStops request)",
        "positions = [0]",
        "duplicate validation must map actual tab positions",
    ),
];

fn unique_control(path: &str, source: &str, before: &str) -> io::Result<()> {
    let count = source.matches(before).count();
    if count != 1 {
        return Err(invalid(format!(
            "{path} contains {count} copies of {before}"
        )));
    }
    Ok(())
}

fn source_rejections(root: &Path, mode: &ProofMode) -> io::Result<()> {
    for (file, before, after, expected) in REJECTIONS {
        if *mode == ProofMode::TcyControls && !expected.starts_with("TCY right margin") {
            continue;
        }
        let path = root.join(file);
        let original = fs::read_to_string(&path)?;
        unique_control(file, &original, before)?;
        write::file(&path, original.replace(before, after).as_bytes())?;
        let output = extract(root)?;
        if output.succeeded() || !output.stderr_text()?.contains(expected) {
            return Err(invalid(format!(
                "native source control did not reject {expected}: {}{}",
                output.stdout_text()?,
                output.stderr_text()?
            )));
        }
        write::file(&path, original.as_bytes())?;
    }
    Ok(())
}

fn prepare(root: &Path) -> io::Result<()> {
    if checked(root, "ghc", &["--numeric-version"])?.trim() != "9.14.2" {
        return Err(invalid("expected GHC 9.14.2"));
    }
    checked(
        root,
        "ghc",
        &[
            "-package-env",
            "-",
            "-package",
            "ghc",
            "-XHaskell2010",
            "-Wall",
            "-Werror",
            "-Wincomplete-uni-patterns",
            "-Wincomplete-record-updates",
            "-Wmissing-export-lists",
            "-outputdir",
            "frontend-build",
            "-o",
            "frontend",
            FRONTEND,
        ],
    )?;
    let toolchain = fs::read_to_string(root.join("proofs/lean/lean-toolchain"))?;
    if toolchain.trim() != "leanprover/lean4:v4.34.1" {
        return Err(invalid("expected Lean 4.34.1"));
    }
    write::file(&root.join("lean-toolchain"), toolchain.as_bytes())?;
    write::file(&root.join("lakefile.toml"), b"name = \"haskell_classification\"\nversion = \"0.1.0\"\n[leanOptions]\nautoImplicit = false\nrelaxedAutoImplicit = false\nwarningAsError = true\n[[lean_lib]]\nname = \"HaskellClassification\"\n")?;
    if !checked(root, "lake", &["env", "lean", "--version"])?.starts_with("Lean (version 4.34.1,") {
        return Err(invalid("the running Lean verifier is not 4.34.1"));
    }
    let audit = fs::read_to_string(root.join("proofs/lean/Audit.lean"))?;
    if audit.matches("\nimport Jlreq\n").count() != 1 {
        return Err(invalid("shared Lean audit import differs"));
    }
    write::file(
        &root.join("Audit.lean"),
        audit
            .replace("\nimport Jlreq\n", "\nimport HaskellClassification\n")
            .as_bytes(),
    )
}

fn audit_inventory(report: &str) -> io::Result<()> {
    let names: Vec<_> = report
        .lines()
        .map(|line| line.split('\t').next().unwrap_or_default())
        .collect();
    if names != THEOREMS {
        return Err(invalid("Lean theorem inventory differs"));
    }
    let expected = AUDIT.lines().filter(|line| !line.starts_with('#'));
    let observed = report.lines().map(|line| line.trim_end_matches('\t'));
    if !observed.eq(expected) {
        return Err(invalid("Lean theorem types, axioms or witnesses differ"));
    }
    Ok(())
}

fn prove(root: &Path, source: &str) -> io::Result<()> {
    write::file(&root.join("HaskellClassification.lean"), source.as_bytes())?;
    checked(root, "lake", &["build", "HaskellClassification"])?;
    checked(
        root,
        "lake",
        &["env", "leanchecker", "HaskellClassification"],
    )?;
    let audit = checked(
        root,
        "lake",
        &[
            "env",
            "lean",
            "--run",
            "Audit.lean",
            "HaskellClassification",
        ],
    )?;
    audit_inventory(&audit).map_err(|error| invalid(format!("{error}\n{audit}")))
}

struct Counterexample {
    path: &'static str,
    source: (&'static str, &'static str),
    generated: (&'static str, &'static str),
    diagnostics: &'static [&'static str],
    theorem: &'static str,
}

const COUNTEREXAMPLES: [Counterexample; 21] = [
    Counterexample {
        path: CONSTRUCTS,
        theorem: "tcy_margins",
        source: (
            "tateChuYokoRightMargin surplus = surplus - surplus `quot` 2",
            "tateChuYokoRightMargin surplus = surplus `quot` 2",
        ),
        generated: (
            "def productionTcyRightMargin (surplus : Int) : Int := (surplus - (Int.tdiv surplus (2 : Int)))",
            "def productionTcyRightMargin (surplus : Int) : Int := (Int.tdiv surplus (2 : Int))",
        ),
        diagnostics: &["omega could not prove", "surplus"],
    },
    Counterexample {
        path: NORMALIZE,
        theorem: "annotation_leaf_exact",
        source: ("Ruby _ Jukugo _ _ -> Just 23", "Ruby _ Mono _ _ -> Just 23"),
        generated: (
            "| .RubyMono => some 22\n  | .RubyGroup => some 22\n  | .RubyJukugo => some 23",
            "| .RubyMono => some 23\n  | .RubyGroup => some 22\n  | .RubyJukugo => some 22",
        ),
        diagnostics: &["Tactic `decide` proved that the proposition", "is false"],
    },
    Counterexample {
        path: NORMALIZE,
        theorem: "annotation_first_exact",
        source: (
            "Just value -> Just value",
            "Just value -> Just (fromMaybe value (firstAnnotationClass rest))",
        ),
        generated: (
            "| some value => some value",
            "| some value => some ((productionFirstAnnotation rest).getD value)",
        ),
        diagnostics: &["Tactic `rfl` failed"],
    },
    Counterexample {
        path: NORMALIZE,
        theorem: "construct_class_exact",
        source: (
            "any isTateChuYoko constructs then 30",
            "any isTateChuYoko constructs then 29",
        ),
        generated: (
            "(constructs.any productionTcyKind)) then 30",
            "(constructs.any productionTcyKind)) then 29",
        ),
        diagnostics: &["unsolved goals"],
    },
    Counterexample {
        path: NORMALIZE,
        theorem: "construct_coverage_exact",
        source: ("a <= c && d <= b", "a < c && d <= b"),
        generated: (
            "decide (start <= innerStart)",
            "decide (start < innerStart)",
        ),
        diagnostics: &["Tactic `rfl` failed"],
    },
    Counterexample {
        path: CONSTRUCTS,
        theorem: "tcy_extent_upper_bound",
        source: (
            "tateChuYokoExtent (atom:rest) = max",
            "tateChuYokoExtent (atom:rest) = min",
        ),
        generated: (
            "max block (productionTcyExtent rest)",
            "min block (productionTcyExtent rest)",
        ),
        diagnostics: &["omega"],
    },
    Counterexample {
        path: NORMALIZE,
        theorem: "prepared_source_equivalent",
        source: ("BS.take (b-a)", "BS.take b"),
        generated: (
            "(ops.take (ops.difference range.finish range.start) (ops.drop range.start source.bytes))",
            "(ops.take range.finish (ops.drop range.start source.bytes))",
        ),
        diagnostics: &["Tactic `rfl` failed"],
    },
    Counterexample {
        path: NORMALIZE,
        theorem: "prepared_source_equivalent",
        source: ("BS.drop a bytes", "BS.drop b bytes"),
        generated: (
            "(ops.take (ops.difference range.finish range.start) (ops.drop range.start source.bytes))",
            "(ops.take (ops.difference range.finish range.start) (ops.drop range.finish source.bytes))",
        ),
        diagnostics: &["Tactic `rfl` failed"],
    },
    Counterexample {
        path: CONSTRUCTS,
        theorem: "ruby_solid_exact",
        source: ("before == 27 && after == 27", "before == 28 && after == 27"),
        generated: (
            "decide (before = (27 : Int))",
            "decide (before = (28 : Int))",
        ),
        diagnostics: &["Tactic `rfl` failed"],
    },
    Counterexample {
        path: CONSTRUCTS,
        theorem: "ruby_slot_exact",
        source: (
            "if rubySolidBoundary before after then 0 else weight",
            "if rubySolidBoundary before after then 1 else weight",
        ),
        generated: (
            "if productionRubySolid before after then 0 else weight",
            "if productionRubySolid before after then 1 else weight",
        ),
        diagnostics: &["unsolved goals"],
    },
    Counterexample {
        path: CONSTRUCTS,
        theorem: "annotation_orientation",
        source: (
            "then RotateClockwise else Identity",
            "then Identity else Identity",
        ),
        generated: (
            "| .vertical, .proportional => .clockwise",
            "| .vertical, .proportional => .identity",
        ),
        diagnostics: &["Tactic `rfl` failed"],
    },
    Counterexample {
        path: CLASSIFIER,
        theorem: "classification",
        source: ("Warichu {} -> True", "Warichu {} -> False"),
        generated: (".Warichu => .constant true", ".Warichu => .constant false"),
        diagnostics: &[
            "Tactic `rfl` failed",
            "case Warichu.horizontal",
            "case Warichu.vertical",
        ],
    },
    Counterexample {
        path: CONSTRUCTS,
        theorem: "gap_exact",
        source: ("max 0 (position-cursor-field)", "position-cursor-field"),
        generated: (
            "productionGap : Gap := .clamped",
            "productionGap : Gap := .unclamped",
        ),
        diagnostics: &[
            "Tactic `rfl` failed",
            "gapEvaluate productionGap position cursor field",
            "omega could not prove",
        ],
    },
    Counterexample {
        path: CONSTRUCTS,
        theorem: "residual_exact",
        source: ("max 0 (target-measured)", "target-measured"),
        generated: (
            "productionResidual : Gap := .clamped",
            "productionResidual : Gap := .unclamped",
        ),
        diagnostics: &[
            "Tactic `rfl` failed",
            "omega could not prove",
            "residualEvaluate productionResidual",
        ],
    },
    Counterexample {
        path: CONSTRUCTS,
        theorem: "end_fixed",
        source: (
            "if position-cursor-outerWidth <= reserve then 0 else tabGap position cursor (innerWidth+outerWidth)",
            "0",
        ),
        generated: (
            "(if ((position - cursor) - outer) ≤ reserve then (0 : Int) else (gapEvaluate productionGap position cursor (inner + outer)))",
            "(0 : Int)",
        ),
        diagnostics: &["omega could not prove", "position", "cursor", "reserve"],
    },
    Counterexample {
        path: CONSTRUCTS,
        theorem: "center_fixed",
        source: (
            "let ordinary = tabGap position cursor ((innerWidth+outerWidth) `quot` 2)\n  in if ordinary+innerWidth >= reserve then ordinary else max 0 (2*(position-cursor)-reserve-outerWidth)",
            "0",
        ),
        generated: (
            "(if ((gapEvaluate productionGap position cursor (Int.tdiv (inner + outer) (2 : Int))) + inner) ≥ reserve then (gapEvaluate productionGap position cursor (Int.tdiv (inner + outer) (2 : Int))) else (max (0 : Int) ((((2 : Int) * (position - cursor)) - reserve) - outer)))",
            "(0 : Int)",
        ),
        diagnostics: &["omega could not prove", "position", "cursor", "reserve"],
    },
    Counterexample {
        path: "engines/haskell/src/Protocol.hs",
        theorem: "adjacent_correct",
        source: ("a /= b && adjacentDifferent", "a == b && adjacentDifferent"),
        generated: ("decide (first ≠ second)", "decide (first = second)"),
        diagnostics: &["first = second ↔ first ≠ second", "and_congr Iff.rfl"],
    },
    Counterexample {
        path: "engines/haskell/src/Protocol.hs",
        theorem: "distinct_positions",
        source: (
            "adjacentDifferent (sort positions)",
            "adjacentDifferent positions",
        ),
        generated: (
            "productionAdjacent (sorter values)",
            "productionAdjacent values",
        ),
        diagnostics: &["Tactic `rewrite` failed"],
    },
    Counterexample {
        path: "engines/haskell/src/Normalize.hs",
        theorem: "trim_conservation",
        source: (
            "surplus-middleDotTrimBefore surplus",
            "middleDotTrimBefore surplus",
        ),
        generated: (
            "(surplus - (productionTrimBefore surplus))",
            "(productionTrimBefore surplus)",
        ),
        diagnostics: &["omega could not prove"],
    },
    Counterexample {
        path: CONSTRUCTS,
        theorem: "block_offset_exact",
        source: ("(lineDepth-blockDepth) `quot` 2", "0"),
        generated: ("(Int.tdiv (lineDepth - blockDepth) (2 : Int))", "(0 : Int)"),
        diagnostics: &["Tactic `rfl` failed"],
    },
    Counterexample {
        path: "engines/haskell/src/Protocol.hs",
        theorem: "cluster_key_exact",
        source: ("scalarCount == 2", "scalarCount == 3"),
        generated: ("decide (count = (2 : Int))", "decide (count = (3 : Int))"),
        diagnostics: &["Tactic `rfl` failed"],
    },
];

fn theorem_failure(source: &str, diagnostics: &str, theorem: &str) -> bool {
    let opening = format!("theorem {theorem} ");
    source
        .lines()
        .zip(1..)
        .skip_while(|(line, _)| !line.starts_with(&opening))
        .take_while(|(line, _)| !line.is_empty())
        .any(|(_, number)| {
            let prefix = format!("HaskellClassification.lean:{number}:");
            diagnostics.lines().any(|line| line.starts_with(&prefix))
        })
}

fn negative_control(root: &Path, admitted: &str, case: &Counterexample) -> io::Result<()> {
    let path = root.join(case.path);
    let original = fs::read_to_string(&path)?;
    let (before, after) = case.source;
    unique_control(case.path, &original, before)?;
    write::file(&path, original.replace(before, after).as_bytes())?;
    let broken = frontend(root)?;
    if broken != admitted.replace(case.generated.0, case.generated.1) {
        return Err(invalid("negative control changed a different AST branch"));
    }
    write::file(&root.join("HaskellClassification.lean"), broken.as_bytes())?;
    let output = command(
        root,
        Path::new("lake"),
        &[
            OsStr::new("env"),
            OsStr::new("lean"),
            OsStr::new("HaskellClassification.lean"),
        ],
    )?;
    let diagnostics = output.stdout_text()?;
    if output.code != Some(1)
        || !theorem_failure(&broken, diagnostics, case.theorem)
        || !case
            .diagnostics
            .iter()
            .all(|expected| diagnostics.contains(expected))
        || !output.stderr.is_empty()
    {
        return Err(invalid(format!(
            "false-branch theorem was not rejected for its false conclusion: {}{}",
            output.stdout_text()?,
            output.stderr_text()?
        )));
    }
    write::file(&path, original.as_bytes())?;
    let restored = frontend(root)?;
    if restored != admitted {
        return Err(invalid("restored AST differs from the admitted classifier"));
    }
    prove(root, &restored)
}

fn historical_source_refinement(root: &Path, admitted: &str) -> io::Result<()> {
    const WRAPPER: &str = "(productionPreparedSlice ops (productionPrepareSource ops text) range)";
    const HISTORICAL: &str = "(ops.decode (ops.take (ops.difference range.finish range.start) (ops.drop range.start (ops.encode text))))";
    let path = root.join(NORMALIZE);
    let original = fs::read_to_string(&path)?;
    if original.matches(SOURCE_WRAPPER).count() != 1 || admitted.matches(WRAPPER).count() != 1 {
        return Err(invalid(
            "historical source compatibility control is absent or ambiguous",
        ));
    }
    write::file(
        &path,
        original
            .replace(SOURCE_WRAPPER, HISTORICAL_SOURCE)
            .as_bytes(),
    )?;
    let historical = frontend(root)?;
    if historical != admitted.replace(WRAPPER, HISTORICAL) {
        return Err(invalid("historical native source expression differs"));
    }
    prove(root, &historical)?;
    write::file(&path, original.as_bytes())?;
    let restored = frontend(root)?;
    if restored != admitted {
        return Err(invalid("restored source wrapper differs"));
    }
    prove(root, &restored)
}

fn cost_alpha_refinement(root: &Path, admitted: &str) -> io::Result<()> {
    const RENAMINGS: [(&str, &str); 3] = [
        (
            "lineCost req allAtoms atoms geometry end kind widow =",
            "lineCost req fullAtoms atoms geometry end kind widow =",
        ),
        (
            "let members = filter (contains r . atomRange) allAtoms",
            "let members = filter (contains r . atomRange) fullAtoms",
        ),
        (
            FORMULA_LOOKUP,
            "find ((==end) . rangeStart . atomRange) fullAtoms >>= mathClass",
        ),
    ];
    let path = root.join("engines/haskell/src/Core.hs");
    let original = fs::read_to_string(&path)?;
    let mut renamed = original.clone();
    for (before, after) in RENAMINGS {
        if renamed.matches(before).count() != 1 {
            return Err(invalid(
                "cost alpha-renaming control is absent or ambiguous",
            ));
        }
        renamed = renamed.replace(before, after);
    }
    write::file(&path, renamed.as_bytes())?;
    if frontend(root)? != admitted {
        return Err(invalid("native cost alpha renaming changed the refinement"));
    }
    write::file(&path, original.as_bytes())?;
    if frontend(root)? != admitted {
        return Err(invalid("restored native cost refinement differs"));
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum ProofMode {
    Canonical,
    PriorityControls,
    TcyControls,
}

fn proof_mode(arguments: &[String]) -> io::Result<ProofMode> {
    match arguments {
        [] => Ok(ProofMode::Canonical),
        [flag] if flag == "--priority-controls" => Ok(ProofMode::PriorityControls),
        [flag] if flag == "--tcy-controls" => Ok(ProofMode::TcyControls),
        _ => Err(invalid(
            "haskell-proof accepts no arguments, --priority-controls or --tcy-controls",
        )),
    }
}

const PRIORITY_CONTROLS: [&str; 4] = [
    "annotation_leaf_exact",
    "annotation_first_exact",
    "construct_class_exact",
    "construct_coverage_exact",
];

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let mode = proof_mode(arguments)?;
    let root = shared::workspace_root()?;
    let scratch = write::Scratch::empty("haskell-classification")?;
    let digest = snapshot(&root, scratch.path())?;
    prepare(scratch.path())?;
    if mode != ProofMode::PriorityControls {
        source_rejections(scratch.path(), &mode)?;
    }
    let source = frontend(scratch.path())?;
    prove(scratch.path(), &source)?;
    if mode == ProofMode::Canonical {
        cost_alpha_refinement(scratch.path(), &source)?;
        historical_source_refinement(scratch.path(), &source)?;
    }
    let selected: Option<&[&str]> = match mode {
        ProofMode::Canonical => None,
        ProofMode::PriorityControls => Some(&PRIORITY_CONTROLS),
        ProofMode::TcyControls => Some(&["tcy_margins"]),
    };
    let controls: Vec<_> = COUNTEREXAMPLES
        .iter()
        .filter(|case| selected.is_none_or(|names| names.contains(&case.theorem)))
        .collect();
    if selected.is_some_and(|names| {
        !controls
            .iter()
            .map(|case| case.theorem)
            .eq(names.iter().copied())
    }) {
        return Err(invalid("selected source control inventory differs"));
    }
    for case in controls {
        negative_control(scratch.path(), &source, case)
            .map_err(|error| invalid(format!("{} actual source control: {error}", case.theorem)))?;
    }
    let current = write::Scratch::empty("haskell-classification-current")?;
    if snapshot(&root, current.path())? != digest {
        return Err(invalid(
            "production or verifier sources changed during proof",
        ));
    }
    if let Some(names) = selected {
        println!(
            "haskell-proof {mode:?} only: {} kernel-checked theorems, {} actual source theorem refusals and restored proofs, source sha256 {digest}",
            THEOREMS.len(),
            names.len()
        );
        return Ok(Vec::new());
    }
    println!(
        "haskell-proof: {} native modules, {} constructor branches, Integer tab arithmetic, TCY member extent, annotation priority and prepared source compatibility, {} kernel-checked theorems, {} source refusals, {} broken-implementation refusals and restored proofs, historical source refinement and restoration; source sha256 {digest}",
        MODULES.len(),
        KINDS.len(),
        THEOREMS.len(),
        REJECTIONS.len(),
        COUNTEREXAMPLES.len()
    );
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::{
        AUDIT, CABAL_MANIFEST, CLASS_CONSTRUCTS, KINDS, ProofMode, audit_inventory, build_identity,
        pragmas, proof_mode, source_definitions, theorem_failure, translate,
    };
    use crate::{shared, write};
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    use std::fs;

    #[test]
    fn proof_scope_arguments_are_explicit_and_closed() {
        assert_eq!(
            proof_mode(&[]).expect("canonical mode"),
            ProofMode::Canonical
        );
        assert_eq!(
            proof_mode(&["--priority-controls".to_owned()]).expect("priority preflight mode"),
            ProofMode::PriorityControls
        );
        assert_eq!(
            proof_mode(&["--tcy-controls".to_owned()]).expect("TCY margin controls"),
            ProofMode::TcyControls
        );
        for arguments in [
            vec!["unknown".to_owned()],
            vec!["--priority-controls".to_owned(), "extra".to_owned()],
            vec![
                "--priority-controls".to_owned(),
                "--priority-controls".to_owned(),
            ],
        ] {
            assert_eq!(
                proof_mode(&arguments)
                    .expect_err("unknown or compound scopes fail before preparation")
                    .to_string(),
                "haskell-proof accepts no arguments, --priority-controls or --tcy-controls"
            );
        }
    }

    #[test]
    fn prepared_source_inventory_requires_exactly_three_native_functions() {
        let complete = BTreeMap::from([
            (
                "source.prepareSource",
                "(PreparedBytes.mk (ops.encode text))",
            ),
            ("source.preparedSlice", "(ops.decode source.bytes)"),
            ("source.sourceSlice", "(ops.decode (ops.encode text))"),
        ]);
        source_definitions(&complete).expect("three native function fragments");
        let mut missing = complete.clone();
        missing.remove("source.sourceSlice");
        assert_eq!(
            source_definitions(&missing)
                .expect_err("missing wrapper")
                .to_string(),
            "native source fragment inventory or insertion point differs"
        );
        let mut substituted = complete;
        substituted.remove("source.preparedSlice");
        substituted.insert("source.unknown", "text");
        assert_eq!(
            source_definitions(&substituted)
                .expect_err("unknown helper")
                .to_string(),
            "native source fragment absent"
        );
    }

    #[test]
    fn negative_control_requires_its_named_theorem_failure() {
        let source =
            "theorem first : True := by\n  trivial\n\ntheorem second : False := by\n  omega\n";
        let diagnostics = "HaskellClassification.lean:5:2: error: omega could not prove the goal";
        assert!(theorem_failure(source, diagnostics, "second"));
        assert!(!theorem_failure(source, diagnostics, "first"));
        assert!(!theorem_failure(source, diagnostics, "absent"));
        assert!(!theorem_failure(source, "frontend failed", "second"));
    }

    fn native_inventory_rows() -> String {
        let mut rows = KINDS.map(|kind| format!("{kind}\tfalse\n")).join("");
        rows.push_str("tabGap\tclamped\n");
        rows.push_str("extentResidual\tclamped\n");
        rows.push_str(
            "Constructs.tateChuYokoRightMargin\t(surplus - (Int.tdiv surplus (2 : Int)))\n",
        );
        rows.push_str("reservedEndGap\t(0 : Int)\n");
        rows.push_str("reservedCenterGap\t(0 : Int)\n");
        rows.push_str("Normalize.middleDotTrimBefore\t(0 : Int)\nNormalize.middleDotTrimAfter\t(0 : Int)\nConstructs.centeredBlockOffset\t(0 : Int)\nadjacentEmpty\ttrue\nadjacentSingleton\ttrue\nadjacentStep\ttrue\ndistinctPositions\tsorted\n");
        rows.push_str("key.full.false\tfalse\nkey.full.true\tfalse\nkey.half.false\tfalse\nkey.half.true\tfalse\nkey.proportional.false\tfalse\nkey.proportional.true\tfalse\n");
        rows.push_str("rubySolid\tfalse\nrubyWeight\t0\nannotation.horizontal.full\t.identity\nannotation.horizontal.half\t.identity\nannotation.horizontal.proportional\t.identity\nannotation.vertical.full\t.identity\nannotation.vertical.half\t.identity\nannotation.vertical.proportional\t.clockwise\n");
        rows.push_str("source.prepareSource\t(PreparedBytes.mk (ops.encode text))\nsource.preparedSlice\t(ops.decode source.bytes)\nsource.sourceSlice\t(ops.decode (ops.encode text))\n");
        rows.push_str("costSharing\tchecked\ntcyConsumers\tchecked\ntcyEmpty\t0\ntcyStep\tmax block (productionTcyExtent rest)\n");
        for kind in CLASS_CONSTRUCTS {
            write!(&mut rows, "class.annotationClass.{kind}\tnone\nclass.isTateChuYoko.{kind}\tfalse\nclass.isFormula.{kind}\tfalse\n")
                .expect("native annotation fixture formatting");
        }
        rows.push_str("class.firstEmpty\tnone\nclass.firstSome\tsome value\nclass.firstNone\tproductionFirstAnnotation rest\nclass.assembly\tordinary\nclass.coverage\tfalse\nclassConsumers\tchecked\n");
        rows
    }

    #[test]
    fn tcy_margin_must_come_from_the_native_expression() {
        let row = "Constructs.tateChuYokoRightMargin\t(surplus - (Int.tdiv surplus (2 : Int)))\n";
        let rows = native_inventory_rows();
        let missing = translate(&rows.replace(row, "")).expect_err("missing margin");
        assert_eq!(missing.to_string(), "native runtime fragment absent");
        let duplicate = translate(&format!("{rows}{row}")).expect_err("duplicate margin");
        assert_eq!(
            duplicate.to_string(),
            "empty or duplicate native runtime fragment"
        );
        let lean = translate(&rows).expect("the complete native inventory translates");
        assert!(lean.contains(
            "def productionTcyRightMargin (surplus : Int) : Int := (surplus - (Int.tdiv surplus (2 : Int)))"
        ));
        assert!(
            super::COUNTEREXAMPLES
                .iter()
                .any(|case| { case.theorem == "tcy_margins" && case.path == super::CONSTRUCTS })
        );
    }

    #[test]
    fn native_inventory_is_complete_unique_and_closed() {
        let rows = native_inventory_rows();
        assert!(
            translate(&rows)
                .expect("complete branches")
                .contains(".Warichu => .constant false")
        );
        for bad in [
            String::new(),
            format!("{rows}Ruby\ttrue\n"),
            rows.replace("Ruby\tfalse", "Ruby\terror"),
            rows.replace("Ruby\tfalse\n", ""),
        ] {
            let error = translate(&bad).expect_err("invalid inventory must fail");
            assert!(error.to_string().contains("AST"));
        }
        for missing_bridge in [
            rows.replace("costSharing\tchecked\n", ""),
            rows.replace("costSharing\tchecked", "costSharing\tunchecked"),
        ] {
            let missing_bridge_error = translate(&missing_bridge)
                .expect_err("the complete native cost bridge is mandatory");
            assert_eq!(
                missing_bridge_error.to_string(),
                "native complete cost-sharing bridge is absent"
            );
        }
        for missing_tcy in [
            rows.replace("tcyConsumers\tchecked\n", ""),
            rows.replace("tcyConsumers\tchecked", "tcyConsumers\tunchecked"),
        ] {
            assert_eq!(
                translate(&missing_tcy)
                    .expect_err("the actual TCY consumer bridge is mandatory")
                    .to_string(),
                "native TCY metric and consumed group bridge is absent"
            );
        }
        for missing_class in [
            rows.replace("classConsumers\tchecked\n", ""),
            rows.replace("classConsumers\tchecked", "classConsumers\tunchecked"),
        ] {
            assert_eq!(
                translate(&missing_class)
                    .expect_err("the actual annotation consumer bridge is mandatory")
                    .to_string(),
                "native annotation class and ordered declaration bridge is absent"
            );
        }
        for invalid_class in [
            rows.replace("class.annotationClass.RubyMono\tnone\n", ""),
            format!("{rows}class.unknown\tnone\n"),
            rows.replace("class.firstSome\tsome value", "class.firstSome\tsome 0"),
            rows.replace(
                "class.annotationClass.RubyMono\tnone",
                "class.annotationClass.RubyMono\tsome -1",
            ),
            rows.replace(
                "class.annotationClass.RubyMono\tnone",
                "class.annotationClass.RubyMono\tsome 2147483648",
            ),
            rows.replace(
                "class.annotationClass.RubyMono\tnone",
                "class.annotationClass.RubyMono\tsome 4294967296",
            ),
            rows.replace(
                "class.annotationClass.RubyMono\tnone",
                "class.annotationClass.RubyMono\tsome invalid",
            ),
        ] {
            assert!(
                translate(&invalid_class)
                    .expect_err("annotation fragments are complete and closed")
                    .to_string()
                    .contains("annotation")
            );
        }
    }

    #[test]
    fn compiler_semantic_overrides_are_rejected() {
        for source in [
            "{-# LANGUAGE CPP #-}",
            "{-# OPTIONS_GHC -fplugin=Other #-}",
            "{-# LANGUAGE RebindableSyntax #-}",
            "{-# ANN module something #-}",
        ] {
            let error = pragmas(source).expect_err("semantic override must fail");
            assert!(error.to_string().contains("unsupported production pragma"));
        }
        pragmas("{-# LANGUAGE OverloadedStrings #-}\n{-# LANGUAGE TemplateHaskell #-}")
            .expect("existing extensions");
    }

    #[test]
    fn theorem_inventory_cannot_be_empty_or_partial() {
        let error = audit_inventory("").expect_err("empty theorem inventory must fail");
        assert_eq!(error.to_string(), "Lean theorem inventory differs");
        let partial = audit_inventory("HaskellClassification.classification\t\n")
            .expect_err("partial theorem inventory must fail");
        assert_eq!(partial.to_string(), "Lean theorem inventory differs");
        let original = AUDIT
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| format!("{line}\t"))
            .collect::<Vec<_>>()
            .join("\n");
        audit_inventory(&original).expect("frozen theorem inventory");
        let changed = audit_inventory(&original.replace("@Eq.{1} Bool", "@Eq.{1} Int"))
            .expect_err("changed theorem type must fail");
        assert_eq!(
            changed.to_string(),
            "Lean theorem types, axioms or witnesses differ"
        );
    }

    #[test]
    fn each_haskell_control_targets_one_expression() {
        let root = shared::workspace_root().expect("workspace root");
        let protocol = fs::read_to_string(root.join(super::module_path("Protocol")))
            .expect("Haskell protocol");
        for (before, after) in envelope_changes()
            .into_iter()
            .chain(rule_and_dispatch_changes())
        {
            assert_ne!(before, after);
            assert_eq!(protocol.matches(before).count(), 1, "{before}");
        }
        let rejections = super::REJECTIONS.map(|(path, before, _, _)| (path, before));
        let counterexamples = super::COUNTEREXAMPLES.map(|case| (case.path, case.source.0));
        let mut errors = Vec::new();
        for (path, before) in rejections.into_iter().chain(counterexamples) {
            let source = fs::read_to_string(root.join(path)).expect("Haskell source");
            if let Err(error) = super::unique_control(path, &source, before) {
                errors.push(error.to_string());
            }
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }

    #[test]
    fn cost_sharing_preserves_measurement() {
        let root = shared::workspace_root().expect("workspace root");
        let before = fs::read_to_string(root.join(super::COST_BASELINE)).expect("cost baseline");
        let current = fs::read_to_string(root.join(super::module_path("Core"))).expect("Core");
        let gaps = "zipWith gap pieces (map Just (drop 1 pieces) ++ [Nothing])";
        let mut aligned = before.clone();
        for (archived, reviewed) in [
            (super::ARCHIVED_ROTATION, super::SCRIPT_ROTATION),
            (super::ARCHIVED_SPACE, super::SUBLINE_SPACE),
            (
                &format!("gaps = {gaps}"),
                &format!("gaps = holdReadings req atoms pieces ({gaps})"),
            ),
        ] {
            assert_eq!(before.matches(archived).count(), 1, "{archived}");
            assert_eq!(current.matches(reviewed).count(), 1, "{reviewed}");
            aligned = aligned.replacen(archived, reviewed, 1);
            let controls = super::REJECTIONS.iter();
            let restoring = controls.filter(|case| case.1 == reviewed && case.2 == archived);
            assert_eq!(restoring.count(), 1, "no control restores {archived}");
        }
        let measurement = |source: &str| {
            let (_, body) = source.split_once("\nmeasure ::").expect("measurement");
            super::sha256(body.as_bytes())
        };
        assert_eq!(
            measurement(&aligned),
            measurement(&current),
            "measurement differs outside the shared line cost"
        );
        assert_eq!(super::sha256(before.as_bytes()), super::COST_BASELINE_SHA);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private executable snapshot"]
    fn the_renamed_loop_tests_the_decoded_text_before_answering() {
        let root = shared::workspace_root().expect("workspace root");
        let scratch = write::Scratch::empty("haskell-line-reader").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = || super::checked(project, "./frontend", &[libdir.trim(), "load", "reader"]);
        let main = project.join(super::module_path("Main"));
        let source = fs::read_to_string(&main).expect("entry point");
        let pattern = "Text.all (`elem` \" \\t\\r\") text";
        let native = extract().expect("resolved reader");
        assert_eq!(native, "all-chars\t32\t9\t13\n");
        crate::reader_proof::Reader::Haskell
            .check(project, &native, crate::reader_proof::Outcome::Accepted)
            .expect("prove production");
        for (before, after, expected) in [
            (
                pattern,
                "Text.all (`elem` \" \\f\\r\") text",
                Some("all-chars\t32\t12\t13\n"),
            ),
            (pattern, "Text.all (`elem` \" \\t\\r\") Text.empty", None),
            (pattern, "Text.any (`elem` \" \\t\\r\") text", None),
            (
                "Encoding.decodeUtf8' bytes",
                "Encoding.decodeUtf8' Bytes.empty",
                None,
            ),
            ("-> pure remaining", "-> pure 0", None),
            ("(Text.unpack text)", "(Text.unpack Text.empty)", None),
            ("main = run", "main = pure ()", None),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&main, source.replace(before, after).as_bytes()).expect("reader change");
            match expected {
                Some(program) => {
                    let altered = extract().expect("changed expression");
                    assert_eq!(altered, program);
                    crate::reader_proof::Reader::Haskell
                        .check(
                            project,
                            &altered,
                            crate::reader_proof::Outcome::Counterexample,
                        )
                        .expect("reject altered theorem");
                },
                None => assert!(
                    extract()
                        .expect_err("unverified caller")
                        .to_string()
                        .contains("reader"),
                    "{after}"
                ),
            }
        }
        let direct = source.replace("layoutValidated", "layout");
        assert_ne!(direct, source);
        write::file(&main, direct.as_bytes()).expect("change layout entry");
        assert!(
            extract()
                .expect_err("the protocol cannot reject every measured pair")
                .to_string()
                .contains("reader")
        );
        write::file(&main, source.as_bytes()).expect("restore");
        let restored = extract().expect("restored reader");
        assert_eq!(restored, native);
        crate::reader_proof::Reader::Haskell
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("reprove restored source");
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private executable snapshot"]
    fn record_delivery_checks_outputs_failures_and_termination() {
        use crate::reader_proof::{Outcome, Reader};

        let root = shared::workspace_root().expect("workspace root");
        let scratch = write::Scratch::empty("haskell-delivery").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let main = project.join(super::module_path("Main"));
        let source = fs::read_to_string(&main).expect("entry point");
        assert_eq!(
            extract("reader").expect("resolved reader"),
            "all-chars\t32\t9\t13\n"
        );
        for (before, after) in [
            ("Nothing -> pure ()", "Nothing -> fatal \"eof\""),
            ("input is not UTF-8", "undecodable"),
            ("show line", "show remaining"),
            ("remaining == 0 -> fatal", "remaining == 0 -> error"),
            ("fatal message\n", "fatal \"unexpected\"\n"),
            ("response ++ \"\\n\"", "\"\\n\" ++ response"),
            ("Bytes.hPut stdout", "Bytes.hPut stderr"),
            ("hFlush stdout", "hFlush stderr"),
            ("remaining - 1", "0 - 1"),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&main, source.replace(before, after).as_bytes()).expect("reader change");
            assert!(
                extract("reader")
                    .expect_err("unverified delivery")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&main, source.as_bytes()).expect("restore");
        let reader = Reader::HaskellDelivery;
        let production = extract("delivery").expect("delivery operands");
        reader
            .check(project, &production, Outcome::Accepted)
            .expect("prove delivery");
        assert_eq!(production, "deliver\t1\t10\n");
        for (before, after, expected) in [
            ("remaining - 1", "remaining - 0", "deliver\t0\t10\n"),
            (
                "response ++ \"\\n\"",
                "response ++ \"\\r\"",
                "deliver\t1\t13\n",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&main, source.replace(before, after).as_bytes()).expect("alter output");
            let altered = extract("delivery").expect("changed delivery");
            assert_eq!(altered, expected);
            reader
                .check(project, &altered, Outcome::Counterexample)
                .expect("changed output");
        }
        write::file(&main, source.as_bytes()).expect("restore");
        let restored = extract("delivery").expect("restored delivery");
        assert_eq!(restored, production);
        reader
            .check(project, &restored, Outcome::Accepted)
            .expect("prove restored delivery");
    }

    fn json_number_changes() -> [(&'static str, &'static str); 15] {
        [
            ("length digits > 19", "length digits > 18"),
            ("not whole || length digits", "whole || length digits"),
            (
                "pure (OtherNumber literal) else do",
                "pure (Number 0) else do",
            ),
            (
                "n * 10 + toInteger (ord c - ord '0')",
                "n * 16 + toInteger (ord c - ord '0')",
            ),
            (
                "value = if negative then negate magnitude else magnitude",
                "value = if negative then magnitude else negate magnitude",
            ),
            (
                "< (-9223372036854775808) || value",
                "<= (-9223372036854775808) || value",
            ),
            (
                "value > 9223372036854775807\n          then OtherNumber",
                "value >= 9223372036854775807\n          then OtherNumber",
            ),
            (
                "digit c = c >= '0' && c <= '9'",
                "digit c = c >= '0' && c <= '8'",
            ),
            (
                "(char '-' >> pure True) <++ pure False",
                "(char '-' >> pure False) <++ pure True",
            ),
            ("(char '0' >> pure \"0\")", "(char '0' >> pure \"1\")"),
            (
                "satisfy (\\c -> c >= '1' && c <= '9')",
                "satisfy (\\c -> c >= '1' && c < '9')",
            ),
            ("char '.' >> munch1 digit", "char '.' >> munch digit"),
            ("c == 'e' || c == 'E'", "c == 'e' || c == 'e'"),
            ("c == '+' || c == '-'", "c == '+' || c == '+'"),
            ("not (fraction || power)", "not (fraction && power)"),
        ]
    }

    fn json_value_changes() -> [(&'static str, &'static str); 10] {
        [
            (
                "spaces = () <$ munch (`elem` \" \\t\\r\\n\")",
                "spaces = () <$ munch (`elem` \" \\t\\r\\n\\f\")",
            ),
            ("token parser = parser <* spaces", "token parser = parser"),
            (
                "json depth = token (objectParser depth",
                "json depth = token (objectParser 5",
            ),
            ("<++ numberParser <++", "<++ (char '-' *> numberParser) <++"),
            (
                "string \"true\" >> pure (Boolean True)",
                "string \"true\" >> pure (Boolean False)",
            ),
            ("objectParser 0 = pfail", "objectParser 0 = pure Null"),
            (
                "fields <- sepBy field (token (char ','))",
                "fields <- sepBy field (token (char ';'))",
            ),
            ("value <- json (depth - 1)", "value <- json depth"),
            (
                "Array <$> between (token (char '[')) (char ']')",
                "Array <$> between (token (char '[')) (char '}')",
            ),
            ("sepBy (json (depth - 1))", "sepBy (json depth)"),
        ]
    }

    fn json_string_changes() -> [(&'static str, &'static str); 11] {
        [
            (
                "quoted = between (char '\\x22')",
                "quoted = between (char '\\x21')",
            ),
            ("ord c >= 32 && scalar c", "ord c >= 31 && scalar c"),
            ("char 'b' >> pure '\\b'", "char 'b' >> pure '\\f'"),
            ("char 'u' *> unicode", "char 'U' *> unicode"),
            (
                "first >= 0xd800 && first <= 0xdbff",
                "first > 0xd800 && first <= 0xdbff",
            ),
            (
                "second >= 0xdc00 && second <= 0xdfff",
                "second >= 0xdc00 && second < 0xdfff",
            ),
            ("(first - 0xd800) * 1024", "(first - 0xd800) * 1023"),
            (
                "first >= 0xdc00 && first <= 0xdfff",
                "first > 0xdc00 && first <= 0xdfff",
            ),
            (
                "count 4 (satisfy isHexDigit)",
                "count 3 (satisfy isHexDigit)",
            ),
            ("n * 16 + digitToInt c", "n * 10 + digitToInt c"),
            ("scalar c = ord c < 0xd800", "scalar c = ord c <= 0xd800"),
        ]
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn the_renamed_parsers_preserve_json_productions_and_integer_bounds() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-grammar").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("message handler");
        let original = extract("json").expect("JSON grammar in the executable");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in json_number_changes()
            .into_iter()
            .chain(json_value_changes())
            .chain(json_string_changes())
        {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change parser");
            assert!(
                extract("json")
                    .expect_err("unchecked grammar")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore grammar");
        assert_eq!(extract("json").expect("restored grammar"), original);
        let program = extract("decimal").expect("integer digit limit");
        assert_eq!(program, "decimal\t19\n");
        let reader = crate::reader_proof::Reader::HaskellWidth;
        reader
            .check(project, &program, crate::reader_proof::Outcome::Accepted)
            .expect("prove decimal conversion");
        let (before, after) = json_number_changes()[0];
        write::file(&file, source.replace(before, after).as_bytes()).expect("reduce digit limit");
        let short = extract("decimal").expect("changed digit limit");
        assert_eq!(short, "decimal\t18\n");
        reader
            .check(
                project,
                &short,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("minimum integer no longer fits");
        write::file(&file, source.as_bytes()).expect("restore width");
        let restored = extract("decimal").expect("restored digit limit");
        assert_eq!(restored, program);
        reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove restored digit limit");
    }

    fn envelope_changes() -> [(&'static str, &'static str); 18] {
        [
            ("Object fields -> Right fields", "Object fields -> Right []"),
            (
                "(failure \"message must be an object\")",
                "(failure \"request must be an object\")",
            ),
            (
                "case lookup \"protocol\" envelope of",
                "case lookup \"spec\" envelope of",
            ),
            (
                "version `elem` [\"jlreq.conformance.paragraph/1\", \"jlreq.conformance.document/1\"]",
                "version `elem` [\"jlreq.conformance.paragraph/1\"]",
            ),
            (
                "(failure \"unsupported protocol\")",
                "(failure \"unsupported specification\")",
            ),
            (
                "Just (StringValue \"jlreq-2020-08-11+unicode-17.0.0\")",
                "Just (StringValue \"jlreq-2020-08-11+unicode-17.0.1\")",
            ),
            (
                "Just (StringValue name) | not (null name) -> Right name",
                "Just (StringValue name) | null name -> Right name",
            ),
            (
                "Nothing -> Left (failure \"request is required\")",
                "Nothing -> Left (failure \"missing body\")",
            ),
            (
                "Just request@(Object _) -> Right request",
                "Just request@(Object _) -> Right (Array [request])",
            ),
            (
                "\"id\", \"request\", \"expected\", \"rules\"",
                "\"id\", \"request\", \"expected\", \"extra\"",
            ),
            ("isJust (lookup field envelope)", "isJust (lookup field [])"),
            (
                "carries \"expected\" == carries \"rules\"",
                "carries \"expected\" == carries \"expected\"",
            ),
            (
                "(failure \"expected and rules must occur together\")",
                "(failure \"invalid suite rules\")",
            ),
            (
                "(lookup \"rules\" envelope, lookup \"expected\" envelope)",
                "(lookup \"expected\" envelope, lookup \"rules\" envelope)",
            ),
            ("ensure (suiteRules labels)", "ensure (suiteRules result)"),
            (
                "suiteResponse result else suiteDocument body result",
                "suiteResponse result else suiteDocument result body",
            ),
            (
                "(failure \"invalid expected response\")",
                "(failure \"invalid response\")",
            ),
            (
                "pure (protocol, identifier, body)",
                "pure (identifier, protocol, body)",
            ),
        ]
    }

    fn rule_and_dispatch_changes() -> [(&'static str, &'static str); 12] {
        [
            (
                "not (null labels) && all hasText labels",
                "not (null labels) || all hasText labels",
            ),
            (
                "Set.fromList [label | StringValue label <- labels]",
                "Set.fromList [\"\" | StringValue label <- labels]",
            ),
            ("== length labels", ">= length labels"),
            (
                "hasText (StringValue label) = not (null label)",
                "hasText (StringValue label) = null label",
            ),
            ("suiteRules _ = False", "suiteRules _ = True"),
            ("hasText _ = False", "hasText _ = True"),
            (
                "Just (StringValue name) | not (null name) -> Right name",
                "Just (StringValue name) | not (null name) -> Right protocol",
            ),
            (
                "let carries field = isJust (lookup field envelope)",
                "let carries field = not (isJust (lookup field envelope))",
            ),
            (
                "(version, identifier, body) <- decodeEnvelope line input",
                "(identifier, version, body) <- decodeEnvelope line input",
            ),
            (
                "encodeEnvelope version identifier <$> documentResponse compose line body",
                "encodeEnvelope identifier version <$> documentResponse compose line body",
            ),
            (
                "if version == \"jlreq.conformance.document/1\" then",
                "if version == \"jlreq.conformance.paragraph/1\" then",
            ),
            (
                "Right (encodeResponse identifier response)",
                "Right (encodeResponse version response)",
            ),
        ]
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn the_renamed_envelope_keeps_each_field_and_dispatches_the_original_body() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-envelope").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("envelope reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in envelope_changes()
            .into_iter()
            .chain(rule_and_dispatch_changes())
        {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("alter envelope");
            assert!(
                extract("json")
                    .expect_err("unverified envelope")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore envelope");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let pair = extract("metadata").expect("field presence comparison");
        assert_eq!(pair, "metadata\t1\n");
        let reader = crate::reader_proof::Reader::HaskellPair;
        reader
            .check(project, &pair, crate::reader_proof::Outcome::Accepted)
            .expect("prove the paired assertion");
        let test = "carries \"expected\" == carries \"rules\"";
        assert_eq!(source.matches(test).count(), 1);
        write::file(
            &file,
            source.replace(test, &test.replace("==", "/=")).as_bytes(),
        )
        .expect("reverse field presence");
        let flipped = extract("metadata").expect("reversed comparison");
        assert_eq!(flipped, "metadata\t0\n");
        reader
            .check(
                project,
                &flipped,
                crate::reader_proof::Outcome::Counterexample,
            )
            .expect("reversing equality must break the proof");
        write::file(&file, source.as_bytes()).expect("restore comparison");
        let restored = extract("metadata").expect("restored comparison");
        assert_eq!(restored, pair);
        reader
            .check(project, &restored, crate::reader_proof::Outcome::Accepted)
            .expect("prove the restored assertion");
    }

    fn recorded_paragraph_changes() -> [(&'static str, &'static str); 17] {
        [
            (
                "(\"inline_extent\", isRight . nonNegative)",
                "(\"inline_extent\", isRight . positive)",
            ),
            (
                "(\"code\",oneOfNames [\"compose.transition-limit\",\"compose.construct-limit\"",
                "(\"code\",oneOfNames [\"compose.search-limit\",\"compose.construct-limit\"",
            ),
            (
                "limitOffsets = orderedOffsets (\\first _ -> first == 0)",
                "limitOffsets = orderedOffsets (\\first _ -> first /= 0)",
            ),
            (
                "\"compose.tab-stop-limit\"]), (\"range\",limitOffsets)",
                "\"compose.tab-limit\"]), (\"range\",limitOffsets)",
            ),
            (
                "length fields == length checks",
                "length fields /= length checks",
            ),
            (
                "maybe False check (lookup key fields)",
                "maybe True check (lookup key fields)",
            ),
            ("all check items", "any check items"),
            (
                "0 <= start && start <= stop && relation start stop",
                "0 < start && start <= stop && relation start stop",
            ),
            (
                "suiteOrdinal (Number number) = number >= 0",
                "suiteOrdinal (Number number) = number > 0",
            ),
            (
                "(\"advance\", isRight . nonNegative)",
                "(\"advance\", isRight . positive)",
            ),
            (
                "if repeatedMark then (==) else (<)",
                "if repeatedMark then (<) else (==)",
            ),
            (
                "symbol == Null || isRight (scalarValue symbol)",
                "symbol == Null && isRight (scalarValue symbol)",
            ),
            (
                "(\"side\",oneOfNames [\"before\",\"after\"])",
                "(\"side\",oneOfNames [\"before\",\"above\"])",
            ),
            (
                "(\"range\",\\value -> value == Null || orderedOffsets (<) value)",
                "(\"range\",\\value -> value == Null || orderedOffsets (<=) value)",
            ),
            (
                "(\"range\",orderedOffsets (<=)) ])] value",
                "(\"range\",orderedOffsets (<)) ])] value",
            ),
            (
                "integer low high (Number value) | low <= value && value <= high",
                "integer low high (Number value) | low < value && value <= high",
            ),
            (
                "scalarValue (StringValue [c]) | scalar c",
                "scalarValue (StringValue (c:_)) | scalar c",
            ),
        ]
    }

    fn recorded_refusal_changes() -> [(&'static str, &'static str); 14] {
        [
            (
                "orderedOffsets (\\start _ -> start == 0)",
                "orderedOffsets (\\start _ -> start /= 0)",
            ),
            (
                "name `elem` [\"compose.transition-limit\",\"compose.construct-limit\"",
                "name `elem` [\"compose.search-limit\",\"compose.construct-limit\"",
            ),
            (
                "\"compose.construct-limit\",\"compose.tab-stop-limit\",\"layout.heading-does-not-fit\"",
                "\"compose.tab-stop-limit\",\"layout.heading-does-not-fit\"",
            ),
            (
                "Just _ -> exactFields [(\"refusal\", recordedRefusal)] value",
                "Just _ -> exactFields [(\"refusal\", suiteResponse)] value",
            ),
            (
                "case lookup \"refusal\" result of",
                "case lookup \"lines\" result of",
            ),
            (
                "let validRange = case lookup \"code\" fields of",
                "let validRange = case lookup \"range\" fields of",
            ),
            (
                "\"input.break-inside-construct\") -> orderedOffsets (<=)",
                "\"input.break-inside-construct\") -> orderedOffsets (<)",
            ),
            (
                "\"layout.heading-does-not-fit\"] -> orderedOffsets",
                "\"layout.title-does-not-fit\"] -> orderedOffsets",
            ),
            (
                "\"layout.line-does-not-fit\"] -> orderedOffsets (<)",
                "\"layout.line-does-not-fit\"] -> orderedOffsets (<=)",
            ),
            (
                "\"layout.label-does-not-fit\"] -> (== Array [Number 0,Number 0])",
                "\"layout.label-does-not-fit\"] -> (== Array [Number 0,Number 1])",
            ),
            (
                "        _ -> const False\n  in exactFields",
                "        _ -> const True\n  in exactFields",
            ),
            (
                "(\"code\",hasText), (\"range\",validRange)",
                "(\"code\",hasText), (\"offsets\",validRange)",
            ),
            ("recordedRefusal _ = False", "recordedRefusal _ = True"),
            ("suiteDocument _ _ = False", "suiteDocument _ _ = True"),
        ]
    }

    fn recorded_continuous_changes() -> [(&'static str, &'static str); 13] {
        [
            ("then null spreads && all", "then not (null spreads) && all"),
            (
                "lookup \"grid\" result, lookup \"lines\" result, lookup \"spreads\" result",
                "lookup \"grid\" result, lookup \"lines\" result, lookup \"lines\" result",
            ),
            (
                "length result == 4 && maybe False",
                "length result == 3 && maybe False",
            ),
            (
                "maybe False (everyItem diagnostic)",
                "maybe True (everyItem diagnostic)",
            ),
            (
                "(everyItem diagnostic) (lookup \"diagnostics\" result)",
                "(everyItem diagnostic) (lookup \"lines\" result)",
            ),
            (
                "matchesGrid grid rows && if grid == Null",
                "matchesGrid grid spreads && if grid == Null",
            ),
            (
                "if grid == Null\n          then null spreads",
                "if grid /= Null\n          then null spreads",
            ),
            (
                "null spreads && all (exactFields",
                "null spreads || all (exactFields",
            ),
            (
                "(\"line\",suiteLine)]) rows",
                "(\"line\",suiteLine)]) spreads",
            ),
            (
                "(\"block_id\",hasText),(\"line\",suiteLine)",
                "(\"block_id\",hasText),(\"line\",suiteDiagnostic)",
            ),
            (
                "(\"block_id\",hasText), (\"diagnostic\",suiteDiagnostic)",
                "(\"block_id\",hasText), (\"diagnostic\",suiteLine)",
            ),
            (
                "else isJust (recordedLayout spreads rows)",
                "else isJust (recordedLayout rows spreads)",
            ),
            (
                "else isJust (recordedLayout spreads rows)\n      _ -> False",
                "else isJust (recordedLayout spreads rows)\n      _ -> True",
            ),
        ]
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn the_renamed_continuous_result_preserves_the_empty_spread_check() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-continuous").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("continuous reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = recorded_continuous_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let empty_reader = crate::reader_proof::Reader::HaskellSpreads;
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

    #[test]
    fn cluster_and_page_controls_change_one_expression_each() -> std::io::Result<()> {
        let protocol = super::module_path("Protocol");
        crate::reader_proof::check_targets(&protocol, &cluster_coverage_changes())?;
        crate::reader_proof::check_targets(&protocol, &recorded_partition_changes())
    }

    fn recorded_partition_changes() -> [(&'static str, &'static str); 18] {
        [
            ("null labels || not (null cols)", "null labels || null cols"),
            (
                "foldM spreadPart (1,Null,0,rows)",
                "foldM spreadPart (1,Null,1,rows)",
            ),
            ("(zip [0..] spreads)", "(zip [1..] spreads)"),
            ("guard (null rest)", "guard (not (null rest))"),
            (
                "closedPart margin && closedPart ending",
                "(closedPart margin || closedPart ending)",
            ),
            (
                "lookup \"index\" fields == Just (Number i) && not (null pages)",
                "lookup \"index\" fields == Just (Number i) || not (null pages)",
            ),
            (
                "foldM (pagePart i) state pages",
                "foldM (pagePart (i+1)) state pages",
            ),
            (
                "name `elem` [\"running_head\",\"page_number\"]",
                "name `elem` [\"running_head\",\"page_label\"]",
            ),
            (
                "(\"x\",coordinate),(\"y\",coordinate)",
                "(\"x\",coordinate),(\"y\",suiteOrdinal)",
            ),
            (
                "length fields == 3 + length labels",
                "length fields == 2 + length labels",
            ),
            (
                "i == n `div` 2 && side /= previous",
                "i == n `div` 2 && side == previous",
            ),
            (
                "foldM (columnPart n) (0,cursor,rest) cols",
                "foldM (columnPart n) (0,0,rest) cols",
            ),
            (
                "pure (n+1,side,at,remaining)",
                "pure (n+1,previous,at,remaining)",
            ),
            (
                "lower <= i && a == cursor && a < b",
                "lower < i && a == cursor && a < b",
            ),
            ("genericSplitAt (b-a) rest", "genericSplitAt (b-a+1) rest"),
            (
                "lookup \"column\" row == Just (Number i)",
                "lookup \"column\" row == Just (Number n)",
            ),
            (
                "toInteger (length group) == b-a && all belongs group",
                "toInteger (length group) <= b-a && all belongs group",
            ),
            ("pure (i+1,b,remaining)", "pure (i,b,remaining)"),
        ]
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn the_renamed_page_folds_preserve_labels_and_the_unplaced_suffix() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-partition").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("partition reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = recorded_partition_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let label_reader = crate::reader_proof::Reader::HaskellLabel;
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

    fn recorded_object_changes() -> [(&'static str, &'static str); 17] {
        [
            (
                "(\"leading_rule\",(== Boolean True))",
                "(\"leading_rule\",(== Boolean False))",
            ),
            (
                "(\"block_id\",hasText), (\"offset\",suiteOrdinal)",
                "(\"block_id\",hasText), (\"offset\",hasText)",
            ),
            ("suiteAddress Null = True", "suiteAddress Null = False"),
            (
                "suiteOrdinal a && suiteOrdinal b",
                "suiteOrdinal a && suiteOrdinal a",
            ),
            (
                "\"after-reference\",\"column-foot\",\"next-column\",\"inline-start\",\"inline-end\"",
                "\"after-reference\",\"column-foot\",\"next-column\",\"inline-start\",\"inline\"",
            ),
            (
                "let boolean (Boolean _) = True",
                "let boolean (Boolean _) = False",
            ),
            (
                "other = lookup \"previous\" fields /= Just Null",
                "other = lookup \"previous\" fields == Just Null",
            ),
            (
                "trailing = lookup \"next\" fields == Just Null",
                "trailing = lookup \"next\" fields /= Just Null",
            ),
            ("a < b && (a > 0) == other", "a <= b && (a > 0) == other"),
            (
                "if other then (== Boolean False) else boolean",
                "if other then (== Boolean True) else boolean",
            ),
            ("(\"header\",boolean)", "(\"footer\",boolean)"),
            (
                "if trailing then (== Boolean True) else boolean",
                "if trailing then (== Boolean False) else boolean",
            ),
            (
                "maybe False (isRight . nonNegative) (lookup \"x\" row)",
                "maybe True (isRight . nonNegative) (lookup \"x\" row)",
            ),
            (
                "length row == 6 && suitePicture plate",
                "length row == 7 && suitePicture plate",
            ),
            (
                "length row == 6 && suiteTable table",
                "length row == 6 && suitePicture table",
            ),
            (
                "(lookup \"illustration\" row, lookup \"table\" row)",
                "(lookup \"table\" row, lookup \"illustration\" row)",
            ),
            (
                "(Object row) = do\n  StringValue key <- lookup \"block_id\" row",
                "(Object row) = do\n  StringValue key <- lookup \"leading_id\" row",
            ),
        ]
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn the_renamed_object_rows_bind_the_table_rules_and_picture_placement() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-object").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("object reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = recorded_object_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let leading_reader = crate::reader_proof::Reader::HaskellLeading;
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

    fn page_geometry_changes() -> [(&'static str, &'static str); 20] {
        [
            (
                "if mode == \"vertical-rl\" then (block, inline) else (inline, block)",
                "if mode == \"vertical-rl\" then (inline, block) else (inline, block)",
            ),
            (
                "countCells * cell + (countCells - 1) * gap",
                "countCells * cell + countCells * gap",
            ),
            (
                "ensure (extent <= 2147483647)",
                "ensure (extent < 2147483647)",
            ),
            (
                "documentField \"invalid page\" $",
                "documentField \"invalid page em\" $",
            ),
            (
                "\"orphan_minimum_lines\", \"widow_minimum_lines\",\"labels\"",
                "\"orphan_minimum_lines\", \"widow_minimum_lines\",\"labels\",\"other\"",
            ),
            ("\"invalid page \" ++ name", "\"invalid page \" ++ \"em\""),
            (
                "field \"characters_per_line\" positive",
                "field \"characters_per_line\" nonNegative",
            ),
            (
                "field \"column_gap\" nonNegative",
                "field \"column_gap\" positive",
            ),
            (
                "measure <- gridSpan em characters 0",
                "measure <- gridSpan em characters 1",
            ),
            (
                "across <- gridSpan measure columns columnGap",
                "across <- gridSpan measure linesPerColumn lineGap",
            ),
            (
                "block <- gridSpan em linesPerColumn lineGap",
                "block <- gridSpan em columns columnGap",
            ),
            (
                "defaulted key 1 smallPositive fields",
                "defaulted key 2 smallPositive fields",
            ),
            ("integer 1 65535 value", "integer 1 65536 value"),
            (
                "orphans <- limit \"orphan_minimum_lines\"",
                "orphans <- limit \"widow_minimum_lines\"",
            ),
            (
                "documentField \"invalid page labels\" (optional \"labels\" readPageCopy fields)",
                "documentField \"invalid page labels\" (optional \"label\" readPageCopy fields)",
            ),
            (
                "(\"height\", Number height), (\"line_extent\", Number measure)",
                "(\"height\", Number width), (\"line_extent\", Number measure)",
            ),
            (
                "PageGrid (mode == \"vertical-rl\") columns linesPerColumn",
                "PageGrid (mode == \"vertical-rl\") linesPerColumn columns",
            ),
            (
                "(measure + columnGap) (em + lineGap)",
                "(measure + lineGap) (em + columnGap)",
            ),
            (
                "em measure orphans widows copy",
                "em measure widows orphans copy",
            ),
            (
                "pure (measure, grid, Just settings)",
                "pure (em, grid, Just settings)",
            ),
        ]
    }

    fn parallel_area_changes() -> [(&'static str, &'static str); 6] {
        [
            (
                "cell < em && across + cell * chars + clearance <= 2147483647",
                "cell < em && across + cell * chars + clearance < 2147483647",
            ),
            (
                "defaulted \"clearance\" (em + em) nonNegative fields",
                "defaulted \"clearance\" em nonNegative fields",
            ),
            (
                "across + maybe 0 parallelWidth area",
                "across + maybe 1 parallelWidth area",
            ),
            (
                "side == \"head\" || side == \"foot\"",
                "side == \"head\" || side == \"right\"",
            ),
            (
                "defaulted \"note_gap\" lineGap nonNegative fields",
                "defaulted \"note_gap\" lineGap positive fields",
            ),
            (
                "vertical && setting == \"spread\"",
                "not vertical && setting == \"spread\"",
            ),
        ]
    }

    fn running_head_changes() -> [(&'static str, &'static str); 14] {
        [
            (
                "(isJust recto || (not (isJust verso) && isJust folio))",
                "(isJust recto || isJust folio)",
            ),
            (
                "\"omit_heads_on\",\"omit_numbers_on\",\"bottom_center_numbers_on\"",
                "\"omit_heads_on\",\"omit_numbers_on\",\"center_numbers_on\"",
            ),
            ("\"even_head\" title fields", "\"odd_head\" title fields"),
            (
                "BottomOuter edge fields <*> optional \"gap\" nonNegative fields",
                "BottomOuter edge fields <*> optional \"gap\" positive fields",
            ),
            (
                "defaulted \"head_position\" TopOuter edge fields",
                "defaulted \"head_position\" BottomOuter edge fields",
            ),
            ("(\"one-and-half\",True)", "(\"one-and-half\",False)"),
            ("(\"overlap\",True)", "(\"overlap\",False)"),
            (
                "defaulted \"omit_numbers_on\" Set.empty leaves fields",
                "defaulted \"omit_heads_on\" Set.empty leaves fields",
            ),
            (
                "physical <- array positive item",
                "physical <- array nonNegative item",
            ),
            (
                "Set.size chosen == length physical",
                "Set.size chosen <= length physical",
            ),
            ("(\"fore-edge\",ForeEdge)", "(\"fore-edge\",TopCenter)"),
            ("flag _ = Left \"invalid inset\"", "flag _ = Right False"),
            (
                "ensure (not (null text)) \"empty running head\"",
                "ensure (null text) \"empty running head\"",
            ),
            (
                "extent <- required \"size\" size fields",
                "extent <- required \"text\" size fields",
            ),
        ]
    }

    fn cluster_coverage_changes() -> [(&'static str, &'static str); 8] {
        [
            (
                "where ends = map (rangeEnd . clusterRange)",
                "where ends = map (rangeStart . clusterRange)",
            ),
            ("filter (not . snd)", "filter snd"),
            (
                "Core.pairedEdges text ++ [False]",
                "Core.pairedEdges text ++ [True]",
            ),
            (
                "previous == rangeStart r && rangeStart r < rangeEnd r",
                "previous <= rangeStart r && rangeStart r < rangeEnd r",
            ),
            (
                "Set.member (rangeEnd r) scalarEnds",
                "Set.member (rangeStart r) scalarEnds",
            ),
            ("ord c < 0x800 = 2", "ord c <= 0x800 = 2"),
            (
                "rangeEnd r - rangeStart r) ranges) == sum",
                "rangeEnd r - rangeStart r) ranges) <= sum",
            ),
            (
                "ends = 0 : map rangeEnd ranges",
                "ends = 1 : map rangeEnd ranges",
            ),
        ]
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_cluster_coverage_uses_scalar_ends_and_the_complete_byte_count() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-cluster-coverage").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in cluster_coverage_changes() {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            assert!(
                extract("json")
                    .expect_err("unverified cluster coverage")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_constructs_guard_annotation_fields_and_both_ruby_sources() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-construct-inputs").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "required \"ruby_kind\" (enum [(\"mono\", Mono)",
                "required \"ruby_kind\" (enum [(\"mono\", Group)",
            ),
            (
                "checked [\"mark\"] (EmphasisDots",
                "checked [\"position\"] (EmphasisDots",
            ),
            (
                "required \"cells\" smallPositive fields",
                "required \"cells\" offset fields",
            ),
            (
                "if document then [\"annotation\",\"position\"]",
                "if not document then [\"annotation\",\"position\"]",
            ),
            (
                "defaulted \"position\" Superscript",
                "defaulted \"position\" Subscript",
            ),
            ("validateCoverage text\n  pure text", "pure ()\n  pure text"),
            (
                "RubyRun <$> required \"base\" range fields",
                "RubyRun <$> required \"annotation\" range fields",
            ),
            (
                "valid reading (rubyAnnotation run)",
                "valid scalars (rubyAnnotation run)",
            ),
            (
                "first <= rangeStart (rubyBase run)",
                "first < rangeStart (rubyBase run)",
            ),
            ("&& coveredRuns scalars item", "|| coveredRuns scalars item"),
            ("ensure (all covered items)", "ensure (any covered items)"),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            assert!(
                extract("json")
                    .expect_err("unverified construct inputs")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_options_preserve_internal_breaks_character_tabs_and_setting_priority() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-paragraph-options").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "internal n = n > 0 && n < limit",
                "internal n = n >= 0 && n < limit",
            ),
            (
                "(\"discretionary\", Discretionary)",
                "(\"discretionary\", Mandatory)",
            ),
            (
                "ensure (all (internal . breakOffset) breaks)",
                "ensure (any (internal . breakOffset) breaks)",
            ),
            (
                "lookup \"character\" fields == Nothing",
                "lookup \"character\" fields /= Nothing",
            ),
            ("(\"center\", TabCenter)", "(\"center\", TabEnd)"),
            (
                "defaulted \"tab_stops\" [] (array tabStop)",
                "defaulted \"breaks\" [] (array tabStop)",
            ),
            (
                "ensure (indent < measure) (describe",
                "ensure (indent <= measure) (describe",
            ),
            (
                "defaulted \"alignment\" Justify",
                "defaulted \"alignment\" Center",
            ),
            (
                "optional \"widow_minimum_clusters\" smallPositive",
                "optional \"widow_minimum_clusters\" offset",
            ),
            (
                "Just (StringValue _) -> \"invalid writing_mode\"",
                "Just (StringValue _) -> \"invalid alignment\"",
            ),
            (
                "defaulted \"writing_mode\" HorizontalTb",
                "defaulted \"writing_mode\" VerticalRl",
            ),
            (
                "settings <- field \"invalid style\"",
                "settings <- field \"invalid tab_stops\"",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified paragraph options");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_styles_preserve_the_closed_choices_and_both_kinsoku_exclusions() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-style-choices").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "settings /= Just \"very-strict\"",
                "settings == Just \"very-strict\"",
            ),
            (
                "settings == Just \"unbreakable\" &&",
                "settings == Just \"unbreakable\" ||",
            ),
            (
                "settings == Just \"matrix\"",
                "settings == Just \"reclassify\"",
            ),
            (
                "\"newspaper-2020\", \"jis-reading-2020\"",
                "\"newspaper-2020\", \"novel-2020\"",
            ),
            (
                "(\"ruby.alignment\", [\"nakatsuki\", \"katatsuki\"])",
                "(\"ruby.alignment\", [\"nakatsuki\", \"katatsuki\", \"other\"])",
            ),
            (
                "ensure (name `elem` profiles)",
                "ensure (name `notElem` profiles)",
            ),
            (
                "ensure (compatibleKinsoku settings)",
                "ensure (compatibleKinsoku [])",
            ),
            (
                "maybe \"jlreq-2020\" id (lookup \"profile\" settings)",
                "maybe \"book-2020\" id (lookup \"profile\" settings)",
            ),
            ("key /= \"profile\"]))", "key == \"profile\"]))"),
            (
                "maybe False (name `elem`) (lookup key styleOptions)",
                "maybe True (name `elem`) (lookup key styleOptions)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified style values");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_settings_preserve_the_question_column_and_override_precedence() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-style-settings").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Spec"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "maybe \"\" (Map.findWithDefault \"\" key)",
                "maybe \"\" (Map.findWithDefault \"loose\" key)",
            ),
            ("(\"book-2020\",12)", "(\"book-2020\",13)"),
            ("(\"jis-reading-2020\",11)", "(\"jlreq-2020\",11)"),
            (
                "Map.lookup (styleProfile st) profiles",
                "Map.lookup key profiles",
            ),
            (
                "Map.findWithDefault \"\" key) (Map.lookup (styleProfile st)",
                "Map.findWithDefault \"\" (styleProfile st)) (Map.lookup (styleProfile st)",
            ),
            (
                ") key (styleSettings st)",
                ") (styleProfile st) (styleSettings st)",
            ),
            ("case drop (i-1) fields of", "case drop i fields of"),
            ("Just (name,value)", "Just (value,name)"),
            ("name /= \"question\"", "name == \"question\""),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified style settings");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_key_checks_use_each_cluster_and_the_actual_shaped_source() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-cluster-key-admission").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "mapM_ validateKey (shapedClusters text)",
                "mapM_ validateKey (take 1 (shapedClusters text))",
            ),
            (
                "metricsFrame == Proportional || scalarCount",
                "metricsFrame == HalfEm || scalarCount",
            ),
            ("scalarCount == 2 && listed", "scalarCount == 3 && listed"),
            (
                "scalarCount == 1 || scalarCount",
                "scalarCount == 0 || scalarCount",
            ),
            (
                "fromMaybe (shapedFrame text) (clusterFrame one)",
                "fromMaybe FullEm (clusterFrame one)",
            ),
            (
                "(toInteger (Text.length piece))",
                "(toInteger (Text.length (shapedSource text)))",
            ),
            (
                "(Map.member piece listings)",
                "(Map.member (shapedSource text) listings)",
            ),
            (
                "preparedSlice source (clusterRange one)",
                "preparedSlice source (Range 0 (rangeEnd (clusterRange one)))",
            ),
            (
                "input.cluster-covers-multiple-keys: a non-proportional shaped cluster may cover only one Appendix A key",
                "input.cluster-covers-multiple-keys: unexpected key count",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified cluster key admission");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_association_checks_use_both_cursors_and_visit_the_entire_base() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-ruby-association").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "finish <- foldM advance (first,0) runs",
                "finish <- foldM advance (first,0) (take 1 runs)",
            ),
            ("validateShaped reading\n  ensure", "pure ()\n  ensure"),
            ("not (null runs)", "null runs"),
            (
                "kind /= Group || length runs == 1",
                "kind /= Mono || length runs == 1",
            ),
            ("finish == (limit,extent)", "finish == (extent,limit)"),
            ("a == baseCursor && a < b", "a == markCursor && a < b"),
            ("c == markCursor && c < e", "c == baseCursor && c < e"),
            (
                "e <= extent && c `elem` edges",
                "e <= extent && e `elem` edges",
            ),
            (
                "pure (b,e)\nvalidateAnnotation",
                "pure (e,b)\nvalidateAnnotation",
            ),
            (
                "validateAnnotation (Script _ mark _) = validateShaped mark",
                "validateAnnotation (Script _ _ _) = pure ()",
            ),
            (
                "mapM_ validateAnnotation (requestConstructs request)",
                "mapM_ validateAnnotation (take 1 (requestConstructs request))",
            ),
            (
                "mapM_ validateConstruct (requestConstructs request)",
                "mapM_ validateConstruct (reverse (requestConstructs request))",
            ),
            (
                "rangeStart base `elem` edges && rangeEnd base `elem` edges",
                "rangeStart base `elem` edges || rangeEnd base `elem` edges",
            ),
            (
                "kind /= Mono || base `elem` map",
                "kind /= Group || base `elem` map",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified ruby association");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_break_checks_distinguish_measured_ends_from_permitted_offsets() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-furiwake-validation").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            ("all uncrossed [", "any uncrossed ["),
            ("a < c && c < b && b < d", "a < c && c <= b && b < d"),
            ("c < a && a < d && d < b", "c < a && a < d && d <= b"),
            (
                "left : rest <- tails (requestConstructs request)",
                "left : rest <- tails (drop 1 (requestConstructs request))",
            ),
            (
                "all (`elem` edges) offsets",
                "all (`elem` edges) (drop 1 offsets)",
            ),
            (
                "offsets = filter (/= 0) (map breakOffset (requestBreaks request))",
                "offsets = filter (/= 1) (map breakOffset (requestBreaks request))",
            ),
            (
                "length offsets == Set.size (Set.fromList offsets)",
                "length offsets >= Set.size (Set.fromList offsets)",
            ),
            (
                "mapM_ validateFuriwake (requestConstructs request)",
                "mapM_ validateFuriwake (drop 1 (requestConstructs request))",
            ),
            (
                "rangeStart r < o && o < rangeEnd r",
                "rangeStart r < o && o <= rangeEnd r",
            ),
            (
                "ends = map (rangeEnd . clusterRange) (shapedClusters text)\n      ensure (columns",
                "ends = map (rangeStart . clusterRange) (shapedClusters text)\n      ensure (columns",
            ),
            (
                "columns <= 1 + length (filter inside ends)",
                "columns < 1 + length (filter inside ends)",
            ),
            (
                "length (filter inside offsets) == columns - 1",
                "length (filter inside offsets) /= columns - 1",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified furiwake validation");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    fn tab_protocol_changes() -> [(&'static str, &'static str); 13] {
        [
            (
                "all (< requestLineExtent request) positions",
                "all (<= requestLineExtent request) positions",
            ),
            (
                "distinctPositions positions) \"input.",
                "distinctPositions (drop 1 positions)) \"input.",
            ),
            ("start <= o && o < end", "start < o && o < end"),
            ("o < end) tabOffsets", "o <= end) tabOffsets"),
            (
                "tabOffsets) <= length positions",
                "tabOffsets) < length positions",
            ),
            (
                "map tabPosition (requestTabStops request)",
                "map tabPosition (reverse (requestTabStops request))",
            ),
            (
                "preparedSlice source r == Text.singleton '\\t'",
                "preparedSlice source r /= Text.singleton '\\t'",
            ),
            (
                "not (offLineAt request (rangeStart r))",
                "not (offLineAt request (rangeEnd r))",
            ),
            (
                "breakKind b == Mandatory, breakOffset b > 0",
                "breakKind b /= Mandatory, breakOffset b > 0",
            ),
            ("mandatoryEdges = 0 : sort", "mandatoryEdges = 1 : sort"),
            ("drop 1 mandatoryEdges", "drop 2 mandatoryEdges"),
            ("a /= b && adjacentDifferent", "a == b && adjacentDifferent"),
            (
                "adjacentDifferent (sort positions)",
                "adjacentDifferent (reverse positions)",
            ),
        ]
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_tab_checks_partition_line_signs_at_mandatory_breaks() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-tab-validation").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let reject = |name: &str, changes: &[(&str, &str)]| {
            let file = project.join(super::module_path(name));
            let source = fs::read_to_string(&file).expect("input");
            for &(before, after) in changes {
                assert_eq!(source.matches(before).count(), 1, "{before}");
                write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
                let failure = extract("json").expect_err("unverified tab validation");
                assert!(
                    failure.to_string().contains("reader:"),
                    "{after}: {failure}"
                );
            }
            write::file(&file, source.as_bytes()).expect("restore input");
        };
        reject("Protocol", &tab_protocol_changes());
        reject(
            "Model",
            &[
                (
                    "rangeStart range <= offset && offset < rangeEnd range",
                    "rangeStart range < offset && offset < rangeEnd range",
                ),
                (
                    "any holds (requestConstructs req)",
                    "all holds (requestConstructs req)",
                ),
                (
                    "TateChuYoko {} -> mode == VerticalRl",
                    "TateChuYoko {} -> mode /= VerticalRl",
                ),
            ],
        );
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_refusals_take_the_least_strictly_internal_break() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-construct-refusal").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Core"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "Just (code,range) <- paragraphRefusal req atoms",
                "Just (code,range) <- paragraphRefusal req (reverse atoms)",
            ),
            (
                "Right (Refusal code range)",
                "Right (Refusal code (Range 0 end))",
            ),
            (
                "    end = sourceEnd req\n    refusals",
                "    end = 0\n    refusals",
            ),
            ("refusals = sortOn id", "refusals = sortOn negate"),
            ("refused:_ <- refusals", "refused:_ <- reverse refusals"),
            (
                "(\"input.break-inside-construct\",Range refused refused)",
                "(\"input.break-inside-construct\",Range refused (refused + 1))",
            ),
            (
                "length (requestConstructs req) > 4096",
                "length (requestConstructs req) >= 4096",
            ),
            (
                "length (requestTabStops req) > 4096",
                "length (requestTabStops req) >= 4096",
            ),
            (
                "(\"compose.construct-limit\",Range 0 end)",
                "(\"compose.tab-stop-limit\",Range 0 end)",
            ),
            (
                "(\"compose.tab-stop-limit\",Range 0 end)",
                "(\"compose.tab-stop-limit\",Range end end)",
            ),
            ("o > 0, k <-", "o > 1, k <-"),
            (
                "k <- requestConstructs req, inside o",
                "k <- drop 1 (requestConstructs req), inside o",
            ),
            (
                "inside o (constructRange k), refuses k o",
                "inside (o+1) (constructRange k), refuses k o",
            ),
            ("refuses k o]", "refuses k (o+1)]"),
            (
                "refuses Furiwake {} _ = False",
                "refuses Furiwake {} _ = True",
            ),
            (
                "refuses k o = not (canSplitConstruct atoms k o)",
                "refuses k o = canSplitConstruct atoms k o",
            ),
            (
                "    atoms = normalize req\n    end",
                "    atoms = drop 1 (normalize req)\n    end",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified construct refusal");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_math_classes_prefer_literal_keys_and_accept_exactly_two_classes() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-math-lookup").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Spec"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "listedKey t | Map.member t listings = t",
                "listedKey t | not (Map.member t listings) = t",
            ),
            (
                "listedKey t = Map.findWithDefault t t foldings",
                "listedKey t = Map.findWithDefault \"\" t foldings",
            ),
            (
                "Map.findWithDefault [] (listedKey t) listings, n == 17",
                "Map.findWithDefault [] t listings, n == 17",
            ),
            ("n == 17 || n == 18] of", "n == 17 && n == 18] of"),
            ("n == 17 || n == 18] of", "n == 17 || n == 19] of"),
            (
                "n:_ -> Just n\n  [] -> Nothing\n\nclassify",
                "n:_ -> Just (n + 1)\n  [] -> Nothing\n\nclassify",
            ),
            (
                "n:_ -> Just n\n  [] -> Nothing\n\nclassify",
                "n:_ -> Just n\n  [] -> Just 17\n\nclassify",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified math token lookup");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_splits_use_the_measured_atoms_and_strict_interior() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-construct-break-callers").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Normalize"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "inside x (Range a b) = a < x && x < b",
                "inside x (Range a b) = a <= x && x < b",
            ),
            (
                "zipWith atom [0..] (shapedClusters shape)",
                "zipWith atom [1..] (shapedClusters shape)",
            ),
            (
                "zipWith atom [0..] (shapedClusters shape)",
                "zipWith atom [0..] (reverse (shapedClusters shape))",
            ),
            (
                "r = clusterRange c\n        txt",
                "r = Range 0 (rangeEnd (clusterRange c))\n        txt",
            ),
            ("Atom index r txt size", "Atom index r \"\" size"),
            (
                "EmphasisDots {} -> True\n  Warichu",
                "EmphasisDots {} -> False\n  Warichu",
            ),
            (
                "Warichu {} -> True\n  Furiwake",
                "Warichu {} -> False\n  Furiwake",
            ),
            (
                "Furiwake {} -> False\n  Ruby",
                "Furiwake {} -> True\n  Ruby",
            ),
            ("Ruby _ Group _ _ -> False", "Ruby _ Group _ _ -> True"),
            (
                "((==offset) . rangeEnd . rubyBase)",
                "((==offset) . rangeStart . rubyBase)",
            ),
            (
                "rangeStart (atomRange a) == offset ||",
                "rangeStart (atomRange a) == offset &&",
            ),
            (
                "&& mathClass (atomText a) /= Nothing) atoms",
                "&& mathClass (atomText a) == Nothing) atoms",
            ),
            (
                "Nothing) atoms\n  _ -> False",
                "Nothing) atoms\n  _ -> True",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified construct break callers");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_reply_keeps_the_refusal_range_and_envelope_identity() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-refusal-fields").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "encodeEnvelope \"jlreq.conformance.paragraph/1\" identifier (responseJson response)",
                "encodeEnvelope \"jlreq.conformance.document/1\" identifier (responseJson response)",
            ),
            (
                "(\"id\", StringValue identifier), (\"response\", response)",
                "(\"id\", StringValue version), (\"response\", response)",
            ),
            ("(\"response\", response)])", "(\"answer\", response)])"),
            (
                "(\"spec\", StringValue \"jlreq-2020-08-11+unicode-17.0.0\")",
                "(\"spec\", StringValue \"jlreq-2020-08-11+unicode-16.0.0\")",
            ),
            (
                "indexJson = Number . toInteger",
                "indexJson = Number . negate . toInteger",
            ),
            (
                "Array [indexJson start, indexJson end]",
                "Array [indexJson end, indexJson start]",
            ),
            (
                "StringValue code), (\"range\", rangeJson r)",
                "StringValue (reverse code)), (\"range\", rangeJson r)",
            ),
            ("(\"range\", rangeJson r)])]", "(\"point\", rangeJson r)])]"),
            (
                "responseJson (Refusal code r) = Object [(\"refusal\",",
                "responseJson (Refusal code r) = Object [(\"error\",",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified refusal fields");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_json_writer_checks_each_escape_and_orders_only_object_fields() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-response-bytes").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            ("sortOn fst fields", "sortOn (reverse . fst) fields"),
            (
                "quote key ++ \":\" ++ render item",
                "quote key ++ \",\" ++ render item",
            ),
            ("map render values", "map render (reverse values)"),
            (
                "Number number -> show number",
                "Number number -> show (abs number)",
            ),
            ("Boolean True -> \"true\"", "Boolean True -> \"false\""),
            (
                "concatMap escaped contents",
                "concatMap escaped (reverse contents)",
            ),
            ("escaped '\\b' = \"\\\\b\"", "escaped '\\b' = \"\\\\t\""),
            ("ord c < 32 = let digits", "ord c <= 32 = let digits"),
            (
                "replicate (4 - length digits) '0'",
                "replicate (3 - length digits) '0'",
            ),
            ("showHex (ord c) \"\" in", "showHex (ord c + 1) \"\" in"),
            (
                "otherwise = [c]\n\nunitJson",
                "otherwise = [c, c]\n\nunitJson",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified response bytes");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_document_notes_keep_the_mode_check_cell_and_measured_body() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-note-inputs").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(max 1 (width - inset)) block",
                "(max 1 (width + inset)) block",
            ),
            (
                "noteValues <- items \"notes\"",
                "noteValues <- items \"tables\"",
            ),
            (
                "readFootnote explain measure plan) noteValues",
                "readFootnote explain measure plan) (reverse noteValues)",
            ),
            ("ensure (isJust band)", "ensure (not (isJust band))"),
            ("((== side) . verticalPage)", "((/= side) . verticalPage)"),
            (
                "key || null target)) invalid",
                "key && null target)) invalid",
            ),
            (
                "index <- required \"offset\" offset mark\n    text <- required \"text\" Right fields\n    em <-",
                "index <- required \"offset\" smallPositive mark\n    text <- required \"text\" Right fields\n    em <-",
            ),
            ("ensure (em == cell) invalid", "ensure (em /= cell) invalid"),
            (
                "(not (null (shapedClusters (requestText request)))) invalid",
                "(null (shapedClusters (requestText request))) invalid",
            ),
            (
                "Footnote key target index inset bytes request 0 parallel",
                "Footnote target key index inset bytes request 0 parallel",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified note inputs");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_document_attachments_keep_ordered_groups_and_placement_settings() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-document-attachments").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "weights <- defaulted \"weight\" [2,1]",
                "weights <- defaulted \"weight\" [1,2]",
            ),
            (
                "(field \"invalid illustration\" . readPicture) pictures",
                "(field \"invalid illustration\" . readPicture) (reverse pictures)",
            ),
            (
                "(null tableValues || isJust plan)",
                "(null tableValues && isJust plan)",
            ),
            (
                "(Picture key target index dimensions a b wrap)",
                "(Picture target key index dimensions a b wrap)",
            ),
            (
                "\"minimum_cells\" 9 positive opts",
                "\"minimum_cells\" 8 positive opts",
            ),
            (
                "(side,spacing,cells)) fields",
                "(side,spacing,cells+1)) fields",
            ),
            (
                "ensure (not (null rows)) \"a table needs a data row\"",
                "ensure (null rows) \"a table needs a data row\"",
            ),
            (
                "(sum caption) (sum header) rows gap every both",
                "(sum header) (sum caption) rows gap every both",
            ),
            (
                "\"repeat_header\" False (enum [(\"page\",False),(\"every\",True)])",
                "\"repeat_header\" True (enum [(\"page\",False),(\"every\",True)])",
            ),
            (
                "(\"continuation\",False),(\"both\",True)",
                "(\"continuation\",True),(\"both\",False)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified illustration and table fields");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_document_marks_keep_the_earlier_body_and_the_note_kind() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-document-marks").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "length ids == Set.size (Set.fromList ids)",
                "length ids >= Set.size (Set.fromList ids)",
            ),
            (
                "asTitle (PageTitle title) = Just title",
                "asTitle (PageTitle _) = Nothing",
            ),
            (
                "all (\\(_,role,_) -> not (isEndnote role)) paragraphs",
                "all (\\(_,role,_) -> isEndnote role) paragraphs",
            ),
            (
                "marks <- bodyMarks paragraphs",
                "marks <- bodyMarks (reverse paragraphs)",
            ),
            (
                "[(key,rangeStart (clusterRange c)) | c <- shapedClusters (requestText req)]",
                "[(key,rangeEnd (clusterRange c)) | c <- shapedClusters (requestText req)]",
            ),
            ("Set.member (key,at) marks", "Set.member (key,0) marks"),
            (
                "Set.member (plateTarget p,plateOffset p) marks",
                "Set.member (plateId p,plateOffset p) marks",
            ),
            (
                "Set.member (tableTarget t,tableByte t) marks",
                "Set.member (tableTarget t,0) marks",
            ),
            (
                "Set.member (noteTarget n,noteByte n) marks",
                "Set.member (noteKey n,noteByte n) marks",
            ),
            (
                "if noteParallel n then \"a parallel note must reference the start of a body cluster\"",
                "if not (noteParallel n) then \"a parallel note must reference the start of a body cluster\"",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified document references");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_preflight_visits_each_body_and_note_before_pagination() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-document-preflight").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "validateRequest request) paragraphs",
                "validateRequest request) (reverse paragraphs)",
            ),
            (
                "(validateRequest . noteRequest) footnotes",
                "(validateRequest . noteRequest) (take 0 footnotes)",
            ),
            (
                "Just settings | not (null paragraphs)",
                "Just settings | null paragraphs",
            ),
            (
                "paginatedResponse compose settings grid paragraphs figures footnotes tables",
                "paginatedResponse compose settings grid paragraphs figures [] tables",
            ),
            (
                "continuous grid [] [] paragraphs",
                "continuous Null [] [] paragraphs",
            ),
            (
                "pure (labelDocument plan result)",
                "pure (labelDocument Nothing result)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified document validation and routing");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_continuous_layout_reverses_each_group_and_the_accumulated_rows() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-continuous-document").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "(\"lines\",Array (reverse rows)),(\"spreads\",Array [])",
                "(\"lines\",Array rows),(\"spreads\",Array [])",
            ),
            (
                "(\"spreads\",Array []),(\"diagnostics\",Array (reverse notes))",
                "(\"spreads\",Array []),(\"diagnostics\",Array notes)",
            ),
            (
                "(\"block_id\",StringValue key),\n                            (\"code\",StringValue code)",
                "(\"block_id\",StringValue (reverse key)),\n                            (\"code\",StringValue code)",
            ),
            (
                "(\"code\",StringValue code),(\"range\",rangeJson r)",
                "(\"code\",StringValue (reverse code)),(\"range\",rangeJson r)",
            ),
            (
                "(\"line\",lineJson one)] | one <- ls]",
                "(\"line\",lineJson one)] | one <- reverse ls]",
            ),
            (
                "(\"diagnostic\",diagnosticJson one)] | one <- ds]",
                "(\"diagnostic\",diagnosticJson one)] | one <- reverse ds]",
            ),
            (
                "(reverse placed ++ rows) (reverse reported ++ notes)",
                "(rows ++ reverse placed) (reverse reported ++ notes)",
            ),
            (
                "(reverse reported ++ notes) rest",
                "(reverse reported ++ notes) (reverse rest)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified continuous document responses");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_paragraph_output_preserves_line_geometry_and_reported_ranges() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-paragraph-output").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            ("min 2147483647", "min 2147483646"),
            (
                "map lineJson outputLines",
                "map lineJson (reverse outputLines)",
            ),
            (
                "map diagnosticJson diagnostics))]",
                "map diagnosticJson (reverse diagnostics)))]",
            ),
            (
                "unitJson (lineInlineOrigin line)",
                "unitJson (lineBlockOrigin line)",
            ),
            (
                "unitJson (placementAdvance placement)",
                "unitJson (placementInline placement)",
            ),
            (
                "originJson (ClusterOrigin index) = Object [(\"cluster\"",
                "originJson (ClusterOrigin index) = Object [(\"construct\"",
            ),
            (
                "(attachmentSymbol attachment)",
                "(const Nothing (attachmentSymbol attachment))",
            ),
            (
                "Before -> \"before\"; After -> \"after\"",
                "Before -> \"after\"; After -> \"before\"",
            ),
            (
                "Null rangeJson (diagnosticRange diagnostic)",
                "Null rangeJson (const Nothing (diagnosticRange diagnostic))",
            ),
            (
                "transformJson RotateClockwise = StringValue \"rotate-clockwise\"",
                "transformJson RotateClockwise = StringValue \"identity\"",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified paragraph output");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_page_validation_keeps_paragraph_results_before_headings_and_notes() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-page-admission").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "case Core.paragraphRefusal req (normalize req) of",
                "case Core.paragraphRefusal req (drop 1 (normalize req)) of",
            ),
            (
                "fromMaybe 0 start + width <= pageColumns grid",
                "fromMaybe 0 start + width < pageColumns grid",
            ),
            (
                "spanning (Just (Heading _ _ _ width)) = width",
                "spanning (Just (Heading _ _ _ width)) = if isJust width then Nothing else width",
            ),
            (
                "Just (code,r) -> refused key code r\n        Nothing",
                "Just (code,r) -> refused key code (if null key then r else Range 0 0)\n        Nothing",
            ),
            (
                "Nothing | isJust (asTitle title) && (Spacing.sourceEnd req == 0 || not (fitsColumns grid (asTitle title)))",
                "Nothing | isJust (asTitle title) && (Spacing.sourceEnd req == 0 && not (fitsColumns grid (asTitle title)))",
            ),
            (
                "refused key \"layout.heading-does-not-fit\" (Range 0 (Spacing.sourceEnd req))",
                "refused key \"layout.heading-does-not-fit\" (Range 0 0)",
            ),
            (
                "Nothing -> validate rest",
                "Nothing -> validate (reverse rest)",
            ),
            (
                "validate [] = register [] [] footnotes",
                "validate [] = register [] [] (reverse footnotes)",
            ),
            (
                "in case compose (noteRequest note) of",
                "in case compose (noteRequest (case rest of [] -> note; other:_ -> other)) of",
            ),
            (
                "Right (Refusal code r) -> refused key code r\n          Right (Layout ls ds)",
                "Right (Refusal code r) -> refused (reverse key) code r\n          Right (Layout ls ds)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified body and note refusal order");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_note_registration_pairs_each_line_and_report_before_anchor_ordering() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-note-registration").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            ("(noteByte note,Row key ln note)", "(0,Row key ln note)"),
            (
                "Row key ln note) | ln <- ls",
                "Row (noteTarget note) ln note) | ln <- ls",
            ),
            (
                "Row key ln note) | ln <- ls",
                "Row key ln note) | ln <- reverse ls",
            ),
            (
                "(\"diagnostic\",diagnosticJson d)] | d <- ds]\n            in register",
                "(\"diagnostic\",diagnosticJson d)] | d <- reverse ds]\n            in register",
            ),
            (
                "(\"block_id\",StringValue key),(\"diagnostic\",diagnosticJson d)] | d <- ds]\n            in register",
                "(\"block_id\",StringValue (noteTarget note)),(\"diagnostic\",diagnosticJson d)] | d <- ds]\n            in register",
            ),
            (
                "Map.map (sortOn fst) (Map.fromListWith (++) blocks)",
                "Map.map (reverse . sortOn fst) (Map.fromListWith (++) blocks)",
            ),
            (
                "Map.fromListWith (++) blocks",
                "Map.fromListWith (flip (++)) blocks",
            ),
            (
                "(key,_,_) <- paragraphs, (_,row) <- Map.findWithDefault [] key byTarget",
                "(key,_,_) <- reverse paragraphs, (_,row) <- Map.findWithDefault [] key byTarget",
            ),
            (
                "(_,row) <- Map.findWithDefault [] key byTarget",
                "(_,row) <- reverse (Map.findWithDefault [] key byTarget)",
            ),
            (
                "finish band (concat (reverse reports))",
                "finish band (concat reports)",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified note registration");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_note_capacity_checks_both_areas_before_tables_and_preserves_the_line_range() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-note-overflow").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "ordinary (_,Row _ _ n) = not (noteParallel n)",
                "ordinary (_,Row _ _ n) = noteParallel n",
            ),
            (
                "Map.filter (not . null) (Map.map (filter ordinary)",
                "Map.filter null (Map.map (filter ordinary)",
            ),
            (
                "row@(_,Row _ _ n) <- ordered, noteParallel n",
                "row@(_,Row _ _ n) <- ordered, not (noteParallel n)",
            ),
            (
                "(_,Row key ln _) <- band, lineBlockExtent ln > columnDepth grid",
                "(_,Row key ln _) <- band, lineBlockExtent ln >= columnDepth grid",
            ),
            (
                "code = if verticalPage grid then \"layout.sidenote-does-not-fit\"",
                "code = if not (verticalPage grid) then \"layout.sidenote-does-not-fit\"",
            ),
            (
                "(_,Row key ln n) <- ordered, not (noteParallel n)",
                "(_,Row key ln n) <- ordered, noteParallel n",
            ),
            (
                "noteIndent n >= pageMeasure grid",
                "noteIndent n > pageMeasure grid",
            ),
            (
                "noteDepth True ln > columnDepth grid",
                "noteDepth False ln > columnDepth grid",
            ),
            (
                "(source,Row key ln _) <- ordered, Set.member source titles",
                "(source,Row key ln _) <- ordered, Set.member key titles",
            ),
            (
                "refused key problem (lineRange ln)",
                "refused key problem (Range 0 0)",
            ),
            (
                "columnDepth grid = (columnLines grid-1) * lineStep grid + pageEm grid",
                "columnDepth grid = columnLines grid * lineStep grid + pageEm grid",
            ),
            (
                "depth + (depth+1) `div` 2 + if leading then 2 else 0",
                "depth + depth `div` 2 + if leading then 2 else 0",
            ),
            (
                "depth + (depth+1) `div` 2 + if leading then 2 else 0",
                "depth + (depth+1) `div` 2 + if leading then 1 else 0",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified note overflow");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_table_checks_use_the_first_invalid_registration_and_zero_range() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-table-admission").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "tableWidth t > pageMeasure grid ||",
                "tableWidth t >= pageMeasure grid ||",
            ),
            (
                "Set.member (tableTarget t) titles ||",
                "not (Set.member (tableTarget t) titles) ||",
            ),
            (
                "any (> columnDepth grid) (tableRows t)",
                "all (> columnDepth grid) (tableRows t)",
            ),
            (
                "tableCaption t + tableHeader t + sum (take 1 (tableRows t))",
                "tableCaption t + tableCaption t + sum (take 1 (tableRows t))",
            ),
            (
                "sum (take 1 (tableRows t)) > columnDepth grid",
                "sum (take 2 (tableRows t)) > columnDepth grid",
            ),
            (
                "t:_ -> refused (tableId t) \"layout.table-does-not-fit\" (Range 0 0)",
                "t:_ -> refused (tableId t) \"layout.table-does-not-fit\" (Range 0 1)",
            ),
            (
                "t:_ -> refused (tableId t) \"layout.table-does-not-fit\"",
                "t:_ -> refused (tableTarget t) \"layout.table-does-not-fit\"",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified table admission");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_page_failure_keeps_the_search_inputs_and_the_reached_block() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-reached-block").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "Left (_,Just key) -> refused key \"layout.table-does-not-fit\" (Range 0 0)",
                "Left (_,Just key) -> refused key \"layout.table-does-not-fit\" (Range 0 1)",
            ),
            (
                "Left (index,Nothing) -> case drop index paragraphs of",
                "Left (index,Nothing) -> case drop (index+1) paragraphs of",
            ),
            (
                "isJust (asTitle title) then \"layout.heading-does-not-fit\"",
                "not (isJust (asTitle title)) then \"layout.heading-does-not-fit\"",
            ),
            (
                "(key,title,req):_ -> refused key",
                "(key,title,req):_ -> refused (reverse key)",
            ),
            (
                "(Range 0 (Spacing.sourceEnd req))\n          [] -> Left \"missing paragraph\"",
                "(Range 1 (Spacing.sourceEnd req))\n          [] -> Left \"missing paragraph\"",
            ),
            (
                "let search = pageSearch grid paragraphs figures registrations tables",
                "let search = pageSearch grid (reverse paragraphs) figures registrations tables",
            ),
            (
                "zip [0::Int ..] (zip paragraphs groups), shortFinal req cuts",
                "zip [1::Int ..] (zip paragraphs groups), shortFinal req cuts",
            ),
            (
                "(zip paragraphs groups), shortFinal req cuts",
                "(zip (reverse paragraphs) groups), shortFinal req cuts",
            ),
            (
                "(zip paragraphs groups), shortFinal req cuts",
                "(zip paragraphs groups), not (shortFinal req cuts)",
            ),
            ("bought <- search short", "bought <- search Set.empty"),
            (
                "Set.null (violations bought) then bought else natural",
                "Set.null (violations bought) then natural else bought",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified page search refusal");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_page_edges_check_the_next_body_before_visiting_any_line() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-heading-pair").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "sharesLine (asTitle title) && not paired = []",
                "sharesLine (asTitle title) && paired = []",
            ),
            (
                "paired = case Map.lookup (index+1) sources of",
                "paired = case Map.lookup (index+2) sources of",
            ),
            (
                "Just (body,BodyText,_,_,_,_,_) -> Spacing.sourceEnd body > 0",
                "Just (body,BodyText,_,_,_,_,_) -> Spacing.sourceEnd body >= 0",
            ),
            (
                "Just (body,BodyText,_,_,_,_,_) -> Spacing.sourceEnd body > 0",
                "Just (body,_,_,_,_,_,_) -> Spacing.sourceEnd body > 0",
            ),
            (
                "sharesLine (Just (Shared _)) = True",
                "sharesLine (Just (Shared _)) = False",
            ),
            (
                "retain (tailQueue,paths,failures) edges",
                "retain (tailQueue,paths,failures) (reverse edges)",
            ),
            (
                "sources = Map.fromList (zip [0..] (map prepare paragraphs))",
                "sources = Map.fromList (zip [1..] (map prepare paragraphs))",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified heading pairing");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_table_failures_use_the_last_position_and_local_rank() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-failed-table-choice").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            ("max failures (Just failure)", "min failures (Just failure)"),
            (
                "source == lastSource -> Just key",
                "source /= lastSource -> Just key",
            ),
            (
                "(tableTarget t,[t]) | t <- reverse tables",
                "(tableTarget t,[t]) | t <- tables",
            ),
            (
                "marked = [table | table <- tables, s <= tableByte table, tableByte table < e]",
                "marked = [table | table <- tables, s <= tableByte table, tableByte table <= e]",
            ),
            ("(zip [0..] marked)", "(zip [1..] marked)"),
            ("Left (order,tableId item)", "Left (order,tableTarget item)"),
            ("Left ((index,s),order,key)", "Left ((index,s),order+1,key)"),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified failed table selection");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_pagination_checks_illustrations_before_composing_blocks() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-illustration-refusals").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "sizeInline (plateSize pic) > pageMeasure grid",
                "sizeInline (plateSize pic) >= pageMeasure grid",
            ),
            (
                "sizeBlock (plateSize pic) > (columnLines grid - 1)*lineStep grid + pageEm grid",
                "sizeBlock (plateSize pic) > columnLines grid*lineStep grid + pageEm grid",
            ),
            (
                "wrapSpec pic) && Set.member (plateTarget pic) titles",
                "wrapSpec pic) && Set.member (plateId pic) titles",
            ),
            (
                "failed = case filter invalid figures of",
                "failed = case filter invalid (reverse figures) of",
            ),
            (
                "p:_ -> refused (plateId p) \"layout.illustration-does-not-fit\" (Range 0 0)",
                "p:_ -> refused (plateTarget p) \"layout.illustration-does-not-fit\" (Range 0 0)",
            ),
            (
                "in if any invalid figures then failed else validate paragraphs",
                "in if any invalid figures then validate paragraphs else failed",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified illustration refusal order");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    const LINE_SEARCH_CHANGES: &[(&str, &str)] = &[
        ("case reverse (keptLines kept) of", "case keptLines kept of"),
        (
            "length (slice atoms s e); [] -> 0",
            "length (slice atoms e s); [] -> 0",
        ),
        ("first <- search False", "first <- search True"),
        ("second <- search True", "second <- search False"),
        (
            "lastCount first < minimumClusters",
            "lastCount first <= minimumClusters",
        ),
        (
            "== length (keptLines first) && lastCount second >= minimumClusters",
            "== length (keptLines first) && lastCount second > minimumClusters",
        ),
        (
            "renderLines (keptLines chosen)",
            "renderLines (keptLines first)",
        ),
        (
            "positions = Map.insert end Mandatory",
            "positions = Map.insert end Allowed",
        ),
        (
            "candidateKind c == Mandatory || candidateTab c",
            "candidateKind c == Mandatory && candidateTab c",
        ),
        (
            "map makeCandidate (Map.toAscList positions)",
            "map makeCandidate (reverse (Map.toAscList positions))",
        ),
        (
            "candidates = choices req atoms",
            "candidates = tail (choices req atoms)",
        ),
        ("Map.lookup end (foldl visit", "Map.lookup 0 (foldl visit"),
        (
            "Map.singleton 0 (Kept 0 0 [])",
            "Map.singleton 1 (Kept 0 0 [])",
        ),
        ("drop 1 candidates", "drop 2 candidates"),
        ("null contenders = kept", "not (null contenders) = kept"),
        ("Map.insert e answer kept", "Map.insert 0 answer kept"),
        (
            "(s,prefix) <- Map.toAscList kept, s < e",
            "(s,prefix) <- Map.toAscList kept, s > e",
        ),
        (
            "candidateOffset m < e) candidates",
            "candidateOffset m <= e) candidates",
        ),
        ("s < candidateOffset m &&", "s <= candidateOffset m &&"),
        ("(v,r,s,_) -> (v,r,s)", "(v,r,s,_) -> (r,v,s)"),
        (
            "Kept totalV totalR (keptLines prefix ++ [(s,e)])",
            "Kept totalV totalR (keptLines prefix ++ [(e,s)])",
        ),
    ];

    const CORE_WORK_CHANGES: &[(&str, &str)] = &[
        (
            "| work > 8000000 = exhausted",
            "| work >= 8000000 = exhausted",
        ),
        ("work + work > 8000000", "work + work >= 8000000"),
        (
            "\\limit -> lastCount first < limit",
            "\\limit -> lastCount first <= limit",
        ),
        (
            "paragraphSearchWork req atoms (map candidateOffset candidates)",
            "paragraphSearchWork req atoms (map candidateOffset (drop 2 candidates))",
        ),
        (
            "slice atoms s e) s e False))",
            "slice atoms s e) s e True))",
        ),
        (
            "\"compose.transition-limit\" (Range 0 end)",
            "\"compose.transition-limit\" (Range end end)",
        ),
    ];

    const REGULAR_WORK_CHANGES: &[(&str, &str)] = &[
        (
            "regularUsed (foldl' (chargeRegular width (requestLineExtent req) declared permitted) regularStart atoms)",
            "0",
        ),
        ("SearchSlot 0 0 True 0", "SearchSlot 0 0 True 1"),
        (
            "slotReachable slot && next < bound",
            "slotReachable slot && next <= bound",
        ),
        ("(1,next)", "(0,next)"),
        ("1 + fst later", "0 + fst later"),
        ("before - slotWidth slot - available", "before - available"),
        ("width (slotOffset slot) end", "width end (slotOffset slot)"),
        ("slotCost slot + overrun", "overrun"),
        ("min best total else best", "max best total else best"),
        ("if next == 0 then 0 else snd later", "snd later + 1"),
        (
            "RegularWork used 0 through through",
            "RegularWork used 0 through base",
        ),
        (
            "admitted || Map.member end stated",
            "admitted && Map.member end stated",
        ),
        (
            "atomClass atom == 14 && previousTerminator prior",
            "atomClass atom == 14",
        ),
        ("isWordSpace atom || carried", "isWordSpace atom && carried"),
        ("before + own", "own"),
        (
            "foldr (inspectSlot width available end before",
            "foldr (inspectSlot width available end through",
        ),
        ("before - base <= available", "before - base >= available"),
        ("regularUsed prior + charge", "regularUsed prior + raw"),
        (
            "SearchSlot end through admitted",
            "SearchSlot end before admitted",
        ),
        ("if candidate then slot :", "if admitted then slot :"),
    ];

    const CLUSTER_WORK_CHANGES: &[(&str, &str)] = &[
        ("SearchWork used 0 1 0 0 0", "SearchWork used 1 1 0 0 0"),
        (
            "if forced then startPartition used",
            "if forced then startPartition 0",
        ),
        ("if admitted || declared", "if admitted && declared"),
        (
            "spanTotal work + activeStarts work",
            "spanTotal work + rawStarts work",
        ),
        (
            "if tab then activeStarts work",
            "if tab then rawStarts work",
        ),
        ("if tab then spans", "if tab then spanTotal work"),
        ("tabSpanTotal work + tagged", "tabSpanTotal work + 1"),
        (
            "activeStarts work * constructs",
            "activeStarts work + constructs",
        ),
        (
            "if admitted then workUsed work + charge",
            "if declared then workUsed work + charge",
        ),
        ("any (lineTabAtom req) atoms", "all (lineTabAtom req) atoms"),
        ("toInteger (length structures)", "toInteger (length ends)"),
        (
            "Map.lookup offset declared == Just Mandatory",
            "Map.lookup offset declared == Just Allowed",
        ),
        (
            "not (any (internal offset) structures)",
            "any (internal offset) structures",
        ),
        (
            "internal offset (Furiwake r _ _) = inside offset r",
            "internal offset (Furiwake r _ _) = not (inside offset r)",
        ),
        (
            "foldl' visit (startPartition 0) atoms",
            "foldl' visit (startPartition 0) (reverse atoms)",
        ),
    ];

    const FORMULA_GAP_CHANGES: &[(&str, &str)] = &[
        (
            "Just b <- next, mathBoundary a b =",
            "Just b <- next, not (mathBoundary a b) =",
        ),
        (
            "ca == 17 && cb `elem` [21,24,27]",
            "ca == 17 && cb `elem` [19,21,24,27]",
        ),
        (
            "cb == 17 && ca `elem` [21,24,27]",
            "cb == 17 && ca `elem` [21,27]",
        ),
        (
            "= parts ea 180\n      | cb == 17",
            "= parts eb 180\n      | cb == 17",
        ),
        ("| not displayFormula = 0", "| displayFormula = 0"),
    ];

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_paragraph_budget_counts_raw_starts_tabs_and_widow_passes() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-paragraph-budget").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let verify = |module: &str, changes: &[(&str, &str)]| {
            let file = project.join(super::module_path(module));
            let source = fs::read_to_string(&file).expect("input");
            for &(before, after) in changes {
                assert_eq!(source.matches(before).count(), 1, "{before}");
                write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
                let failure = extract("json").expect_err("unverified paragraph budget");
                assert!(
                    failure.to_string().contains("reader:"),
                    "{after}: {failure}"
                );
            }
            write::file(&file, source.as_bytes()).expect("restore input");
            assert_eq!(extract("json").expect("restored decoder"), original);
        };
        verify("Spacing", FORMULA_GAP_CHANGES);
        verify(
            "Normalize",
            &[
                (
                    "ca `elem` [1,28] || cb `elem` [2,6,7,29] = False",
                    "ca `elem` [1,28] || cb `elem` [2,6,7,29] = True",
                ),
                (
                    "ca `elem` [17,18] || cb `elem` [17,18] = True",
                    "ca `elem` [17,18] || cb `elem` [17,18] = False",
                ),
                (
                    "  | ca `elem` [1,28] || cb `elem` [2,6,7,29] = False\n  | ca `elem` [17,18] || cb `elem` [17,18] = True",
                    "  | ca `elem` [17,18] || cb `elem` [17,18] = True\n  | ca `elem` [1,28] || cb `elem` [2,6,7,29] = False",
                ),
                (
                    "ca = atomClass a\n    cb = atomClass b",
                    "ca = atomClass b\n    cb = atomClass b",
                ),
            ],
        );
        verify(
            "Core",
            &[
                ("breakLegal st a b", "breakLegal st b a"),
                (
                    "find ((==candidateOffset c) . rangeEnd",
                    "find ((==candidateOffset c) . rangeStart",
                ),
            ],
        );
        verify("Core", CORE_WORK_CHANGES);
        verify("Normalize", CLUSTER_WORK_CHANGES);
        verify("Normalize", REGULAR_WORK_CHANGES);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_line_search_reaches_the_end_from_adjacent_candidates() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-adjacent-endpoints").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Core"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let arithmetic = project.join(super::module_path("Arithmetic"));
        let rules = fs::read_to_string(&arithmetic).expect("arithmetic");
        let limit = "costBound = min 4611686018427387903";
        assert_eq!(rules.matches(limit).count(), 1);
        write::file(
            &arithmetic,
            rules
                .replace(limit, "costBound = min 4611686018427387902")
                .as_bytes(),
        )
        .expect("change cost limit");
        let limit_failure = extract("json").expect_err("unchecked search limit");
        assert!(
            limit_failure.to_string().contains("reader:"),
            "{limit_failure}"
        );
        write::file(&arithmetic, rules.as_bytes()).expect("restore arithmetic");
        for &(before, after) in LINE_SEARCH_CHANGES {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            let failure = extract("json").expect_err("unverified line search path");
            assert!(
                failure.to_string().contains("reader:"),
                "{after}: {failure}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_measurements_check_every_cluster_before_reading_options() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-measured-clusters").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("input");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "required \"advance\" nonNegative fields <*> optional \"size\"",
                "required \"advance\" positive fields <*> optional \"size\"",
            ),
            (
                "rangeStart result < rangeEnd result",
                "rangeStart result <= rangeEnd result",
            ),
            (
                "(\"digit-group-separator\", DigitGroupSeparator)",
                "(\"digit-group-separator\", DecimalPoint)",
            ),
            (
                "\"invalid size inline\" (required \"inline\" positive dimensions)",
                "\"invalid size inline\" (required \"block\" positive dimensions)",
            ),
            (
                "field \"invalid request clusters\" (validateCoverage measured)",
                "field \"invalid request frame\" (validateCoverage measured)",
            ),
            (
                "\"invalid line_extent\" (required \"line_extent\" positive fields)",
                "\"invalid line_extent\" (required \"line_extent\" nonNegative fields)",
            ),
            (
                "request <- requestValue False describe body",
                "request <- requestValue True describe body",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change input");
            assert!(
                extract("json")
                    .expect_err("unverified measured cluster fields")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore input");
        let secondary = project.join("engines/haskell/src/Spacing.hs");
        let auxiliary = fs::read_to_string(&secondary).expect("input");
        for (before, after) in [
            (
                "rangeEnd (clusterRange c)) 0 (shapedClusters (requestText req))",
                "rangeStart (clusterRange c)) 0 (shapedClusters (requestText req))",
            ),
            (
                "rangeEnd (clusterRange c)) 0 (shapedClusters (requestText req))",
                "rangeEnd (clusterRange c)) 1 (shapedClusters (requestText req))",
            ),
        ] {
            assert_eq!(auxiliary.matches(before).count(), 1, "{before}");
            write::file(&secondary, auxiliary.replace(before, after).as_bytes())
                .expect("change input");
            assert!(
                extract("json")
                    .expect_err("unverified measured cluster fields")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&secondary, auxiliary.as_bytes()).expect("restore input");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_documents_pass_the_selected_measure_through_the_block_readers() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-document-measure").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("document");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "slots <- required \"line_span\" positive block",
                "slots <- required \"line_span\" nonNegative block",
            ),
            (
                "indent <= 2) \"Invalid endnote indent.\"",
                "indent < 2) \"Invalid endnote indent.\"",
            ),
            ("readInlineTitle True input", "readInlineTitle False input"),
            (
                "(\"line_extent\", Number measure) : fields",
                "(\"line_extent\", Number 1) : fields",
            ),
            (
                "\"invalid block id\" (required \"id\" stringValue block)",
                "\"invalid block id\" (required \"kind\" stringValue block)",
            ),
            (
                "(lookup \"page\" document, lookup \"line_extent\" document)",
                "(lookup \"page\" document, lookup \"blocks\" document)",
            ),
            (
                "\"invalid line_extent\" (positive extent)",
                "\"unexpected width\" (positive extent)",
            ),
            (
                "required \"blocks\" (array Right) document",
                "required \"tables\" (array Right) document",
            ),
            (
                "traverse (measuredBlock explain mode measure) blocks",
                "traverse (measuredBlock explain mode 1) blocks",
            ),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes())
                .expect("change page reader");
            assert!(
                extract("json")
                    .expect_err("unverified document measure")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore page reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_page_geometry_tracks_the_two_axes_paragraph_limits_and_running_heads() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-page-geometry").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("page geometry");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = page_geometry_changes();
        for (before, after) in changes
            .into_iter()
            .chain(parallel_area_changes())
            .chain(running_head_changes())
        {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes())
                .expect("change page reader");
            assert!(
                extract("json")
                    .expect_err("unverified page geometry")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore page reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let direction = extract("page-direction").expect("axes");
        assert_eq!(direction, "page-direction\t0\n");
        let page_reader = crate::reader_proof::Reader::HaskellPage;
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

    fn recorded_grid_changes() -> [(&'static str, &'static str); 20] {
        [
            ("index < pageColumns page", "index <= pageColumns page"),
            ("index >= 0 && index <", "index > 0 && index <"),
            (
                "page (Object row) = case lookup \"column\" row",
                "page (Object row) = case lookup \"page\" row",
            ),
            ("within _ _ = False", "within _ _ = True"),
            ("index < pageColumns page", "index < columnLines page"),
            (
                "index < pageColumns page\n      _ -> False",
                "index < pageColumns page\n      _ -> True",
            ),
            (
                "(lookup \"page\" body, lookup \"writing_mode\" body)",
                "(lookup \"grid\" body, lookup \"writing_mode\" body)",
            ),
            (
                "(lookup \"page\" body, lookup \"writing_mode\" body)",
                "(lookup \"page\" body, lookup \"mode\" body)",
            ),
            (
                "(Nothing, _) -> grid == Null",
                "(Nothing, _) -> grid /= Null",
            ),
            (
                "(StringValue mode)) | mode `elem` [\"horizontal-tb\", \"vertical-rl\"]",
                "(StringValue mode)) | mode `elem` [\"horizontal-tb\"]",
            ),
            (
                "case pageGeometry body mode of",
                "case pageGeometry body \"horizontal-tb\" of",
            ),
            (
                "render grid == render actual",
                "render grid /= render actual",
            ),
            ("render grid == render actual", "render grid == render grid"),
            (
                "maybe True (\\p -> all (within p) rows)",
                "maybe False (\\p -> all (within p) rows)",
            ),
            ("all (within p) rows", "any (within p) rows"),
            ("Left _ -> validDimensions grid", "Left _ -> True"),
            ("\n      _ -> validDimensions grid", "\n      _ -> False"),
            (
                "validDimensions grid = grid == Null ||",
                "validDimensions grid = grid == Null &&",
            ),
            (
                "(name, isRight . positive) | name <- [\"width\"",
                "(name, isRight . nonNegative) | name <- [\"width\"",
            ),
            (
                "(name, isRight . positive) | name <- [\"width\",\"height\",\"line_extent\"]",
                "(name, isRight . positive) | name <- [\"width\",\"height\",\"extent\"]",
            ),
        ]
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_document_checks_use_the_requested_grid_and_exclusive_column_limit() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-grid").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("grid reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = recorded_grid_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let limit_reader = crate::reader_proof::Reader::HaskellColumn;
        let limit = extract("column-limit").expect("limit");
        assert_eq!(limit, "column-limit\t0\n");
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

    fn recorded_note_row_changes() -> [(&'static str, &'static str); 20] {
        [
            (
                "if first then ruleCheck rule else rule == Null",
                "if not first then ruleCheck rule else rule == Null",
            ),
            ("later == Null)", "later /= Null)"),
            (
                "end = isJust (lookup \"endnote\" row)",
                "end = isJust (lookup \"footnote\" row)",
            ),
            (
                "prior = if band then parallel else if end then ending else margin",
                "prior = if band then parallel else if end then margin else ending",
            ),
            ("here /= at) margin", "here == at) margin"),
            (
                "maybe True (isRight . positive) interlinear",
                "maybe True (isRight . nonNegative) interlinear",
            ),
            ("6 + fromEnum (isJust note)", "7 + fromEnum (isJust note)"),
            (
                "Set.notMember key ids && bodyOpen",
                "Set.member key ids && bodyOpen",
            ),
            (
                "(key,a) | Object cell <- clusters",
                "(key,0*a) | Object cell <- clusters",
            ),
            (
                "Set.insert key body,ids,margin,Nothing",
                "Set.insert key body,ids,margin,ending",
            ),
            (
                "first = maybe True (\\(_,_,_,here,_,_) -> here /= at) prior",
                "first = maybe True (\\(_,_,_,here,_,_) -> here == at) prior",
            ),
            (
                "bodyOpen && isJust measure",
                "bodyOpen && not (isJust measure)",
            ),
            ("wasSide == side", "wasSide /= side"),
            ("extent > 0 && x + extent", "extent >= 0 && x + extent"),
            ("x >= edge && x+width", "x > edge && x+width"),
            ("y + depth <= top", "y + depth < top"),
            ("old == key ->", "old /= key ->"),
            (
                "after == (if first then at else Null)",
                "after == (if first then here else Null)",
            ),
            ("Set.member link marks", "Set.notMember link marks"),
            (
                "if end || band then margin else piece",
                "if end || band then piece else margin",
            ),
        ]
    }

    fn parallel_link_changes() -> [(&'static str, &'static str); 6] {
        [
            ("leaf `mod` 2 == 0", "leaf `mod` 2 == 1"),
            ("(leaf + 1,link) pending", "(leaf + 2,link) pending"),
            ("Set.difference pending", "Set.union pending"),
            (
                "closedPart parallel && Set.null pending",
                "closedPart parallel || Set.null pending",
            ),
            (
                "if band then piece else parallel",
                "if band then parallel else piece",
            ),
            ("(leaf,source)) starts", "(leaf + 1,source)) starts"),
        ]
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn renamed_note_rows_keep_their_marks_links_and_first_separator() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-note-row").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("note row reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = recorded_note_row_changes();
        for (before, after) in changes.into_iter().chain(parallel_link_changes()) {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let separator_reader = crate::reader_proof::Reader::HaskellSeparator;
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
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn the_renamed_document_refusal_preserves_each_code_and_offset_test() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-refusal").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("refusal reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = recorded_refusal_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let heading_reader = crate::reader_proof::Reader::HaskellHeading;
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
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn the_renamed_paragraph_checks_the_recorded_lines_and_refusals() {
        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-paragraph").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = |mode| super::checked(project, "./frontend", &[libdir.trim(), "load", mode]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("paragraph reader");
        let original = extract("json").expect("production decoder");
        assert_eq!(original, "json\t127\t1\t2\n");
        let changes = recorded_paragraph_changes();
        for (before, after) in changes {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change predicate");
            assert!(
                extract("json")
                    .expect_err("unverified recorded predicate")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        write::file(&file, source.as_bytes()).expect("restore reader");
        assert_eq!(extract("json").expect("restored decoder"), original);
        let width_reader = crate::reader_proof::Reader::HaskellLine;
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

    fn json_traversal_changes() -> [(&'static str, &'static str); 9] {
        [
            (
                "length fields == Set.size (Set.fromList (map fst fields))",
                "length fields >= Set.size (Set.fromList (map fst fields))",
            ),
            (
                "Set.fromList (map fst fields)",
                "Set.fromList (map (const \"\") fields)",
            ),
            ("all (uniqueKeys . snd) fields", "all (const True) fields"),
            ("all uniqueKeys items", "any uniqueKeys items"),
            ("uniqueKeys _ = True", "uniqueKeys _ = False"),
            (
                "all (integerValues . snd) fields",
                "all (const True) fields",
            ),
            ("all integerValues items", "any integerValues items"),
            (
                "integerValues (OtherNumber _) = False",
                "integerValues (OtherNumber _) = True",
            ),
            ("integerValues _ = True", "integerValues _ = False"),
        ]
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private protocol snapshot"]
    fn the_renamed_envelope_checks_the_complete_json_before_its_fields() {
        use crate::reader_proof::{Outcome, Reader};

        let root = shared::workspace_root().expect("workspace");
        let scratch = write::Scratch::empty("haskell-json").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = || super::checked(project, "./frontend", &[libdir.trim(), "load", "json"]);
        let file = project.join(super::module_path("Protocol"));
        let source = fs::read_to_string(&file).expect("message handler");
        let reader = Reader::HaskellJson;
        let original = extract().expect("JSON guards in the executable");
        reader
            .check(project, &original, Outcome::Accepted)
            .expect("prove JSON checks");
        assert_eq!(original, "json\t127\t1\t2\n");
        for (before, after) in [
            (
                "decodeEnvelope line input\n  if version",
                "decodeEnvelope 1 input\n  if version",
            ),
            ("json 127 <* spaces <* eof", "json 127 <* spaces"),
            ("spaces <* eof) input", "spaces <* eof) \"{}\""),
            (
                "[(result, \"\")] -> Right result",
                "[(result, \"\")] -> Right (head [result])",
            ),
            ("Left (failure \"invalid JSON\")", "Left \"invalid JSON\""),
            ("ensure (uniqueKeys value)", "ensure (uniqueKeys Null)"),
            (
                "ensure (integerValues value)",
                "ensure (integerValues Null)",
            ),
            (
                "(failure \"expected a protocol integer\")",
                "(failure \"expected a number\")",
            ),
            ("envelope <- case value of", "envelope <- case Null of"),
            (
                "unless condition (Left message)",
                "unless (not condition) (Left message)",
            ),
        ]
        .into_iter()
        .chain(json_traversal_changes())
        {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes())
                .expect("change parse path");
            assert!(
                extract()
                    .expect_err("unsupported guard")
                    .to_string()
                    .contains("reader:"),
                "{after}"
            );
        }
        let keys = "ensure (uniqueKeys value) (failure \"object key appears more than once\")";
        let numbers = "ensure (integerValues value) (failure \"expected a protocol integer\")";
        let both = format!("{keys}\n  {numbers}");
        let swapped = format!("{numbers}\n  {keys}");
        for (before, after, expected) in [
            ("json 127 <*", "json 126 <*", "json\t126\t1\t2\n"),
            (both.as_str(), swapped.as_str(), "json\t127\t2\t1\n"),
        ] {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&file, source.replace(before, after).as_bytes()).expect("change decision");
            let altered = extract().expect("changed JSON checks");
            reader
                .check(project, &altered, Outcome::Counterexample)
                .expect("changed JSON order");
            assert_eq!(altered, expected);
        }
        write::file(&file, source.as_bytes()).expect("restore");
        let restored = extract().expect("restored checks");
        reader
            .check(project, &restored, Outcome::Accepted)
            .expect("prove restored JSON checks");
        assert_eq!(restored, original);
    }

    type ChunkChange = (&'static str, &'static str, Option<&'static str>);

    fn chunk_changes() -> [ChunkChange; 14] {
        [
            (
                " + 1048576 < 268435456",
                " + 1048576 <= 268435456",
                Some("chunks\t16384\t10\t1048576\t268435456\t<=\n"),
            ),
            (
                "break (== 10)",
                "break (== 13)",
                Some("chunks\t16384\t13\t1048576\t268435456\t<\n"),
            ),
            ("gather 0 []", "gather 1 []", None),
            ("size == 0", "size > 0", None),
            ("total + size,", "total,", None),
            ("gather size pieces more", "gather size pieces buffer", None),
            ("Bytes.length part", "Bytes.length end", None),
            (
                "if Bytes.null end then 0 else 1",
                "if Bytes.null end then 1 else 0",
                None,
            ),
            ("count > 1048576", "count >= 1048576", None),
            ("used > 268435456", "used >= 268435456", None),
            ("Bytes.drop 1 end", "Bytes.drop 2 end", None),
            ("reverse (part : pieces)", "part : pieces", None),
            (
                "loop following consumed left suffix",
                "loop following consumed left bytes",
                None,
            ),
            ("ExitFailure 2", "ExitFailure 1", None),
        ]
    }

    #[test]
    #[ignore = "uses the pinned GHC frontend on a private executable snapshot"]
    fn the_renamed_chunk_reader_preserves_limits_delimiters_and_unused_input() {
        use crate::reader_proof::{Outcome, Reader};

        let root = shared::workspace_root().expect("workspace root");
        let scratch = write::Scratch::empty("haskell-chunk-reader").expect("fixture");
        let project = scratch.path();
        super::snapshot(&root, project).expect("production sources");
        super::prepare(project).expect("compiler and Lean");
        let libdir = super::checked(project, "ghc", &["--print-libdir"]).expect("GHC library");
        let extract = || super::checked(project, "./frontend", &[libdir.trim(), "load", "framing"]);
        let main = project.join(super::module_path("Main"));
        let source = fs::read_to_string(&main).expect("entry point");
        let native = extract().expect("resolved chunk loop");
        assert_eq!(native, "chunks\t16384\t10\t1048576\t268435456\t<\n");
        let reader = Reader::HaskellChunks;
        reader
            .check(project, &native, Outcome::Accepted)
            .expect("chunk proof");
        for (before, after, expected) in chunk_changes() {
            assert_eq!(source.matches(before).count(), 1, "{before}");
            write::file(&main, source.replace(before, after).as_bytes()).expect("reader change");
            match expected {
                Some(program) => {
                    let changed = extract().expect("changed chunk program");
                    assert_eq!(changed, program);
                    reader
                        .check(project, &changed, Outcome::Counterexample)
                        .expect("changed semantics");
                },
                None => assert!(
                    extract()
                        .expect_err("unverified loop")
                        .to_string()
                        .contains("reader:"),
                    "{after}"
                ),
            }
        }
        write::file(&main, source.as_bytes()).expect("restore");
        let restored = extract().expect("restored chunk reader");
        assert_eq!(restored, native);
        reader
            .check(project, &restored, Outcome::Accepted)
            .expect("restored proof");
    }

    #[test]
    fn proof_rejects_comments_before_the_cabal_version() {
        let root = shared::workspace_root().expect("workspace root");
        let scratch = write::Scratch::empty("haskell-cabal-header").expect("fixture");
        let recipe = fs::read(root.join("Justfile")).expect("actual recipe");
        let manifest = fs::read_to_string(root.join(CABAL_MANIFEST)).expect("actual manifest");
        write::file(&scratch.path().join("Justfile"), &recipe).expect("recipe fixture");
        write::file(
            &scratch.path().join(CABAL_MANIFEST),
            format!("-- license\n{manifest}").as_bytes(),
        )
        .expect("manifest fixture");
        let error = build_identity(scratch.path()).expect_err("Cabal requires the version first");
        assert_eq!(
            error.to_string(),
            "expected the Cabal version on the first line"
        );
    }

    #[test]
    fn changed_compiler_entrypoint_cannot_verify_the_old_source() {
        let root = shared::workspace_root().expect("workspace root");
        let scratch = write::Scratch::empty("haskell-proof-entrypoint").expect("fixture");
        let recipe = fs::read_to_string(root.join("Justfile")).expect("actual recipe");
        let manifest = fs::read(root.join(CABAL_MANIFEST)).expect("actual manifest");
        write::file(&scratch.path().join("Justfile"), recipe.as_bytes()).expect("recipe fixture");
        write::file(&scratch.path().join(CABAL_MANIFEST), &manifest).expect("manifest fixture");
        build_identity(scratch.path()).expect("actual production entrypoint");
        write::file(
            &scratch.path().join("Justfile"),
            recipe
                .replace(
                    "engines/haskell/app/Main.hs",
                    "engines/haskell/app/Other.hs",
                )
                .as_bytes(),
        )
        .expect("changed entrypoint");
        let error = build_identity(scratch.path()).expect_err("unverified entrypoint must fail");
        assert_eq!(
            error.to_string(),
            "production Haskell compiler entrypoint or flags differ"
        );
    }
}
