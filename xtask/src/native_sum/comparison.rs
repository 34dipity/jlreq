// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Typed translation of the scalar comparison in `WeightedLevel::holds_ceiling`.

use super::translation::{self as source, TranslationError};

const PARAMETERS: &[(&str, &str)] = &[("self", "Self"), ("weight", "i32"), ("capacity", "i64")];

#[derive(Debug, PartialEq, Eq)]
enum Scalar64 {
    Capacity,
}

#[derive(Debug, PartialEq, Eq)]
enum Atom32 {
    Weight,
    Literal(i32),
}

impl Atom32 {
    fn lean_expression(&self) -> String {
        match self {
            Self::Weight => String::from(".weight"),
            Self::Literal(value) => format!(".literalI32 ({value})"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Scalar32 {
    Atom(Atom32),
    Maximum(Atom32, Atom32),
}

impl Scalar32 {
    fn lean_expression(&self) -> String {
        match self {
            Self::Atom(value) => value.lean_expression(),
            Self::Maximum(left, right) => format!(
                ".max32 ({}) ({})",
                left.lean_expression(),
                right.lean_expression()
            ),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Scalar128 {
    Widen64(Scalar64),
    Widen32(Scalar32),
    Numerator,
    Denominator,
}

impl Scalar128 {
    fn lean_expression(&self) -> String {
        match self {
            Self::Widen64(Scalar64::Capacity) => String::from(".widen64 .capacity"),
            Self::Widen32(value) => format!(".widen32 ({})", value.lean_expression()),
            Self::Numerator => String::from(".numerator"),
            Self::Denominator => String::from(".denominator"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct SaturatingProduct {
    left: Scalar128,
    right: Scalar128,
}

impl SaturatingProduct {
    fn lean_expression(&self) -> String {
        format!(
            ".satMul ({}) ({})",
            self.left.lean_expression(),
            self.right.lean_expression()
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Operator {
    LessEqual,
    Less,
}

impl Operator {
    const fn lean_constructor(&self) -> &'static str {
        match self {
            Self::LessEqual => ".lessEqual",
            Self::Less => ".less",
        }
    }
}

/// A comparison derived from the supported native level expression.
#[derive(Debug, PartialEq, Eq)]
pub struct Comparison {
    operator: Operator,
    left: SaturatingProduct,
    right: SaturatingProduct,
}

impl Comparison {
    /// Render the typed Boolean expression consumed by the native level proof.
    #[must_use]
    pub fn lean_expression(&self) -> String {
        format!(
            "{} ({}) ({})",
            self.operator.lean_constructor(),
            self.left.lean_expression(),
            self.right.lean_expression()
        )
    }
}

fn target_method(file: &syn::File) -> Result<&syn::ImplItemFn, TranslationError> {
    let implementation = source::target_implementation(file)?;
    let mut methods = implementation.items.iter().filter_map(|item| {
        let syn::ImplItem::Fn(method) = item else {
            return None;
        };
        (method.sig.ident == "holds_ceiling").then_some(method)
    });
    let method = methods.next().ok_or(TranslationError::Unsupported(
        "the ceiling method is missing",
    ))?;
    source::require(methods.next().is_none(), "the ceiling method is duplicated")?;
    check_signature(method)?;
    Ok(method)
}

fn check_signature(method: &syn::ImplItemFn) -> Result<(), TranslationError> {
    let signature = &method.sig;
    source::require(
        source::documentation_only(&method.attrs)
            && method.modifiers == syn::FnModifiers::default()
            && signature.constness.is_none()
            && signature.asyncness.is_none()
            && matches!(signature.safety, syn::Safety::Default)
            && signature.abi.is_none()
            && signature.variadic.is_none()
            && signature.generics.params.is_empty()
            && signature.generics.where_clause.is_none()
            && matches!(&signature.output, syn::ReturnType::Type(_, ty) if source::type_is(ty, "bool")),
        "unsupported ceiling method signature",
    )?;
    source::require(
        signature.inputs.len() == PARAMETERS.len(),
        "the ceiling parameter count changed",
    )?;
    for (argument, &(name, scalar)) in signature.inputs.iter().zip(PARAMETERS) {
        check_parameter(argument, name, scalar)?;
    }
    Ok(())
}

fn check_parameter(
    argument: &syn::FnArg,
    name: &str,
    scalar: &str,
) -> Result<(), TranslationError> {
    if name == "self" {
        let syn::FnArg::Receiver(receiver) = argument else {
            return Err(TranslationError::Unsupported(
                "the ceiling receiver is missing",
            ));
        };
        source::require(
            receiver.attrs.is_empty()
                && receiver.mutability.is_none()
                && matches!(receiver.kind, syn::ReceiverKind::Value),
            "unsupported ceiling receiver",
        )
    } else {
        let syn::FnArg::Typed(argument) = argument else {
            return Err(TranslationError::Unsupported(
                "an unexpected receiver replaces a ceiling parameter",
            ));
        };
        source::require(
            argument.attrs.is_empty()
                && source::binding(&argument.pat).is_some_and(|ident| ident == name)
                && source::type_is(&argument.ty, scalar),
            "the ceiling parameter binding or type changed",
        )
    }
}

fn atom32(expression: &syn::Expr) -> Result<Atom32, TranslationError> {
    if source::name_is(expression, "weight") {
        Ok(Atom32::Weight)
    } else {
        source::literal_i32(expression).map(Atom32::Literal)
    }
}

fn scalar32(expression: &syn::Expr) -> Result<Scalar32, TranslationError> {
    if matches!(expression, syn::Expr::MethodCall(_)) {
        let maximum = source::method_call(expression, "max", 1)?;
        let right = maximum.args.first().ok_or(TranslationError::Unsupported(
            "the maximum argument is missing",
        ))?;
        Ok(Scalar32::Maximum(
            atom32(&maximum.receiver)?,
            atom32(right)?,
        ))
    } else {
        atom32(expression).map(Scalar32::Atom)
    }
}

fn scalar128(expression: &syn::Expr) -> Result<Scalar128, TranslationError> {
    if let syn::Expr::Field(field) = expression {
        source::require(
            field.attrs.is_empty() && source::name_is(&field.base, "self"),
            "unsupported ceiling field receiver",
        )?;
        let syn::Member::Named(name) = &field.member else {
            return Err(TranslationError::Unsupported(
                "the ceiling field must be named",
            ));
        };
        if name == "numerator" {
            Ok(Scalar128::Numerator)
        } else if name == "denominator" {
            Ok(Scalar128::Denominator)
        } else {
            Err(TranslationError::Unsupported("unsupported ceiling field"))
        }
    } else {
        let argument = source::widening_argument(expression)?;
        if source::name_is(argument, "capacity") {
            Ok(Scalar128::Widen64(Scalar64::Capacity))
        } else {
            scalar32(argument).map(Scalar128::Widen32)
        }
    }
}

fn product(expression: &syn::Expr) -> Result<SaturatingProduct, TranslationError> {
    let call = source::method_call(expression, "saturating_mul", 1)?;
    let right = call.args.first().ok_or(TranslationError::Unsupported(
        "the multiplication argument is missing",
    ))?;
    Ok(SaturatingProduct {
        left: scalar128(&call.receiver)?,
        right: scalar128(right)?,
    })
}

fn comparison(expression: &syn::Expr) -> Result<Comparison, TranslationError> {
    let syn::Expr::Binary(binary) = expression else {
        return Err(TranslationError::Unsupported(
            "the ceiling expression is not a comparison",
        ));
    };
    source::require(
        binary.attrs.is_empty(),
        "comparison attributes are unsupported",
    )?;
    let operator = if matches!(binary.op, syn::BinOp::Le(_)) {
        Operator::LessEqual
    } else if matches!(binary.op, syn::BinOp::Lt(_)) {
        Operator::Less
    } else {
        return Err(TranslationError::Unsupported(
            "unsupported comparison operator",
        ));
    };
    Ok(Comparison {
        operator,
        left: product(&binary.left)?,
        right: product(&binary.right)?,
    })
}

/// Translate the production ceiling comparison.
///
/// # Errors
///
/// Rejects invalid Rust and source outside the checked comparison fragment.
pub fn translate(text: &str) -> Result<Comparison, TranslationError> {
    let file = crate::syntax::parse_file(text)
        .map_err(|error| TranslationError::Parse(format!("invalid Rust source: {error}")))?;
    source::check_module(&file)?;
    source::check_level_fields(&file)?;
    let method = target_method(&file)?;
    let [syn::Stmt::Expr(expression, None)] = method.block.stmts.as_slice() else {
        return Err(TranslationError::Unsupported(
            "the ceiling body must be one tail expression",
        ));
    };
    comparison(expression)
}

#[cfg(test)]
mod tests {
    use super::translate;

    use super::super::production_level;
    const ORIGINAL: &str = "<= self.numerator.saturating_mul(i128::from(weight.max(1_i32)))";
    const INTENDED: &str = ".lessEqual (.satMul (.widen64 .capacity) (.denominator)) (.satMul (.numerator) (.widen32 (.max32 (.weight) (.literalI32 (1)))))";

    #[test]
    fn the_actual_comparison_preserves_each_typed_operand() {
        assert_eq!(
            translate(production_level())
                .expect("the production comparison is supported")
                .lean_expression(),
            INTENDED
        );
    }

    #[test]
    fn a_strict_comparison_is_a_distinct_supported_meaning() {
        let source = production_level().replacen(
            ORIGINAL,
            "< self.numerator.saturating_mul(i128::from(weight.max(1_i32)))",
            1,
        );
        assert_eq!(
            translate(&source)
                .expect("strict comparison is supported")
                .lean_expression(),
            INTENDED.replacen(".lessEqual", ".less", 1)
        );
        assert_ne!(translate(&source), translate(production_level()));
    }

    #[test]
    fn supported_operand_changes_are_preserved_in_the_ir() {
        let changed_bound = production_level().replacen(
            ORIGINAL,
            "<= self.numerator.saturating_mul(i128::from(weight.max(0_i32)))",
            1,
        );
        assert_eq!(
            translate(&changed_bound)
                .expect("the changed i32 literal is supported")
                .lean_expression(),
            INTENDED.replacen("(.literalI32 (1))", "(.literalI32 (0))", 1)
        );
        let changed_field = production_level().replacen(
            ORIGINAL,
            "<= self.denominator.saturating_mul(i128::from(weight.max(1_i32)))",
            1,
        );
        assert_eq!(
            translate(&changed_field)
                .expect("the changed i128 field is supported")
                .lean_expression(),
            INTENDED.replacen("(.satMul (.numerator)", "(.satMul (.denominator)", 1)
        );
    }

    #[test]
    fn unsupported_comparison_nodes_fail_closed() {
        for replacement in [
            "== self.numerator.saturating_mul(i128::from(weight.max(1_i32)))",
            "<= self.numerator.checked_mul(i128::from(weight.max(1_i32)))",
            "<= self.numerator.saturating_mul(i128::from(weight.min(1_i32)))",
            "<= self.numerator.saturating_mul(i128::from(weight.max(1_i64)))",
            "<= self.other.saturating_mul(i128::from(weight.max(1_i32)))",
            "<= self.numerator.saturating_mul(i128::from(capacities))",
        ] {
            assert!(
                translate(&production_level().replacen(ORIGINAL, replacement, 1)).is_err(),
                "{replacement}"
            );
        }
    }

    #[test]
    fn unsupported_comparison_contexts_fail_closed() {
        for (before, after) in [
            ("fn holds_ceiling(self,", "fn holds_ceiling(&self,"),
            (
                "fn holds_ceiling(self,",
                "#[cfg(any())] fn holds_ceiling(self,",
            ),
            ("fn holds_ceiling(self,", "fn holds_ceiling<i128>(self,"),
            (
                "weight: i32, capacity: i64) -> bool",
                "weight: i64, capacity: i64) -> bool",
            ),
            (
                "weight: i32, capacity: i64) -> bool",
                "weight: i32, capacity: i128) -> bool",
            ),
            (
                "weight: i32, capacity: i64) -> bool",
                "weight: i32, capacity: i64) -> i128",
            ),
            ("denominator: i128,", "denominator: i64,"),
            ("numerator: i128,", "#[cfg(any())] numerator: i128,"),
            (
                "i128::from(capacity).saturating_mul(self.denominator)",
                "let capacity = 0; i128::from(capacity).saturating_mul(self.denominator)",
            ),
            (
                "impl WeightedLevel {",
                "impl WeightedLevel { fn holds_ceiling() {}",
            ),
        ] {
            assert!(
                production_level().contains(before),
                "fixture contains {before}"
            );
            assert!(
                translate(&production_level().replacen(before, after, 1)).is_err(),
                "{after}"
            );
        }
        assert_eq!(
            translate(&format!("type bool = u8;\n{}", production_level()))
                .expect_err("a primitive Boolean alias is refused"),
            super::TranslationError::Unsupported("a declaration shadows a required name"),
        );
    }

    #[test]
    fn comparison_token_round_trips_preserve_meaning() {
        use quote::ToTokens as _;

        let tokens = crate::syntax::parse_file(production_level())
            .expect("the source parses")
            .to_token_stream()
            .to_string();
        assert_eq!(translate(&tokens), translate(production_level()));
    }
}
