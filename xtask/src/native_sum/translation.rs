// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Typed translation of the initial capacity and weight sums in `WeightedLevel::for_weights`.

use std::fmt;

use syn::visit::Visit as _;

const PARAMETERS: &[(&str, &str, bool)] = &[
    ("amount", "i64", false),
    ("weights", "i32", true),
    ("capacities", "i64", true),
];
const LEVEL_FIELDS: &[&str] = &["target", "numerator", "denominator"];
const INITIAL_LEVEL_INDEX: usize = 2;

#[derive(Debug, PartialEq, Eq)]
enum SliceInput {
    Capacities,
}

#[derive(Debug, PartialEq, Eq)]
struct IterRef64(SliceInput);

#[derive(Debug, PartialEq, Eq)]
enum Reference64 {
    ClosureParameter,
}

#[derive(Debug, PartialEq, Eq)]
enum Scalar64 {
    Dereference(Reference64),
    Literal(i64),
}

#[derive(Debug, PartialEq, Eq)]
enum Scalar128 {
    Widen(Scalar64),
}

#[derive(Debug, PartialEq, Eq)]
struct Map128 {
    input: IterRef64,
    element: Scalar128,
}

#[derive(Debug, PartialEq, Eq)]
enum WeightInput {
    Weights,
}

#[derive(Debug, PartialEq, Eq)]
struct IterRef32(WeightInput);

#[derive(Debug, PartialEq, Eq)]
enum Reference32 {
    ClosureParameter,
}

#[derive(Debug, PartialEq, Eq)]
enum Atom32 {
    Dereference(Reference32),
    Literal(i32),
}

impl Atom32 {
    fn lean_expression(&self) -> String {
        match self {
            Self::Dereference(Reference32::ClosureParameter) => String::from(".deref32 .weight"),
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
            Self::Atom(atom) => atom.lean_expression(),
            Self::Maximum(left, right) => format!(
                ".maxI32 ({}) ({})",
                left.lean_expression(),
                right.lean_expression()
            ),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Widen32(Scalar32);

#[derive(Debug, PartialEq, Eq)]
struct MapWeights128 {
    input: IterRef32,
    element: Widen32,
}

#[derive(Debug, PartialEq, Eq)]
enum Sum128 {
    Capacities(Map128),
    Weights(MapWeights128),
}

/// A source-derived signed sum admitted by the supported Rust fragment.
#[derive(Debug, PartialEq, Eq)]
pub struct Translation {
    sum: Sum128,
}

impl Translation {
    /// Render the typed expression consumed by the native sum proof.
    #[must_use]
    pub fn lean_expression(&self) -> String {
        match &self.sum {
            Sum128::Capacities(map) => {
                let IterRef64(SliceInput::Capacities) = map.input;
                let Scalar128::Widen(ref value) = map.element;
                let scalar = match value {
                    Scalar64::Dereference(Reference64::ClosureParameter) => {
                        String::from(".deref .capacity")
                    },
                    Scalar64::Literal(value) => format!(".literalI64 ({value})"),
                };
                format!("⟨.capacities, .widen ({scalar})⟩")
            },
            Sum128::Weights(map) => {
                let IterRef32(WeightInput::Weights) = map.input;
                let Widen32(ref value) = map.element;
                format!("⟨.weights, .widen32 ({})⟩", value.lean_expression())
            },
        }
    }
}

/// An invalid, unsupported, or ambiguous source construct.
#[derive(Debug, PartialEq, Eq)]
pub enum TranslationError {
    /// A construct whose semantics the supported fragment does not establish.
    Unsupported(&'static str),
    /// The parser's diagnostic for invalid Rust syntax or an invalid scalar value.
    Parse(String),
}

impl fmt::Display for TranslationError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(reason) => output.write_str(reason),
            Self::Parse(reason) => output.write_str(reason),
        }
    }
}

impl std::error::Error for TranslationError {}

pub(super) const fn require(condition: bool, reason: &'static str) -> Result<(), TranslationError> {
    if condition {
        Ok(())
    } else {
        Err(TranslationError::Unsupported(reason))
    }
}

pub(super) fn documentation_only(attributes: &[syn::Attribute]) -> bool {
    attributes
        .iter()
        .all(|attribute| attribute.path().is_ident("doc"))
}

fn path_is(path: &syn::Path, expected: &[&str]) -> bool {
    path.leading_colon.is_none()
        && path.segments.len() == expected.len()
        && path
            .segments
            .iter()
            .zip(expected)
            .all(|(segment, name)| segment.ident == *name && segment.arguments.is_empty())
}

pub(super) fn type_is(value: &syn::Type, expected: &str) -> bool {
    matches!(value, syn::Type::Path(path) if path.qself.is_none() && path_is(&path.path, &[expected]))
}

fn slice_is(value: &syn::Type, expected: &str) -> bool {
    matches!(value, syn::Type::Reference(reference)
        if reference.lifetime.is_none() && reference.mutability.is_none()
            && matches!(reference.elem.as_ref(), syn::Type::Slice(slice) if type_is(&slice.elem, expected)))
}

pub(super) fn binding(pattern: &syn::Pat) -> Option<&syn::Ident> {
    let syn::Pat::Ident(binding) = pattern else {
        return None;
    };
    (binding.attrs.is_empty()
        && binding.by_ref.is_none()
        && binding.mutability.is_none()
        && binding.subpat.is_none())
    .then_some(&binding.ident)
}

pub(super) fn name_is(expression: &syn::Expr, expected: &str) -> bool {
    matches!(expression, syn::Expr::Path(path)
        if path.attrs.is_empty() && path.qself.is_none() && path_is(&path.path, &[expected]))
}

fn reserved(name: &syn::Ident) -> bool {
    [
        "bool",
        "i32",
        "i64",
        "i128",
        "WeightedLevel",
        "Iterator",
        "IntoIterator",
        "From",
        "Sum",
        "Ord",
        "Clone",
        "Copy",
        "Debug",
        "PartialEq",
        "Eq",
    ]
    .iter()
    .any(|expected| name == expected)
}

fn supported_attribute(attribute: &syn::Attribute) -> bool {
    if attribute.path().is_ident("doc") || attribute.path().is_ident("cfg") {
        return true;
    }
    if !attribute.path().is_ident("derive") {
        return false;
    }
    attribute
        .parse_args_with(syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated)
        .is_ok_and(|paths| {
            paths.iter().all(|path| {
                ["Clone", "Copy", "Debug", "PartialEq", "Eq"]
                    .iter()
                    .any(|name| path_is(path, &[name]))
            })
        })
}

#[derive(Default)]
struct AttributeScope {
    unsupported: bool,
}

impl<'ast> syn::visit::Visit<'ast> for AttributeScope {
    fn visit_attribute(&mut self, attribute: &'ast syn::Attribute) {
        self.unsupported |= !supported_attribute(attribute);
    }
}

fn check_import(tree: &syn::UseTree, parent: Option<&syn::Ident>) -> Result<(), TranslationError> {
    match tree {
        syn::UseTree::Path(path) => check_import(&path.tree, Some(&path.ident)),
        syn::UseTree::Group(group) => {
            for item in &group.items {
                check_import(item, parent)?;
            }
            Ok(())
        },
        syn::UseTree::Name(name) => require(
            !reserved(&name.ident)
                && (name.ident != "self"
                    || parent.is_none_or(|parent_name| !reserved(parent_name))),
            "an import shadows a required name",
        ),
        syn::UseTree::Rename(rename) => require(
            !reserved(&rename.rename),
            "an import alias shadows a required name",
        ),
        syn::UseTree::Glob(_) => Err(TranslationError::Unsupported(
            "glob imports have unresolved bindings",
        )),
    }
}

fn target_structure(file: &syn::File) -> Result<&syn::ItemStruct, TranslationError> {
    let mut structures = file.items.iter().filter_map(|item| {
        let syn::Item::Struct(structure) = item else {
            return None;
        };
        (structure.ident == "WeightedLevel").then_some(structure)
    });
    let structure = structures.next().ok_or(TranslationError::Unsupported(
        "the target structure is missing",
    ))?;
    require(
        structures.next().is_none(),
        "the target structure is duplicated",
    )?;
    require(
        structure.generics.params.is_empty()
            && structure.generics.where_clause.is_none()
            && structure.attrs.iter().all(|attribute| {
                attribute.path().is_ident("doc") || attribute.path().is_ident("derive")
            }),
        "unsupported target structure context",
    )?;
    Ok(structure)
}

pub(super) fn check_module(file: &syn::File) -> Result<(), TranslationError> {
    require(
        documentation_only(&file.attrs),
        "module attributes may change resolution",
    )?;
    let mut attributes = AttributeScope::default();
    attributes.visit_file(file);
    require(
        !attributes.unsupported,
        "unsupported attribute expansion in the source module",
    )?;
    target_structure(file)?;
    for item in &file.items {
        let name = match item {
            syn::Item::Use(import) => {
                check_import(&import.tree, None)?;
                None
            },
            syn::Item::Struct(structure) if structure.ident == "WeightedLevel" => None,
            syn::Item::Const(item) => Some(&item.ident),
            syn::Item::Enum(item) => Some(&item.ident),
            syn::Item::ExternCrate(item) => {
                Some(item.rename.as_ref().map_or(&item.ident, |(_, name)| name))
            },
            syn::Item::Fn(item) => Some(&item.sig.ident),
            syn::Item::Mod(item) => Some(&item.ident),
            syn::Item::Static(item) => Some(&item.ident),
            syn::Item::Struct(item) => Some(&item.ident),
            syn::Item::TraitAlias(item) => Some(&item.ident),
            syn::Item::Type(item) => Some(&item.ident),
            syn::Item::Union(item) => Some(&item.ident),
            syn::Item::Impl(_) => None,
            syn::Item::Trait(_)
            | syn::Item::Macro(_)
            | syn::Item::Verbatim(_)
            | syn::Item::ForeignMod(_) => {
                return Err(TranslationError::Unsupported(
                    "unsupported module scope declaration",
                ));
            },
            _ => {
                return Err(TranslationError::Unsupported(
                    "unknown module scope declaration",
                ));
            },
        };
        require(
            name.is_none_or(|name| !reserved(name)),
            "a declaration shadows a required name",
        )?;
    }
    Ok(())
}

#[derive(Default)]
struct BodyScope {
    held: bool,
    unsupported: bool,
}

impl<'ast> syn::visit::Visit<'ast> for BodyScope {
    fn visit_pat_ident(&mut self, pattern: &'ast syn::PatIdent) {
        if pattern.ident == "held" {
            if self.held {
                self.unsupported = true;
            }
            self.held = true;
        }
        syn::visit::visit_pat_ident(self, pattern);
    }

    fn visit_item(&mut self, _item: &'ast syn::Item) {
        self.unsupported = true;
    }

    fn visit_macro(&mut self, _item: &'ast syn::Macro) {
        self.unsupported = true;
    }
}

pub(super) fn target_implementation(file: &syn::File) -> Result<&syn::ItemImpl, TranslationError> {
    let mut implementations = file.items.iter().filter_map(|item| {
        let syn::Item::Impl(implementation) = item else {
            return None;
        };
        matches!(implementation.self_ty.as_ref(), syn::Type::Path(path)
            if path.path.segments.last().is_some_and(|segment| segment.ident == "WeightedLevel"))
        .then_some(implementation)
    });
    let implementation = implementations.next().ok_or(TranslationError::Unsupported(
        "the target implementation is missing",
    ))?;
    require(
        implementations.next().is_none(),
        "the target implementation is duplicated",
    )?;
    require(
        documentation_only(&implementation.attrs)
            && type_is(&implementation.self_ty, "WeightedLevel")
            && implementation.trait_.is_none()
            && implementation.unsafety.is_none()
            && implementation.modifiers == syn::ImplModifiers::default()
            && implementation.generics.params.is_empty()
            && implementation.generics.where_clause.is_none(),
        "unsupported target implementation context",
    )?;
    require(
        implementation
            .items
            .iter()
            .all(|item| matches!(item, syn::ImplItem::Fn(_))),
        "unsupported associated declarations in the target implementation",
    )?;
    Ok(implementation)
}

fn check_signature(method: &syn::ImplItemFn) -> Result<(), TranslationError> {
    let signature = &method.sig;
    require(
        documentation_only(&method.attrs)
            && method.modifiers == syn::FnModifiers::default()
            && signature.constness.is_none()
            && signature.asyncness.is_none()
            && matches!(signature.safety, syn::Safety::Default)
            && signature.abi.is_none()
            && signature.variadic.is_none()
            && signature.generics.params.is_empty()
            && signature.generics.where_clause.is_none()
            && matches!(&signature.output, syn::ReturnType::Type(_, ty) if type_is(ty, "Self")),
        "unsupported target method signature",
    )?;
    check_parameters(signature)
}

fn check_parameters(signature: &syn::Signature) -> Result<(), TranslationError> {
    require(
        signature.inputs.len() == PARAMETERS.len(),
        "the target parameter count changed",
    )?;
    for (input, &(name, scalar, slice)) in signature.inputs.iter().zip(PARAMETERS) {
        let syn::FnArg::Typed(argument) = input else {
            return Err(TranslationError::Unsupported("a receiver is unsupported"));
        };
        require(
            argument.attrs.is_empty()
                && binding(&argument.pat).is_some_and(|ident| ident == name)
                && if slice {
                    slice_is(&argument.ty, scalar)
                } else {
                    type_is(&argument.ty, scalar)
                },
            "the target parameter binding or type changed",
        )?;
    }
    Ok(())
}

fn check_body(block: &syn::Block) -> Result<(), TranslationError> {
    let mut scope = BodyScope::default();
    scope.visit_block(block);
    require(
        scope.held && !scope.unsupported,
        "unsupported target body scope or duplicate held binding",
    )
}

pub(super) fn target_method(file: &syn::File) -> Result<&syn::ImplItemFn, TranslationError> {
    let implementation = target_implementation(file)?;
    let mut methods = implementation.items.iter().filter_map(|item| {
        let syn::ImplItem::Fn(method) = item else {
            return None;
        };
        (method.sig.ident == "for_weights").then_some(method)
    });
    let method = methods.next().ok_or(TranslationError::Unsupported(
        "the target method is missing",
    ))?;
    require(methods.next().is_none(), "the target method is duplicated")?;
    check_signature(method)?;
    check_body(&method.block)?;
    Ok(method)
}

fn local_initializer<'a>(
    statement: &'a syn::Stmt,
    name: &str,
) -> Result<&'a syn::Expr, TranslationError> {
    let syn::Stmt::Local(local) = statement else {
        return Err(TranslationError::Unsupported(
            "the expected local binding is missing",
        ));
    };
    require(
        local.attrs.is_empty() && binding(&local.pat).is_some_and(|ident| ident == name),
        "unsupported local binding",
    )?;
    initializer(local)
}

fn initializer(local: &syn::Local) -> Result<&syn::Expr, TranslationError> {
    let initializer = local.init.as_ref().ok_or(TranslationError::Unsupported(
        "the local initializer is missing",
    ))?;
    require(
        initializer.diverge.is_none(),
        "diverging local initializers are unsupported",
    )?;
    Ok(&initializer.expr)
}

pub(super) fn method_call<'a>(
    expression: &'a syn::Expr,
    name: &str,
    arity: usize,
) -> Result<&'a syn::ExprMethodCall, TranslationError> {
    let syn::Expr::MethodCall(call) = expression else {
        return Err(TranslationError::Unsupported("a method call was expected"));
    };
    require(
        call.attrs.is_empty()
            && call.method == name
            && call.turbofish.is_none()
            && call.args.len() == arity,
        "unsupported method call",
    )?;
    Ok(call)
}

pub(super) fn widening_argument(expression: &syn::Expr) -> Result<&syn::Expr, TranslationError> {
    let syn::Expr::Call(call) = expression else {
        return Err(TranslationError::Unsupported(
            "an i128 widening call was expected",
        ));
    };
    require(
        call.attrs.is_empty() && call.args.len() == 1,
        "unsupported widening arguments",
    )?;
    require(
        matches!(call.func.as_ref(), syn::Expr::Path(path) if path.attrs.is_empty()
        && path.qself.is_none() && path_is(&path.path, &["i128", "from"])),
        "unsupported widening function",
    )?;
    call.args.first().ok_or(TranslationError::Unsupported(
        "the widening argument is missing",
    ))
}

fn check_inferred_type(expression: &syn::Expr) -> Result<(), TranslationError> {
    let minimum = method_call(expression, "min", 1)?;
    require(
        minimum
            .args
            .first()
            .is_some_and(|value| name_is(value, "held")),
        "held is not the i128 min argument",
    )?;
    let maximum = method_call(widening_argument(&minimum.receiver)?, "max", 1)?;
    require(
        name_is(&maximum.receiver, "amount")
            && maximum
                .args
                .first()
                .is_some_and(|value| literal_i64(value) == Ok(0)),
        "the i128 inference context changed",
    )
}

fn literal_i64(expression: &syn::Expr) -> Result<i64, TranslationError> {
    let syn::Expr::Lit(literal) = expression else {
        return Err(TranslationError::Unsupported("an i64 literal was expected"));
    };
    require(
        literal.attrs.is_empty(),
        "literal attributes are unsupported",
    )?;
    let syn::Lit::Int(integer) = &literal.lit else {
        return Err(TranslationError::Unsupported(
            "an integer literal was expected",
        ));
    };
    require(
        integer.suffix() == "i64",
        "integer literals require the i64 suffix",
    )?;
    integer
        .base10_parse()
        .map_err(|error| TranslationError::Parse(format!("the literal is outside i64: {error}")))
}

fn scalar64(expression: &syn::Expr, parameter: &syn::Ident) -> Result<Scalar64, TranslationError> {
    if let syn::Expr::Unary(unary) = expression {
        require(
            unary.attrs.is_empty() && matches!(unary.op, syn::UnOp::Deref(_)),
            "unsupported i64 unary expression",
        )?;
        require(
            name_is(&unary.expr, &parameter.to_string()),
            "the dereference does not name the closure parameter",
        )?;
        Ok(Scalar64::Dereference(Reference64::ClosureParameter))
    } else if matches!(expression, syn::Expr::Lit(_)) {
        literal_i64(expression).map(Scalar64::Literal)
    } else {
        Err(TranslationError::Unsupported("unsupported i64 expression"))
    }
}

fn iterator(expression: &syn::Expr) -> Result<IterRef64, TranslationError> {
    let call = method_call(expression, "iter", 0)?;
    require(
        name_is(&call.receiver, "capacities"),
        "the iterator input is not capacities",
    )?;
    Ok(IterRef64(SliceInput::Capacities))
}

fn mapped(expression: &syn::Expr) -> Result<Map128, TranslationError> {
    let call = method_call(expression, "map", 1)?;
    let input = iterator(&call.receiver)?;
    let (parameter, body) = map_closure(call)?;
    let element = Scalar128::Widen(scalar64(widening_argument(body)?, parameter)?);
    Ok(Map128 { input, element })
}

fn map_closure(call: &syn::ExprMethodCall) -> Result<(&syn::Ident, &syn::Expr), TranslationError> {
    let Some(syn::Expr::Closure(closure)) = call.args.first() else {
        return Err(TranslationError::Unsupported("map requires a closure"));
    };
    require(
        closure.attrs.is_empty()
            && closure.lifetimes.is_none()
            && closure.constness.is_none()
            && closure.modifiers == syn::ClosureModifiers::default()
            && closure.asyncness.is_none()
            && closure.capture.is_none()
            && closure.inputs.len() == 1
            && matches!(closure.output, syn::ReturnType::Default),
        "unsupported map closure",
    )?;
    let parameter =
        closure
            .inputs
            .first()
            .and_then(binding)
            .ok_or(TranslationError::Unsupported(
                "unsupported closure parameter",
            ))?;
    require(
        !reserved(parameter),
        "the closure parameter shadows a required name",
    )?;
    Ok((parameter, &closure.body))
}

pub(super) fn literal_i32(expression: &syn::Expr) -> Result<i32, TranslationError> {
    let syn::Expr::Lit(literal) = expression else {
        return Err(TranslationError::Unsupported("an i32 literal was expected"));
    };
    require(
        literal.attrs.is_empty(),
        "literal attributes are unsupported",
    )?;
    let syn::Lit::Int(integer) = &literal.lit else {
        return Err(TranslationError::Unsupported(
            "an integer literal was expected",
        ));
    };
    require(
        integer.suffix() == "i32",
        "integer literals require the i32 suffix",
    )?;
    integer
        .base10_parse()
        .map_err(|error| TranslationError::Parse(format!("the literal is outside i32: {error}")))
}

fn atom32(expression: &syn::Expr, parameter: &syn::Ident) -> Result<Atom32, TranslationError> {
    let inner = if let syn::Expr::Paren(group) = expression {
        require(
            group.attrs.is_empty(),
            "parenthesis attributes are unsupported",
        )?;
        group.expr.as_ref()
    } else {
        expression
    };
    if let syn::Expr::Unary(unary) = inner {
        require(
            unary.attrs.is_empty() && matches!(unary.op, syn::UnOp::Deref(_)),
            "unsupported i32 unary expression",
        )?;
        require(
            name_is(&unary.expr, &parameter.to_string()),
            "the dereference does not name the weight closure parameter",
        )?;
        Ok(Atom32::Dereference(Reference32::ClosureParameter))
    } else {
        literal_i32(inner).map(Atom32::Literal)
    }
}

fn scalar32(expression: &syn::Expr, parameter: &syn::Ident) -> Result<Scalar32, TranslationError> {
    if matches!(expression, syn::Expr::MethodCall(_)) {
        let maximum = method_call(expression, "max", 1)?;
        let right = maximum.args.first().ok_or(TranslationError::Unsupported(
            "the maximum argument is missing",
        ))?;
        Ok(Scalar32::Maximum(
            atom32(&maximum.receiver, parameter)?,
            atom32(right, parameter)?,
        ))
    } else {
        atom32(expression, parameter).map(Scalar32::Atom)
    }
}

fn mapped_weights(expression: &syn::Expr) -> Result<MapWeights128, TranslationError> {
    let call = method_call(expression, "map", 1)?;
    let iter = method_call(&call.receiver, "iter", 0)?;
    require(
        name_is(&iter.receiver, "weights"),
        "the weight iterator input is not weights",
    )?;
    let input = IterRef32(WeightInput::Weights);
    let (parameter, body) = map_closure(call)?;
    let element = Widen32(scalar32(widening_argument(body)?, parameter)?);
    Ok(MapWeights128 { input, element })
}

pub(super) fn check_level_fields(file: &syn::File) -> Result<(), TranslationError> {
    let structure = target_structure(file)?;
    let syn::Fields::Named(fields) = &structure.fields else {
        return Err(TranslationError::Unsupported(
            "the level requires named fields",
        ));
    };
    require(
        fields.named.len() == LEVEL_FIELDS.len(),
        "the level field count changed",
    )?;
    for name in LEVEL_FIELDS {
        let mut candidates = fields
            .named
            .iter()
            .filter(|field| field.ident.as_ref().is_some_and(|ident| ident == name));
        let field = candidates
            .next()
            .ok_or(TranslationError::Unsupported("a level field is missing"))?;
        require(
            candidates.next().is_none()
                && documentation_only(&field.attrs)
                && type_is(&field.ty, "i128"),
            "unsupported level field declaration",
        )?;
    }
    Ok(())
}

#[derive(Default)]
struct LevelBindings {
    seen: bool,
    duplicate: bool,
}

impl<'ast> syn::visit::Visit<'ast> for LevelBindings {
    fn visit_pat_ident(&mut self, pattern: &'ast syn::PatIdent) {
        if pattern.ident == "level" {
            self.duplicate |= self.seen;
            self.seen = true;
        }
        syn::visit::visit_pat_ident(self, pattern);
    }
}

fn level_initializer(method: &syn::ImplItemFn) -> Result<&syn::ExprStruct, TranslationError> {
    let mut scope = LevelBindings::default();
    scope.visit_block(&method.block);
    require(
        scope.seen && !scope.duplicate,
        "the initial level binding is missing or duplicated",
    )?;
    let Some(syn::Stmt::Local(local)) = method.block.stmts.get(INITIAL_LEVEL_INDEX) else {
        return Err(TranslationError::Unsupported(
            "the initial level local is missing",
        ));
    };
    require(
        local.attrs.is_empty()
            && matches!(&local.pat, syn::Pat::Ident(pattern)
        if pattern.ident == "level" && pattern.attrs.is_empty() && pattern.by_ref.is_none()
            && pattern.mutability.is_some() && pattern.subpat.is_none()),
        "unsupported initial level binding",
    )?;
    let syn::Expr::Struct(value) = initializer(local)? else {
        return Err(TranslationError::Unsupported(
            "the initial level is not a struct expression",
        ));
    };
    require(
        value.attrs.is_empty()
            && value.qself.is_none()
            && path_is(&value.path, &["Self"])
            && value.rest.is_none()
            && value.dot2_token.is_none()
            && value.fields.len() == LEVEL_FIELDS.len(),
        "unsupported initial level expression",
    )?;
    Ok(value)
}

fn level_field<'a>(
    value: &'a syn::ExprStruct,
    name: &str,
) -> Result<&'a syn::Expr, TranslationError> {
    let mut candidates = value
        .fields
        .iter()
        .filter(|field| matches!(&field.member, syn::Member::Named(ident) if ident == name));
    let field = candidates.next().ok_or(TranslationError::Unsupported(
        "an initial level field is missing",
    ))?;
    require(
        candidates.next().is_none() && field.attrs.is_empty(),
        "unsupported initial level field",
    )?;
    Ok(&field.expr)
}

fn denominator_sum(method: &syn::ImplItemFn) -> Result<MapWeights128, TranslationError> {
    let value = level_initializer(method)?;
    require(
        name_is(level_field(value, "target")?, "target")
            && name_is(level_field(value, "numerator")?, "target"),
        "the initial level target bindings changed",
    )?;
    let sum = method_call(level_field(value, "denominator")?, "sum", 0)?;
    mapped_weights(&sum.receiver)
}

/// Translate the production binding, rejecting unsupported syntax or scope.
///
/// # Errors
///
/// Returns the parser diagnostic for invalid source or scalar values, or the unsupported construct when the source falls outside the checked fragment.
pub fn translate(source: &str) -> Result<Translation, TranslationError> {
    let file = crate::syntax::parse_file(source)
        .map_err(|error| TranslationError::Parse(format!("invalid Rust source: {error}")))?;
    check_module(&file)?;
    let method = target_method(&file)?;
    Ok(Translation {
        sum: Sum128::Capacities(capacity_sum(method)?),
    })
}

fn capacity_sum(method: &syn::ImplItemFn) -> Result<Map128, TranslationError> {
    let mut statements = method.block.stmts.iter();
    let first = statements
        .next()
        .ok_or(TranslationError::Unsupported("the held binding is missing"))?;
    let held = local_initializer(first, "held")?;
    let second = statements.next().ok_or(TranslationError::Unsupported(
        "the i128 inference context is missing",
    ))?;
    check_inferred_type(local_initializer(second, "target")?)?;
    let sum = method_call(held, "sum", 0)?;
    mapped(&sum.receiver)
}

/// Translate the initial normalized weight denominator.
///
/// # Errors
///
/// Rejects invalid Rust and constructs outside the checked weight-sum fragment.
pub fn translate_denominator(source: &str) -> Result<Translation, TranslationError> {
    let file = crate::syntax::parse_file(source)
        .map_err(|error| TranslationError::Parse(format!("invalid Rust source: {error}")))?;
    check_module(&file)?;
    check_level_fields(&file)?;
    let method = target_method(&file)?;
    capacity_sum(method)?;
    Ok(Translation {
        sum: Sum128::Weights(denominator_sum(method)?),
    })
}

#[cfg(test)]
mod tests {
    use super::{translate, translate_denominator};

    use super::super::production_level;
    const BODY: &str = "i128::from(*capacity)";
    const WEIGHT_BODY: &str = "i128::from((*weight).max(1_i32))";

    #[test]
    fn the_denominator_preserves_its_i32_input_and_normalization_nodes() {
        assert_eq!(
            translate_denominator(production_level())
                .expect("the production denominator is supported")
                .lean_expression(),
            "⟨.weights, .widen32 (.maxI32 (.deref32 .weight) (.literalI32 (1)))⟩"
        );
        let altered =
            production_level().replacen(WEIGHT_BODY, "i128::from((*weight).max(0_i32))", 1);
        assert_eq!(
            translate_denominator(&altered)
                .expect("a different lower bound is supported")
                .lean_expression(),
            "⟨.weights, .widen32 (.maxI32 (.deref32 .weight) (.literalI32 (0)))⟩"
        );
        assert_ne!(
            translate_denominator(production_level()),
            translate_denominator(&altered)
        );
        assert_ne!(
            translate_denominator(production_level()),
            translate(production_level())
        );
    }

    #[test]
    fn unsupported_denominator_nodes_are_rejected() {
        for expression in [
            "i128::from((*weight).min(1_i32))",
            "i128::from((*weight).max(1_i64))",
            "i128::from((*weight).max(2147483648_i32))",
            "i128::from((*weight).max(amount))",
            "i128::from((*capacity).max(1_i32))",
            "i128::from(*weight + 1_i32)",
            "i64::from((*weight).max(1_i32))",
            "i128::from((*weight).abs())",
        ] {
            assert!(
                translate_denominator(&production_level().replacen(WEIGHT_BODY, expression, 1))
                    .is_err(),
                "{expression}"
            );
        }
    }

    #[test]
    fn denominator_type_and_binding_context_changes_are_rejected() {
        for (before, after) in [
            ("denominator: i128,", "denominator: i64,"),
            ("denominator: i128,", "#[cfg(any())] denominator: i128,"),
            ("let mut level = Self {", "let level = Self {"),
            ("let mut level = Self {", "let mut level = Other {"),
            (
                "let mut level = Self {",
                "let weights = &[]; let mut level = Self {",
            ),
            ("denominator: weights", "denominator: capacities"),
            ("denominator: weights", "other: weights"),
            ("numerator: target,", "numerator: 0,"),
            (
                "let mut level = Self {",
                "#[cfg(any())] let mut level = Self {",
            ),
            (".map(|weight|", ".map(move |weight|"),
        ] {
            assert!(
                production_level().contains(before),
                "fixture contains {before}"
            );
            assert!(
                translate_denominator(&production_level().replacen(before, after, 1)).is_err(),
                "{after}"
            );
        }
    }

    #[test]
    fn denominator_variable_renaming_and_token_round_trips_preserve_meaning() {
        use quote::ToTokens as _;

        let renamed = production_level().replacen(
            "|weight| i128::from((*weight).max(1_i32))",
            "|entry| i128::from((*entry).max(1_i32))",
            1,
        );
        assert_eq!(
            translate_denominator(&renamed),
            translate_denominator(production_level())
        );
        let tokens = crate::syntax::parse_file(production_level())
            .expect("the source parses")
            .to_token_stream()
            .to_string();
        assert_eq!(
            translate_denominator(&tokens),
            translate_denominator(production_level())
        );
    }

    #[test]
    fn the_production_sum_is_translated_from_its_typed_nodes() {
        assert_eq!(
            translate(production_level())
                .expect("the production fragment is supported")
                .lean_expression(),
            "⟨.capacities, .widen (.deref .capacity)⟩"
        );
    }

    #[test]
    fn a_supported_behavior_change_changes_the_semantic_expression() {
        let altered = production_level().replacen(BODY, "i128::from(0_i64)", 1);
        assert_eq!(
            translate(&altered)
                .expect("an i64 literal is supported")
                .lean_expression(),
            "⟨.capacities, .widen (.literalI64 (0))⟩"
        );
        assert_ne!(translate(production_level()), translate(&altered));
    }

    #[test]
    fn unsupported_expression_nodes_are_rejected() {
        for expression in [
            "i128::from(*capacity + 1)",
            "i128::from(amount)",
            "i128::from(0_i32)",
            "i128::from(9223372036854775808_i64)",
            "i128::from(capacity)",
            "i64::from(*capacity)",
            "i128::from(*capacity).abs()",
            "{ i128::from(*capacity) }",
        ] {
            assert!(
                translate(&production_level().replacen(BODY, expression, 1)).is_err(),
                "{expression}"
            );
        }
    }

    #[test]
    fn semantic_context_changes_are_rejected() {
        for (before, after) in [
            ("capacities: &[i64]) -> Self", "capacities: &[i32]) -> Self"),
            (
                "capacities: &[i64]) -> Self",
                "mut capacities: &[i64]) -> Self",
            ),
            (
                "let held = capacities",
                "let capacities = &[]; let held = capacities",
            ),
            (
                "let held = capacities",
                "#[cfg(any())] let held = capacities",
            ),
            ("impl WeightedLevel {", "#[cfg(any())] impl WeightedLevel {"),
            ("fn for_weights(", "fn for_weights<i128>("),
            (
                ".map(|capacity| i128::from(*capacity))",
                ".map(move |capacity| i128::from(*capacity))",
            ),
            (".min(held)", ".min(0)"),
            (
                "let target = i128::from(amount.max(0_i64)).min(held);",
                "type i128 = i64; let target = i128::from(amount.max(0_i64)).min(held);",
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
        for prefix in [
            "type i64 = i32;",
            "use crate::fake as i128;",
            "use crate::fake::*;",
            "mod i128 {}",
            "use fake::From;",
            "use fake::Iterator;",
            "use fake::Sum;",
            "use fake::Ord;",
            "use fake::Thing as From;",
            "use fake::From::{self};",
            "use fake::i128::{self};",
            "use fake::Clone;",
            "struct WeightedLevel;",
            "impl WeightedLevel {}",
            "impl<T> WeightedLevel<T> {}",
            "#[inject_shadow] fn irrelevant() {}",
            "trait Evil {}",
        ] {
            assert!(
                translate(&format!("{prefix}\n{}", production_level())).is_err(),
                "{prefix}"
            );
        }
    }

    #[test]
    fn duplicate_or_conditional_target_declarations_are_rejected() {
        for (before, after) in [
            (
                "pub(crate) struct WeightedLevel {",
                "#[cfg(any())] pub(crate) struct WeightedLevel {",
            ),
            (
                "pub(crate) fn for_weights(",
                "#[cfg(any())] pub(crate) fn for_weights(",
            ),
            (
                "impl WeightedLevel {",
                "impl WeightedLevel { inject_methods!();",
            ),
            (
                "impl WeightedLevel {",
                "impl WeightedLevel { fn for_weights() {}",
            ),
            (
                "let mut level = Self {",
                "let held = 0; let mut level = Self {",
            ),
            (
                ".iter()\n                .map(|capacity|",
                ".into_iter()\n                .map(|capacity|",
            ),
            (
                ".sum();\n            let target",
                ".sum::<i64>();\n            let target",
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
    }

    #[test]
    fn closure_renaming_and_token_round_trips_preserve_meaning() {
        use quote::ToTokens as _;

        let renamed = production_level().replacen(
            "|capacity| i128::from(*capacity)",
            "|entry| i128::from(*entry)",
            1,
        );
        assert_eq!(translate(&renamed), translate(production_level()));
        let tokens = crate::syntax::parse_file(production_level())
            .expect("the source parses")
            .to_token_stream()
            .to_string();
        assert_eq!(translate(&tokens), translate(production_level()));
        let max = production_level().replacen(BODY, "i128::from(9223372036854775807_i64)", 1);
        assert_eq!(
            translate(&max)
                .expect("i64 MAX is supported")
                .lean_expression(),
            "⟨.capacities, .widen (.literalI64 (9223372036854775807))⟩"
        );
    }
}
