// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Source-derived refinement of the allocator's initial sums and conditional level transition.

pub mod comparison;
pub mod step;
pub mod translation;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;

use crate::generate::sha256;
use crate::shared::Gate;
use crate::{process, shared, smt, write};

const ARITHMETIC: &str = "crates/jlreq-core/src/arith.rs";
const PRODUCTION: &str = "crates/jlreq-core/src/pipeline/adjustment.rs";
const SOURCES: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "mise.toml",
    "rust-toolchain.toml",
    "crates/jlreq-core/Cargo.toml",
    "crates/jlreq-core/src/lib.rs",
    "crates/jlreq-core/src/pipeline.rs",
    PRODUCTION,
    ARITHMETIC,
    "xtask/src/lean.rs",
    "xtask/src/lean/center.rs",
    "xtask/src/lean/expansion.rs",
    "xtask/src/native_sum.rs",
    "xtask/src/native_sum/translation.rs",
    "xtask/src/native_sum/comparison.rs",
    "xtask/src/native_sum/step.rs",
    "xtask/src/generate.rs",
    "xtask/src/shared.rs",
    "xtask/src/write.rs",
    "xtask/src/smt.rs",
    "xtask/src/syntax.rs",
    "xtask/src/process.rs",
    "xtask/src/lib.rs",
    "xtask/Cargo.toml",
    "proofs/lean/Jlreq/NativeSum.lean",
    "proofs/lean/Jlreq/NativeLevel.lean",
    "proofs/lean/Jlreq/NativeStep.lean",
    "proofs/lean/Jlreq/Distribute.lean",
    "proofs/lean/Jlreq/Remainder.lean",
    "proofs/lean/Jlreq/Contract/Int.lean",
    "proofs/lean/Audit.lean",
    "proofs/lean/Jlreq.lean",
    "proofs/lean/THEOREMS.toml",
    "proofs/lean/lean-toolchain",
    "proofs/lean/lakefile.toml",
];
const REMOVED: &[&str] = &["LEAN_PATH", "LEAN_SRC_PATH", "LEAN_OPTS", "ELAN_TOOLCHAIN"];
const THEOREMS: &[&str] = &[
    "Jlreq.NativeSum.held_exact",
    "Jlreq.NativeSum.zero_map_rejected",
    "Jlreq.NativeSum.denominator_exact",
    "Jlreq.NativeSum.denominator_bounds",
];
const LEVEL_THEOREMS: &[&str] = &["Jlreq.NativeLevel.holds_ceiling_exact"];
const LEVEL_WITNESSES: &[&str] = &[
    "Jlreq.NativeLevel.holds_ceiling_exact_witness",
    "Jlreq.NativeLevel.holds_ceiling_exact_upper_witness",
    "Jlreq.NativeLevel.holds_ceiling_exact_lower_witness",
];
const STEP_THEOREMS: &[&str] = &["Jlreq.NativeStep.step_exact_preserves"];
const STEP_WITNESSES: &[&str] = &[
    "Jlreq.NativeStep.step_exact_preserves_witness",
    "Jlreq.NativeStep.step_exact_preserves_full_witness",
    "Jlreq.NativeStep.step_exact_preserves_zero_witness",
];

pub(crate) const GATE: Gate = Gate {
    name: "native-sum",
    purpose: "the actual native initial sums are exact, and a weighted classification transition preserves its admitted native ranges and level invariant",
    reference: "docs/adr/0050-source-derived-native-sum-refinement.md",
    run,
};

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    if !arguments.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "native-sum takes no arguments",
        ));
    }
    let root = shared::workspace_root()?;
    let before = snapshot(&root)?;
    smt::core_source_identity(&root)?;
    for (path, child) in [
        ("crates/jlreq-core/src/lib.rs", "pipeline"),
        ("crates/jlreq-core/src/lib.rs", "arith"),
        ("crates/jlreq-core/src/pipeline.rs", "adjustment"),
    ] {
        smt::core_module_link(&fs::read_to_string(root.join(path))?, child)?;
    }
    crate::lean::expansion::check_caller(&fs::read_to_string(root.join(PRODUCTION))?)?;
    let arithmetic = fs::read_to_string(root.join(ARITHMETIC))?;
    let source = allocation_source(&arithmetic)?;
    let translated = translation::translate(source).map_err(io::Error::other)?;
    let weights = translation::translate_denominator(source).map_err(io::Error::other)?;
    let ceiling = comparison::translate(source).map_err(io::Error::other)?;
    let transition = step::translate(source).map_err(io::Error::other)?;
    compile_core(&root)?;
    let scratch = write::Scratch::empty("native-sum")?;
    let input = scratch.path().join("NativeSumRefinement.lean");
    let mut generated = generated_module(&translated.lean_expression());
    generated.push_str(&generated_weights_claim(&weights.lean_expression()));
    generated.push_str(&generated_comparison_claim(&ceiling.lean_expression()));
    generated.push_str(&generated_step_claim(&transition.lean_expression()));
    write::file(&input, generated.as_bytes())?;
    prove(&root, &input)?;
    if snapshot(&root)? != before {
        return Err(io::Error::other(
            "native-sum source changed during verification",
        ));
    }
    println!(
        "native-sum: actual initial sums and ceiling; native length <= 2^64-1; conditional transition with matching slices, nonnegative i64 capacities, signed i32 weights, nonnegative i64 target/numerator, nonnegative i128 denominator, and levelBelow; generated IR {}, {}, {}, {}; source sha256 {}",
        translated.lean_expression(),
        weights.lean_expression(),
        ceiling.lean_expression(),
        transition.lean_expression(),
        identity(&before)
    );
    Ok(Vec::new())
}

fn snapshot(root: &Path) -> io::Result<BTreeMap<&'static str, Vec<u8>>> {
    SOURCES
        .iter()
        .map(|path| fs::read(root.join(path)).map(|bytes| (*path, bytes)))
        .collect()
}

fn identity(sources: &BTreeMap<&str, Vec<u8>>) -> String {
    let mut ledger = String::new();
    for (path, bytes) in sources {
        ledger.push_str(path);
        ledger.push('\t');
        ledger.push_str(&sha256(bytes));
        ledger.push('\n');
    }
    sha256(ledger.as_bytes())
}

fn compile_core(root: &Path) -> io::Result<()> {
    let arguments = [
        "check",
        "--locked",
        "-p",
        "jlreq-core",
        "--lib",
        "--all-features",
    ]
    .map(OsStr::new);
    let output = process::cargo_without(root, &arguments, &["RUSTFLAGS", "RUSTC_WRAPPER"])?;
    if !output.succeeded() {
        return Err(io::Error::other(format!(
            "native-sum production compiler check failed: {}",
            output.stderr_text()?
        )));
    }
    Ok(())
}

fn prove(root: &Path, input: &Path) -> io::Result<()> {
    let directory = root.join("proofs/lean");
    build_model(&directory)?;
    audit_model(&directory)?;
    let arguments = [
        OsStr::new("env"),
        OsStr::new("lean"),
        OsStr::new("-DautoImplicit=false"),
        OsStr::new("-DrelaxedAutoImplicit=false"),
        OsStr::new("-Dlinter.missingDocs=true"),
        OsStr::new("-DwarningAsError=true"),
        input.as_os_str(),
    ];
    let output = process::verifier(&directory, OsStr::new("lake"), &arguments, REMOVED)?;
    if !output.succeeded() || !output.stderr.is_empty() {
        return Err(io::Error::other(format!(
            "native-sum generated theorem failed: {}\n{}",
            output.stdout_text()?,
            output.stderr_text()?
        )));
    }
    Ok(())
}

fn build_model(directory: &Path) -> io::Result<()> {
    let build = process::verifier(
        directory,
        OsStr::new("lake"),
        &[
            OsStr::new("build"),
            OsStr::new("Jlreq.NativeSum"),
            OsStr::new("Jlreq.NativeLevel"),
            OsStr::new("Jlreq.NativeStep"),
            OsStr::new("jlreq-audit"),
        ],
        REMOVED,
    )?;
    if !build.succeeded() {
        return Err(io::Error::other(format!(
            "native-sum model build failed: {}\n{}",
            build.stdout_text()?,
            build.stderr_text()?
        )));
    }
    Ok(())
}

fn audit_model(directory: &Path) -> io::Result<()> {
    for (module, theorems, witnesses) in [
        ("Jlreq.NativeSum", THEOREMS, &[][..]),
        ("Jlreq.NativeLevel", LEVEL_THEOREMS, LEVEL_WITNESSES),
        ("Jlreq.NativeStep", STEP_THEOREMS, STEP_WITNESSES),
    ] {
        let audit = process::verifier(
            directory,
            OsStr::new("lake"),
            &[
                OsStr::new("exe"),
                OsStr::new("jlreq-audit"),
                OsStr::new(module),
            ],
            REMOVED,
        )?;
        if !audit.succeeded() {
            return Err(io::Error::other(format!(
                "native-sum scoped model audit failed: {}\n{}",
                audit.stdout_text()?,
                audit.stderr_text()?
            )));
        }
        validate_audit(audit.stdout_text()?, theorems, witnesses)?;
    }
    Ok(())
}

fn validate_audit(output: &str, expected: &[&str], required_witnesses: &[&str]) -> io::Result<()> {
    let rows: Vec<_> = output
        .lines()
        .map(|line| {
            let fields: Vec<_> = line.split('\t').collect();
            match fields.as_slice() {
                [name, _, ty, witness]
                    if !name.is_empty()
                        && !ty.is_empty()
                        && !witness.split(',').any(str::is_empty) =>
                {
                    Ok((*name, *witness))
                },
                _ => Err(io::Error::other("invalid native-sum audit row")),
            }
        })
        .collect::<io::Result<_>>()?;
    let unique: BTreeSet<_> = rows.iter().map(|(name, _)| *name).collect();
    let witnesses: BTreeSet<_> = rows
        .iter()
        .flat_map(|(_, names)| names.split(','))
        .collect();
    if rows.len() != unique.len()
        || unique != expected.iter().copied().collect()
        || !required_witnesses
            .iter()
            .all(|name| witnesses.contains(name))
    {
        return Err(io::Error::other(
            "native-sum scoped model audit is incomplete",
        ));
    }
    Ok(())
}

fn generated_module(expression: &str) -> String {
    format!(
        "import Jlreq.NativeSum\nimport Jlreq.NativeLevel\nimport Jlreq.NativeStep\n\nnamespace Jlreq.NativeSumRefinement\n\nopen Jlreq.NativeSum\n\n/-- The typed expression generated from the current Rust initializer. -/\ndef generatedHeld : Expression := {expression}\n\n/-- The actual initializer retains every capacity and never overflows i128. -/\ntheorem actual_held_exact (capacities : List Int) (valid : admitted capacities) :\n    machine generatedHeld capacities = some capacities.sum ∧\n      mathematical generatedHeld capacities = capacities.sum ∧\n      intermediatesFit (values generatedHeld capacities) 0 := by\n  exact held_exact capacities valid\n\nend Jlreq.NativeSumRefinement\n"
    )
}

fn generated_weights_claim(expression: &str) -> String {
    format!(
        "\nnamespace Jlreq.NativeWeightRefinement\n\nopen Jlreq.NativeSum\n\n/-- The normalized weight expression generated from the current Rust initializer. -/\ndef generatedWeights : Expression := {expression}\n\n/-- The actual initial denominator sums normalized weights without overflow. -/\ntheorem actual_denominator_exact (weights : List Int) (valid : weightsAdmitted weights) :\n    machineWeights generatedWeights weights = some (normalizedWeights weights).sum ∧\n      mathematicalWeights generatedWeights weights = (normalizedWeights weights).sum ∧\n      intermediatesFit (weightValues generatedWeights weights) 0 := by\n  exact denominator_exact weights valid\n\n/-- The actual initial denominator has the native bounds and is zero only on empty input. -/\ntheorem actual_denominator_bounds (weights : List Int) (valid : weightsAdmitted weights) :\n    (weights.length : Int) ≤ mathematicalWeights generatedWeights weights ∧\n      mathematicalWeights generatedWeights weights ≤ (weights.length : Int) * 2147483647 ∧\n      mathematicalWeights generatedWeights weights < 2 ^ 95 ∧\n      (mathematicalWeights generatedWeights weights = 0 ↔ weights = []) := by\n  exact denominator_bounds weights valid\n\nend Jlreq.NativeWeightRefinement\n"
    )
}

fn generated_comparison_claim(expression: &str) -> String {
    format!(
        "\nnamespace Jlreq.NativeLevelRefinement\n\nopen Jlreq.NativeLevel\n\n/-- The typed comparison generated from the actual Rust ceiling helper. -/\ndef generatedCeiling : Boolean := {expression}\n\n/-- The actual helper agrees with the mathematical predicate on the admitted leaf domain. -/\ntheorem actual_holds_ceiling_exact (context : Context) (valid : admitted context) :\n    evaluate generatedCeiling context = expected context := by\n  exact holds_ceiling_exact context valid\n\nend Jlreq.NativeLevelRefinement\n"
    )
}

fn generated_step_claim(expression: &str) -> String {
    format!(
        "\nnamespace Jlreq.NativeStepRefinement\n\nopen Jlreq.NativeStep\n\n/-- The typed transition generated from the actual Rust fold and state constructor. -/\ndef generatedStep : Expression := {expression}\n\n/-- The actual transition agrees with the mathematical step and preserves its admitted state. -/\ntheorem actual_step_exact_preserves (context : Context) (valid : admitted context) :\n    evaluate generatedStep context = expected context ∧\n      admitted (next context (evaluate generatedStep context)) := by\n  exact step_exact_preserves context valid\n\nend Jlreq.NativeStepRefinement\n"
    )
}

fn allocation_source(source: &str) -> io::Result<&str> {
    let file = crate::syntax::parse_file(source).map_err(io::Error::other)?;
    let ordinary = |attrs: &[syn::Attribute]| attrs.iter().all(|a| a.path().is_ident("doc"));
    let mut declarations = file.items.iter().filter_map(|item| {
        let syn::Item::Mod(module) = item else {
            return None;
        };
        (module.ident == "allocation").then_some(module)
    });
    let (Some(module), None) = (declarations.next(), declarations.next()) else {
        return Err(io::Error::other("expected a unique allocation module"));
    };
    if !ordinary(&file.attrs) || !ordinary(&module.attrs) || module.unsafety.is_some() {
        return Err(io::Error::other("unsupported allocation module context"));
    }
    let (brace, _) = module
        .content
        .as_ref()
        .ok_or_else(|| io::Error::other("expected inline allocation arithmetic"))?;
    let range = brace.span.open().byte_range().end..brace.span.close().byte_range().start;
    source
        .get(range)
        .ok_or_else(|| io::Error::other("allocation module exceeds its source range"))
}

#[cfg(test)]
fn production_level() -> &'static str {
    allocation_source(include_str!("../../crates/jlreq-core/src/arith.rs"))
        .expect("one active arithmetic module")
}

#[cfg(test)]
mod allocation_tests {
    use super::{allocation_source, comparison, production_level, step, translation};

    #[test]
    fn the_arithmetic_module_supplies_all_four_expressions() {
        let level = production_level();
        translation::translate(level).expect("capacity sum");
        translation::translate_denominator(level).expect("weight sum");
        comparison::translate(level).expect("ceiling");
        step::translate(level).expect("settled level");
    }

    #[test]
    fn the_allocation_module_cannot_be_missing_rebound_or_conditional() {
        for source in [
            "mod spare {}",
            "mod allocation;",
            "mod allocation {} mod allocation {}",
            "#[cfg(any())] mod allocation {}",
            "#[path = \"spare.rs\"] mod allocation {}",
            "#![cfg(any())] mod allocation {}",
            "mod allocation { #![cfg(any())] }",
            "mod outer { mod allocation {} }",
        ] {
            assert!(allocation_source(source).is_err(), "{source}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        generated_comparison_claim, generated_module, generated_step_claim,
        generated_weights_claim, validate_audit,
    };

    #[test]
    fn the_step_claim_uses_the_actual_transition_in_both_conclusions() {
        let actual = "{ seed := (0, 0), whenFull := (.satAdd .full (.siteScalar (.widen64 .capacity)), .open) }";
        let altered = actual.replacen(".satAdd", ".satSub", 1);
        let claim = generated_step_claim(actual);
        assert!(claim.contains(actual));
        assert!(claim.contains("evaluate generatedStep context = expected context"));
        assert!(claim.contains("admitted (next context (evaluate generatedStep context))"));
        assert_ne!(claim, generated_step_claim(&altered));
        assert!(generated_step_claim(&altered).contains(&altered));
    }

    #[test]
    fn a_complete_scoped_audit_retains_every_required_witness() {
        validate_audit(
            "claim\tpropext\tTrue\tequality,upper,lower\n",
            &["claim"],
            &["equality", "upper", "lower"],
        )
        .expect("a complete audit is accepted");
    }

    #[test]
    fn malformed_or_incomplete_scoped_audits_fail_closed() {
        for output in [
            "",
            "claim\tpropext\tTrue\tequality\n",
            "claim\tpropext\tTrue\tequality,upper,lower\nclaim\tpropext\tTrue\tequality,upper,lower\n",
            "other\tpropext\tTrue\tequality,upper,lower\n",
            "claim\tpropext\t\tequality,upper,lower\n",
            "claim\tpropext\tTrue\t\n",
            "claim\tpropext\tTrue\tequality,upper,lower,\n",
            "claim\tpropext\tTrue\tequality,upper,lower\textra\n",
        ] {
            assert!(
                validate_audit(output, &["claim"], &["equality", "upper", "lower"]).is_err(),
                "{output}"
            );
        }
    }

    #[test]
    fn the_ceiling_claim_uses_the_actual_comparison_expression() {
        let actual = ".lessEqual (.satMul (.widen64 .capacity) (.denominator)) (.satMul (.numerator) (.widen32 (.max32 (.weight) (.literalI32 (1)))))";
        let altered = actual.replacen(".lessEqual", ".less", 1);
        let claim = generated_comparison_claim(actual);
        assert!(claim.contains(actual));
        assert!(claim.contains("evaluate generatedCeiling context = expected context"));
        assert!(claim.contains("valid : admitted context"));
        assert_ne!(claim, generated_comparison_claim(&altered));
        assert!(generated_comparison_claim(&altered).contains(&altered));
    }

    #[test]
    fn the_weight_claim_uses_the_actual_normalization_expression() {
        let actual = "⟨.weights, .widen32 (.maxI32 (.deref32 .weight) (.literalI32 (1)))⟩";
        let altered = "⟨.weights, .widen32 (.maxI32 (.deref32 .weight) (.literalI32 (0)))⟩";
        let claim = generated_weights_claim(actual);
        assert!(claim.contains(actual));
        assert!(claim.contains(
            "machineWeights generatedWeights weights = some (normalizedWeights weights).sum"
        ));
        assert_ne!(claim, generated_weights_claim(altered));
        assert!(generated_weights_claim(altered).contains(altered));
    }

    #[test]
    fn the_generated_claim_uses_the_actual_expression() {
        let actual = "⟨.capacities, .widen (.deref .capacity)⟩";
        let altered = "⟨.capacities, .widen (.literalI64 0)⟩";
        let claim = generated_module(actual);
        assert!(claim.contains(actual));
        assert!(claim.contains("machine generatedHeld capacities = some capacities.sum"));
        assert_ne!(claim, generated_module(altered));
        assert!(generated_module(altered).contains(altered));
    }
}
