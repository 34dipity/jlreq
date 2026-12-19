// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Typed translation of one weighted classification fold and its settled state.

use super::comparison::{self, Comparison};
use super::translation::{self as source, TranslationError};

const PAIR_ARITY: usize = 2;
const LOOP_INDEX: usize = 3;
const STATE_FIELDS: &[&str] = &["target", "numerator", "denominator"];

#[derive(Debug, PartialEq, Eq)]
struct Pair<T> {
    first: T,
    second: T,
}

#[derive(Debug, PartialEq, Eq)]
enum ZipInput {
    WeightsCapacities,
}

#[derive(Debug, PartialEq, Eq)]
enum Accumulator {
    Full,
    Open,
}

impl Accumulator {
    const fn lean_expression(&self) -> &'static str {
        match self {
            Self::Full => ".full",
            Self::Open => ".open",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Reference64 {
    Capacity,
}

#[derive(Debug, PartialEq, Eq)]
enum Reference32 {
    Weight,
}

#[derive(Debug, PartialEq, Eq)]
enum Scalar64 {
    Dereference(Reference64),
}

#[derive(Debug, PartialEq, Eq)]
enum Atom32 {
    Dereference(Reference32),
    Literal(i32),
}

impl Atom32 {
    fn lean_expression(&self) -> String {
        match self {
            Self::Dereference(Reference32::Weight) => String::from(".weight"),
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
enum Native128 {
    Widen64(Scalar64),
    Widen32(Scalar32),
}

impl Native128 {
    fn lean_expression(&self) -> String {
        match self {
            Self::Widen64(Scalar64::Dereference(Reference64::Capacity)) => {
                String::from(".widen64 .capacity")
            },
            Self::Widen32(value) => format!(".widen32 ({})", value.lean_expression()),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum FoldAtom {
    Accumulator(Accumulator),
    Literal(i128),
    Native(Native128),
}

impl FoldAtom {
    fn lean_expression(&self) -> String {
        match self {
            Self::Accumulator(value) => String::from(value.lean_expression()),
            Self::Literal(value) => format!(".literalI128 ({value})"),
            Self::Native(value) => format!(".siteScalar ({})", value.lean_expression()),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum SettleReference {
    Target,
    Accumulator(Accumulator),
}

impl SettleReference {
    const fn lean_expression(&self) -> &'static str {
        match self {
            Self::Target => ".target",
            Self::Accumulator(value) => value.lean_expression(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum SettleAtom {
    Reference(Box<SettleReference>),
    Literal(Box<i128>),
}

impl SettleAtom {
    fn lean_expression(&self) -> String {
        match self {
            Self::Reference(value) => String::from(value.lean_expression()),
            Self::Literal(value) => format!(".literalI128 ({value})"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ArithmeticOperator {
    Add,
    Subtract,
}

impl ArithmeticOperator {
    const fn lean_constructor(&self) -> &'static str {
        match self {
            Self::Add => ".satAdd",
            Self::Subtract => ".satSub",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Scalar<Atom> {
    Atom(Atom),
    Binary {
        operator: ArithmeticOperator,
        left: Atom,
        right: Atom,
    },
}

impl Scalar<FoldAtom> {
    fn lean_expression(&self) -> String {
        match self {
            Self::Atom(value) => value.lean_expression(),
            Self::Binary {
                operator,
                left,
                right,
            } => format!(
                "{} ({}) ({})",
                operator.lean_constructor(),
                left.lean_expression(),
                right.lean_expression()
            ),
        }
    }
}

impl Scalar<SettleAtom> {
    fn lean_expression(&self) -> String {
        match self {
            Self::Atom(value) => value.lean_expression(),
            Self::Binary {
                operator,
                left,
                right,
            } => format!(
                "{} ({}) ({})",
                operator.lean_constructor(),
                left.lean_expression(),
                right.lean_expression()
            ),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Fold {
    input: ZipInput,
    seed: Pair<i128>,
    when_full: Pair<Scalar<FoldAtom>>,
    when_open: Pair<Scalar<FoldAtom>>,
}

#[derive(Debug, PartialEq, Eq)]
struct Settled {
    target: Scalar<SettleAtom>,
    numerator: Scalar<SettleAtom>,
    denominator: Scalar<SettleAtom>,
}

/// A source-derived classification fold followed by construction of its next state.
#[derive(Debug, PartialEq, Eq)]
pub struct Step {
    condition: Comparison,
    fold: Fold,
    settled: Settled,
}

impl Step {
    /// Render the native step expression with its source-derived predicate.
    #[must_use]
    pub fn lean_expression(&self) -> String {
        let ZipInput::WeightsCapacities = self.fold.input;
        format!(
            "{{ seed := ({}, {}), condition := {}, whenFull := ({}, {}), whenOpen := ({}, {}), target := {}, numerator := {}, denominator := {} }}",
            self.fold.seed.first,
            self.fold.seed.second,
            self.condition.lean_expression(),
            self.fold.when_full.first.lean_expression(),
            self.fold.when_full.second.lean_expression(),
            self.fold.when_open.first.lean_expression(),
            self.fold.when_open.second.lean_expression(),
            self.settled.target.lean_expression(),
            self.settled.numerator.lean_expression(),
            self.settled.denominator.lean_expression()
        )
    }
}

struct Bindings<'a> {
    accumulators: Pair<&'a syn::Ident>,
    items: Pair<&'a syn::Ident>,
}

fn tuple_pattern(pattern: &syn::Pat) -> Result<Pair<&syn::Ident>, TranslationError> {
    let syn::Pat::Tuple(tuple) = pattern else {
        return Err(TranslationError::Unsupported(
            "a tuple binding was expected",
        ));
    };
    source::require(
        tuple.attrs.is_empty() && tuple.elems.len() == PAIR_ARITY,
        "unsupported tuple binding",
    )?;
    let mut elements = tuple.elems.iter();
    let first = elements
        .next()
        .and_then(source::binding)
        .ok_or(TranslationError::Unsupported(
            "the first tuple binding is unsupported",
        ))?;
    let second = elements
        .next()
        .and_then(source::binding)
        .ok_or(TranslationError::Unsupported(
            "the second tuple binding is unsupported",
        ))?;
    source::require(first != second, "tuple bindings must be distinct")?;
    Ok(Pair { first, second })
}

fn tuple_expression(expression: &syn::Expr) -> Result<Pair<&syn::Expr>, TranslationError> {
    let syn::Expr::Tuple(tuple) = expression else {
        return Err(TranslationError::Unsupported(
            "a tuple expression was expected",
        ));
    };
    source::require(
        tuple.attrs.is_empty() && tuple.elems.len() == PAIR_ARITY,
        "unsupported tuple expression",
    )?;
    let mut elements = tuple.elems.iter();
    let first = elements.next().ok_or(TranslationError::Unsupported(
        "the first tuple expression is missing",
    ))?;
    let second = elements.next().ok_or(TranslationError::Unsupported(
        "the second tuple expression is missing",
    ))?;
    Ok(Pair { first, second })
}

fn literal(expression: &syn::Expr, suffix: &str) -> Result<i128, TranslationError> {
    let syn::Expr::Lit(value) = expression else {
        return Err(TranslationError::Unsupported(
            "an integer literal was expected",
        ));
    };
    source::require(value.attrs.is_empty(), "literal attributes are unsupported")?;
    let syn::Lit::Int(integer) = &value.lit else {
        return Err(TranslationError::Unsupported(
            "an integer literal was expected",
        ));
    };
    source::require(
        integer.suffix() == suffix,
        "the integer literal type changed",
    )?;
    integer
        .base10_parse()
        .map_err(|error| TranslationError::Parse(format!("invalid i128 literal: {error}")))
}

const fn tail(block: &syn::Block) -> Result<&syn::Expr, TranslationError> {
    let [syn::Stmt::Expr(expression, None)] = block.stmts.as_slice() else {
        return Err(TranslationError::Unsupported(
            "a block must contain one tail expression",
        ));
    };
    Ok(expression)
}

fn block_expression(expression: &syn::Expr) -> Result<&syn::Expr, TranslationError> {
    let syn::Expr::Block(block) = expression else {
        return Err(TranslationError::Unsupported(
            "a block expression was expected",
        ));
    };
    source::require(
        block.attrs.is_empty() && block.label.is_none(),
        "unsupported block expression",
    )?;
    tail(&block.block)
}

fn initial_loop(method: &syn::ImplItemFn) -> Result<&syn::ExprForLoop, TranslationError> {
    let Some(syn::Stmt::Expr(syn::Expr::ForLoop(iteration), None)) =
        method.block.stmts.get(LOOP_INDEX)
    else {
        return Err(TranslationError::Unsupported(
            "the allocator loop is not after its initial bindings",
        ));
    };
    source::require(
        iteration.attrs.is_empty()
            && iteration.label.is_none()
            && matches!(iteration.pat.as_ref(), syn::Pat::Wild(pattern) if pattern.attrs.is_empty()),
        "unsupported allocator loop binding",
    )?;
    let syn::Expr::Range(range) = iteration.expr.as_ref() else {
        return Err(TranslationError::Unsupported(
            "the allocator loop range is missing",
        ));
    };
    source::require(
        range.attrs.is_empty() && matches!(range.limits, syn::RangeLimits::Closed(_)),
        "unsupported allocator loop range",
    )?;
    let start = range
        .start
        .as_ref()
        .ok_or(TranslationError::Unsupported("the loop start is missing"))?;
    source::require(literal(start, "")? == 0, "the loop must start at zero")?;
    let end = range
        .end
        .as_ref()
        .ok_or(TranslationError::Unsupported("the loop end is missing"))?;
    let length = source::method_call(end, "len", 0)?;
    source::require(
        source::name_is(&length.receiver, "weights"),
        "the loop must use the weights length",
    )?;
    Ok(iteration)
}

fn local(statement: &syn::Stmt) -> Result<(&syn::Pat, &syn::Expr), TranslationError> {
    let syn::Stmt::Local(local) = statement else {
        return Err(TranslationError::Unsupported(
            "an iteration local is missing",
        ));
    };
    source::require(local.attrs.is_empty(), "local attributes are unsupported")?;
    let initializer = local.init.as_ref().ok_or(TranslationError::Unsupported(
        "an iteration initializer is missing",
    ))?;
    source::require(
        initializer.diverge.is_none(),
        "diverging iteration initializers are unsupported",
    )?;
    Ok((&local.pat, &initializer.expr))
}

fn fold_closure(expression: &syn::Expr) -> Result<(Bindings<'_>, &syn::ExprIf), TranslationError> {
    let syn::Expr::Closure(closure) = expression else {
        return Err(TranslationError::Unsupported("the fold closure is missing"));
    };
    source::require(
        closure.attrs.is_empty()
            && closure.lifetimes.is_none()
            && closure.constness.is_none()
            && closure.modifiers == syn::ClosureModifiers::default()
            && closure.asyncness.is_none()
            && closure.capture.is_none()
            && closure.inputs.len() == PAIR_ARITY
            && matches!(closure.output, syn::ReturnType::Default),
        "unsupported fold closure",
    )?;
    let mut inputs = closure.inputs.iter();
    let accumulators = tuple_pattern(inputs.next().ok_or(TranslationError::Unsupported(
        "the accumulator bindings are missing",
    ))?)?;
    let items = tuple_pattern(inputs.next().ok_or(TranslationError::Unsupported(
        "the item bindings are missing",
    ))?)?;
    for name in [accumulators.first, accumulators.second] {
        source::require(
            name != items.first && name != items.second,
            "fold closure bindings must be distinct",
        )?;
    }
    for name in [
        accumulators.first,
        accumulators.second,
        items.first,
        items.second,
    ] {
        source::require(name != "level", "the closure shadows its captured level")?;
    }
    let syn::Expr::If(branch) = block_expression(&closure.body)? else {
        return Err(TranslationError::Unsupported(
            "the fold must contain its classification branch",
        ));
    };
    source::require(
        branch.attrs.is_empty(),
        "classification attributes are unsupported",
    )?;
    Ok((
        Bindings {
            accumulators,
            items,
        },
        branch,
    ))
}

fn dereferences(expression: &syn::Expr, binding: &syn::Ident) -> bool {
    matches!(expression, syn::Expr::Unary(unary) if unary.attrs.is_empty()
        && matches!(unary.op, syn::UnOp::Deref(_)) && source::name_is(&unary.expr, &binding.to_string()))
}

fn classify(expression: &syn::Expr, bindings: &Bindings<'_>) -> Result<(), TranslationError> {
    let call = source::method_call(expression, "holds_ceiling", PAIR_ARITY)?;
    source::require(
        source::name_is(&call.receiver, "level"),
        "classification must use the captured level",
    )?;
    let mut arguments = call.args.iter();
    source::require(
        arguments
            .next()
            .is_some_and(|argument| dereferences(argument, bindings.items.first))
            && arguments
                .next()
                .is_some_and(|argument| dereferences(argument, bindings.items.second)),
        "classification arguments must preserve the typed zip roles",
    )
}

fn accumulator(expression: &syn::Expr, bindings: &Pair<&syn::Ident>) -> Option<Accumulator> {
    if source::name_is(expression, &bindings.first.to_string()) {
        Some(Accumulator::Full)
    } else if source::name_is(expression, &bindings.second.to_string()) {
        Some(Accumulator::Open)
    } else {
        None
    }
}

fn weight_atom(expression: &syn::Expr, name: &syn::Ident) -> Result<Atom32, TranslationError> {
    let inner = if let syn::Expr::Paren(group) = expression {
        source::require(
            group.attrs.is_empty(),
            "parenthesis attributes are unsupported",
        )?;
        group.expr.as_ref()
    } else {
        expression
    };
    if dereferences(inner, name) {
        Ok(Atom32::Dereference(Reference32::Weight))
    } else {
        source::literal_i32(inner).map(Atom32::Literal)
    }
}

fn weight(expression: &syn::Expr, name: &syn::Ident) -> Result<Scalar32, TranslationError> {
    if matches!(expression, syn::Expr::MethodCall(_)) {
        let call = source::method_call(expression, "max", 1)?;
        let right = call.args.first().ok_or(TranslationError::Unsupported(
            "the normalization argument is missing",
        ))?;
        Ok(Scalar32::Maximum(
            weight_atom(&call.receiver, name)?,
            weight_atom(right, name)?,
        ))
    } else {
        weight_atom(expression, name).map(Scalar32::Atom)
    }
}

fn native(expression: &syn::Expr, bindings: &Bindings<'_>) -> Result<Native128, TranslationError> {
    let argument = source::widening_argument(expression)?;
    if dereferences(argument, bindings.items.second) {
        Ok(Native128::Widen64(Scalar64::Dereference(
            Reference64::Capacity,
        )))
    } else {
        weight(argument, bindings.items.first).map(Native128::Widen32)
    }
}

fn fold_atom(
    expression: &syn::Expr,
    bindings: &Bindings<'_>,
) -> Result<FoldAtom, TranslationError> {
    if let Some(value) = accumulator(expression, &bindings.accumulators) {
        Ok(FoldAtom::Accumulator(value))
    } else if matches!(expression, syn::Expr::Lit(_)) {
        literal(expression, "i128").map(FoldAtom::Literal)
    } else {
        native(expression, bindings).map(FoldAtom::Native)
    }
}

fn saturating(
    expression: &syn::Expr,
) -> Result<(ArithmeticOperator, &syn::Expr, &syn::Expr), TranslationError> {
    let syn::Expr::MethodCall(method) = expression else {
        return Err(TranslationError::Unsupported(
            "a saturating operation was expected",
        ));
    };
    let (operator, name) = if method.method == "saturating_add" {
        (ArithmeticOperator::Add, "saturating_add")
    } else if method.method == "saturating_sub" {
        (ArithmeticOperator::Subtract, "saturating_sub")
    } else {
        return Err(TranslationError::Unsupported(
            "unsupported saturating operation",
        ));
    };
    let call = source::method_call(expression, name, 1)?;
    let right = call.args.first().ok_or(TranslationError::Unsupported(
        "the saturating argument is missing",
    ))?;
    Ok((operator, &call.receiver, right))
}

fn fold_scalar(
    expression: &syn::Expr,
    bindings: &Bindings<'_>,
) -> Result<Scalar<FoldAtom>, TranslationError> {
    if matches!(expression, syn::Expr::MethodCall(_)) {
        let (operator, left, right) = saturating(expression)?;
        Ok(Scalar::Binary {
            operator,
            left: fold_atom(left, bindings)?,
            right: fold_atom(right, bindings)?,
        })
    } else {
        fold_atom(expression, bindings).map(Scalar::Atom)
    }
}

fn fold_pair(
    expression: &syn::Expr,
    bindings: &Bindings<'_>,
) -> Result<Pair<Scalar<FoldAtom>>, TranslationError> {
    let pair = tuple_expression(expression)?;
    Ok(Pair {
        first: fold_scalar(pair.first, bindings)?,
        second: fold_scalar(pair.second, bindings)?,
    })
}

fn zipped(expression: &syn::Expr) -> Result<ZipInput, TranslationError> {
    let zip = source::method_call(expression, "zip", 1)?;
    source::require(
        zip.args
            .first()
            .is_some_and(|argument| source::name_is(argument, "capacities")),
        "the second zip input must be capacities",
    )?;
    let iter = source::method_call(&zip.receiver, "iter", 0)?;
    source::require(
        source::name_is(&iter.receiver, "weights"),
        "the first zip input must be weights",
    )?;
    Ok(ZipInput::WeightsCapacities)
}

fn translated_fold(expression: &syn::Expr) -> Result<Fold, TranslationError> {
    let call = source::method_call(expression, "fold", PAIR_ARITY)?;
    let input = zipped(&call.receiver)?;
    let mut arguments = call.args.iter();
    let seed_pair = tuple_expression(
        arguments
            .next()
            .ok_or(TranslationError::Unsupported("the fold seed is missing"))?,
    )?;
    let seed = Pair {
        first: literal(seed_pair.first, "i128")?,
        second: literal(seed_pair.second, "i128")?,
    };
    let (bindings, branch) = fold_closure(
        arguments
            .next()
            .ok_or(TranslationError::Unsupported("the fold closure is missing"))?,
    )?;
    classify(&branch.cond, &bindings)?;
    let when_full = fold_pair(tail(&branch.then_branch)?, &bindings)?;
    let (_, alternative) = branch
        .else_branch
        .as_ref()
        .ok_or(TranslationError::Unsupported("the open branch is missing"))?;
    let when_open = fold_pair(block_expression(alternative)?, &bindings)?;
    Ok(Fold {
        input,
        seed,
        when_full,
        when_open,
    })
}

fn settle_atom(
    expression: &syn::Expr,
    bindings: &Pair<&syn::Ident>,
) -> Result<SettleAtom, TranslationError> {
    if let Some(value) = accumulator(expression, bindings) {
        Ok(SettleAtom::Reference(Box::new(
            SettleReference::Accumulator(value),
        )))
    } else if source::name_is(expression, "target") {
        Ok(SettleAtom::Reference(Box::new(SettleReference::Target)))
    } else {
        literal(expression, "i128").map(|value| SettleAtom::Literal(Box::new(value)))
    }
}

fn settle_scalar(
    expression: &syn::Expr,
    bindings: &Pair<&syn::Ident>,
) -> Result<Scalar<SettleAtom>, TranslationError> {
    if matches!(expression, syn::Expr::MethodCall(_)) {
        let (operator, left, right) = saturating(expression)?;
        Ok(Scalar::Binary {
            operator,
            left: settle_atom(left, bindings)?,
            right: settle_atom(right, bindings)?,
        })
    } else {
        settle_atom(expression, bindings).map(Scalar::Atom)
    }
}

fn state_field<'a>(
    value: &'a syn::ExprStruct,
    name: &str,
) -> Result<&'a syn::Expr, TranslationError> {
    let mut fields = value
        .fields
        .iter()
        .filter(|field| matches!(&field.member, syn::Member::Named(ident) if ident == name));
    let field = fields
        .next()
        .ok_or(TranslationError::Unsupported("a settled field is missing"))?;
    source::require(
        fields.next().is_none() && field.attrs.is_empty(),
        "unsupported settled field",
    )?;
    Ok(&field.expr)
}

fn settled(
    statement: &syn::Stmt,
    bindings: &Pair<&syn::Ident>,
) -> Result<Settled, TranslationError> {
    let (pattern, expression) = local(statement)?;
    source::require(
        source::binding(pattern).is_some_and(|name| name == "settled"),
        "unsupported settled binding",
    )?;
    let syn::Expr::Struct(value) = expression else {
        return Err(TranslationError::Unsupported(
            "the settled state must be a struct expression",
        ));
    };
    source::require(
        value.attrs.is_empty()
            && value.qself.is_none()
            && value.path.is_ident("Self")
            && value.rest.is_none()
            && value.dot2_token.is_none()
            && value.fields.len() == STATE_FIELDS.len(),
        "unsupported settled state expression",
    )?;
    Ok(Settled {
        target: settle_scalar(state_field(value, "target")?, bindings)?,
        numerator: settle_scalar(state_field(value, "numerator")?, bindings)?,
        denominator: settle_scalar(state_field(value, "denominator")?, bindings)?,
    })
}

/// Translate the fold and settled-state construction in one allocator iteration.
///
/// # Errors
///
/// Rejects invalid Rust and source outside the checked iteration fragment.
pub fn translate(text: &str) -> Result<Step, TranslationError> {
    source::translate_denominator(text)?;
    let condition = comparison::translate(text)?;
    let file = crate::syntax::parse_file(text)
        .map_err(|error| TranslationError::Parse(format!("invalid Rust source: {error}")))?;
    let iteration = initial_loop(source::target_method(&file)?)?;
    let mut statements = iteration.body.stmts.iter();
    let (pattern, expression) = local(
        statements
            .next()
            .ok_or(TranslationError::Unsupported("the fold binding is missing"))?,
    )?;
    let outputs = tuple_pattern(pattern)?;
    let fold = translated_fold(expression)?;
    let settled = settled(
        statements.next().ok_or(TranslationError::Unsupported(
            "the settled binding is missing",
        ))?,
        &outputs,
    )?;
    Ok(Step {
        condition,
        fold,
        settled,
    })
}

#[cfg(test)]
mod tests {
    use super::translate;

    use super::super::production_level;
    const FULL_ADD: &str = "full.saturating_add(i128::from(*capacity))";

    #[test]
    fn the_actual_step_preserves_its_fold_and_settled_roles() {
        let expression = translate(production_level())
            .expect("the production step is supported")
            .lean_expression();
        for fragment in [
            "seed := (0, 0)",
            "condition := .lessEqual",
            "whenFull := (.satAdd (.full)",
            "whenOpen := (.full, .satAdd (.open)",
            "target := .target",
            "numerator := .satSub (.target) (.full)",
            "denominator := .open",
        ] {
            assert!(expression.contains(fragment), "{fragment}: {expression}");
        }
    }

    #[test]
    fn subtracting_full_capacity_is_a_distinct_supported_meaning() {
        let mutated =
            production_level().replacen(FULL_ADD, "full.saturating_sub(i128::from(*capacity))", 1);
        let expression = translate(&mutated)
            .expect("the subtraction control is supported")
            .lean_expression();
        assert!(expression.contains("whenFull := (.satSub (.full)"));
        assert_ne!(translate(&mutated), translate(production_level()));
    }

    #[test]
    fn closure_and_result_binding_names_do_not_define_their_roles() {
        let renamed = production_level()
            .replacen(
                "let (full, open) = weights",
                "let (closed_sum, open_sum) = weights",
                1,
            )
            .replacen(
                "numerator: target.saturating_sub(full)",
                "numerator: target.saturating_sub(closed_sum)",
                1,
            )
            .replacen("denominator: open,", "denominator: open_sum,", 1)
            .replacen(
                "|(full, open), (weight, capacity)|",
                "|(closed, free), (w, c)|",
                1,
            )
            .replacen(
                "level.holds_ceiling(*weight, *capacity)",
                "level.holds_ceiling(*w, *c)",
                1,
            )
            .replacen(
                "(full.saturating_add(i128::from(*capacity)), open)",
                "(closed.saturating_add(i128::from(*c)), free)",
                1,
            )
            .replacen(
                "(full, open.saturating_add(i128::from((*weight).max(1_i32))))",
                "(closed, free.saturating_add(i128::from((*w).max(1_i32))))",
                1,
            );
        assert_eq!(
            translate(&renamed).expect("renamed binders are supported"),
            translate(production_level()).expect("the source is supported")
        );
    }

    #[test]
    fn supported_tuple_and_field_swaps_change_the_ir() {
        let tuple_swap = production_level().replacen(
            "(full.saturating_add(i128::from(*capacity)), open)",
            "(open, full.saturating_add(i128::from(*capacity)))",
            1,
        );
        assert_ne!(
            translate(&tuple_swap).expect("tuple roles are explicit"),
            translate(production_level()).expect("the source is supported")
        );
        let field_swap = production_level().replacen("denominator: open,", "denominator: full,", 1);
        assert!(
            translate(&field_swap)
                .expect("known field operands are supported")
                .lean_expression()
                .contains("denominator := .full")
        );
        let swapped_names = production_level().replacen(
            "let (full, open) = weights",
            "let (open, full) = weights",
            1,
        );
        let expression = translate(&swapped_names)
            .expect("outer tuple positions define their roles")
            .lean_expression();
        assert!(expression.contains("numerator := .satSub (.target) (.open)"));
        assert!(expression.contains("denominator := .full"));
        let closure_swap = production_level().replacen(
            "|(full, open), (weight, capacity)|",
            "|(open, full), (weight, capacity)|",
            1,
        );
        let closure_expression = translate(&closure_swap)
            .expect("closure tuple positions define their roles")
            .lean_expression();
        assert!(closure_expression.contains("whenFull := (.satAdd (.open)"));
    }

    #[test]
    fn unsupported_iteration_nodes_and_contexts_fail_closed() {
        for (before, after) in [
            (
                "weights.iter().zip(capacities).fold(",
                "capacities.iter().zip(weights).fold(",
            ),
            (
                "weights.iter().zip(capacities).fold(",
                "weights.iter().zip(capacities).rfold(",
            ),
            (
                "|(full, open), (weight, capacity)|",
                "move |(full, open), (weight, capacity)|",
            ),
            (
                "|(full, open), (weight, capacity)|",
                "|(full, full), (weight, capacity)|",
            ),
            (
                "level.holds_ceiling(*weight, *capacity)",
                "level.holds_ceiling(*capacity, *weight)",
            ),
            (
                "level.holds_ceiling(*weight, *capacity)",
                "other.holds_ceiling(*weight, *capacity)",
            ),
            (FULL_ADD, "full.saturating_mul(i128::from(*capacity))"),
            (FULL_ADD, "target.saturating_add(i128::from(*capacity))"),
            (
                "let settled = Self {",
                "let extra = 0; let settled = Self {",
            ),
            ("let settled = Self {", "let settled = Other {"),
            (
                "numerator: target.saturating_sub(full)",
                "numerator: target.checked_sub(full)",
            ),
            ("(0_i128, 0_i128)", "(0_i64, 0_i128)"),
            (
                "for _ in 0..=weights.len()",
                "for level in 0..=weights.len()",
            ),
            ("for _ in 0..=weights.len()", "for _ in 1..=weights.len()"),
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
    }

    #[test]
    fn step_token_round_trips_preserve_meaning() {
        use quote::ToTokens as _;

        let rendered = crate::syntax::parse_file(production_level())
            .expect("the source parses")
            .to_token_stream()
            .to_string();
        assert_eq!(translate(&rendered), translate(production_level()));
    }
}
