// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Source-bound SMT checks of line badness over an admitted shortfall domain.
//!
//! The domain is zero through `SHORTFALL_CAP_EMS * Em720::PER_EM`.
//! This gate does not establish that every caller supplies a shortfall in that domain.
//! The restricted AST translation and Z3 are trusted verification components.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use syn::{Expr, FnArg, Item, ItemFn, Lit, Pat, ReturnType, Stmt, Type};

use crate::conform::Json;
use crate::shared::Gate;
use crate::{process, shared, syntax, write};

/// The source-bound arithmetic gate.
pub(crate) const GATE: Gate = Gate {
    name: "smt",
    purpose: "line badness is exact, bounded and monotone on the admitted shortfall domain under pinned Z3",
    reference: "xtask/src/smt.rs",
    run,
};

/// The solver release that checks every obligation.
const Z3_VERSION: &str = "5.1.0";

/// Bound every solver query and the complete solver process.
const SOLVER_SECONDS: u32 = 10;

const LIBRARY_SOURCE: &str = "crates/jlreq-core/src/lib.rs";

/// The production sources whose expressions and domain this gate checks.
const SOURCES: [&str; 5] = [
    "crates/jlreq-core/src/pipeline/cost.rs",
    "crates/jlreq-core/src/arith.rs",
    "crates/jlreq-core/src/style.rs",
    LIBRARY_SOURCE,
    "crates/jlreq-core/src/pipeline.rs",
];

/// Each solver query and its required answer, including nonvacuity controls.
const ANSWERS: [(&str, &str); 5] = [
    ("domain", "sat"),
    ("exact", "unsat"),
    ("bounded", "unsat"),
    ("monotone", "unsat"),
    ("control", "sat"),
];

/// A refused source translation or incomplete solver result.
#[derive(Debug)]
struct SmtError(String);

impl fmt::Display for SmtError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for SmtError {}

/// A supported Rust value domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sort {
    Unsigned,
    Boolean,
    Preference,
}

impl Sort {
    /// The checked Rust type name.
    const fn rust(self) -> &'static str {
        match self {
            Self::Unsigned => "u64",
            Self::Boolean => "bool",
            Self::Preference => "AdjustmentPreference",
        }
    }

    /// The SMT sort; the two exhaustive preference variants use one Boolean.
    const fn smt(self) -> &'static str {
        match self {
            Self::Unsigned => "Int",
            Self::Boolean | Self::Preference => "Bool",
        }
    }
}

/// An SMT expression with its checked source type.
#[derive(Debug)]
struct Term {
    expression: String,
    sort: Sort,
}

/// Current production expressions translated into a complete solver input.
#[derive(Debug)]
struct Contract {
    script: String,
    maximum: u64,
}

impl Contract {
    /// Validate source signatures and translate only the admitted expression subset.
    fn from_sources(cost: &str, arith: &str, style: &str) -> Result<Self, SmtError> {
        let cost = parsed(cost)?;
        let arith = parsed(arith)?;
        let style = parsed(style)?;
        preferences(&style)?;
        imports(&cost)?;
        let mut constants = BTreeMap::new();
        for name in [
            "COST_CEILING",
            "SHORTFALL_CAP_EMS",
            "LAST_LINE_WEIGHT",
            "NON_LAST_WEIGHT",
            "NON_LAST_WEIGHT_EVEN_TEXTURE",
        ] {
            let value = constant(&cost.items, name, "u64")?;
            constants.insert(name.to_owned(), value);
        }
        let units = em_units(&arith)?;
        let maximum = required_constant(&constants, "SHORTFALL_CAP_EMS")?
            .checked_mul(units)
            .filter(|maximum| *maximum > 1)
            .ok_or_else(|| {
                SmtError("operational shortfall domain is empty or exceeds u64".into())
            })?;
        let multiply = definition(
            function(&arith, "multiply_up_to")?,
            &[
                ("first", Sort::Unsigned),
                ("second", Sort::Unsigned),
                ("ceiling", Sort::Unsigned),
            ],
            &BTreeMap::new(),
        )?;
        let weight = definition(
            function(&cost, "badness_weight")?,
            &[("is_last", Sort::Boolean), ("preference", Sort::Preference)],
            &constants,
        )?;
        let badness = definition(
            function(&cost, "line_badness")?,
            &[
                ("shortfall", Sort::Unsigned),
                ("is_last", Sort::Boolean),
                ("preference", Sort::Preference),
            ],
            &constants,
        )?;
        let ceiling = required_constant(&constants, "COST_CEILING")?;
        let timeout_milliseconds =
            std::time::Duration::from_secs(u64::from(SOLVER_SECONDS)).as_millis();
        let script = format!(
            "(set-logic QF_NIA)\n(set-option :timeout {timeout_milliseconds})\n\
             {multiply}\n{weight}\n{badness}\n\
             (declare-const shortfall Int)\n(declare-const next_shortfall Int)\n\
             (declare-const is_last Bool)\n(declare-const preference Bool)\n\
             (assert (and (<= 0 shortfall) (<= shortfall {maximum})))\n\
             (echo \"domain\")\n(check-sat)\n\
             (push)\n\
             (assert (not (= (line_badness shortfall is_last preference)\n\
               (* shortfall shortfall (badness_weight is_last preference)))))\n\
             (echo \"exact\")\n(check-sat)\n(pop)\n\
             (push)\n\
             (assert (or (< (line_badness shortfall is_last preference) 0)\n\
               (> (line_badness shortfall is_last preference) {ceiling})))\n\
             (echo \"bounded\")\n(check-sat)\n(pop)\n\
             (push)\n\
             (assert (and (<= shortfall next_shortfall) (<= next_shortfall {maximum})\n\
               (> (line_badness shortfall is_last preference)\n\
                  (line_badness next_shortfall is_last preference))))\n\
             (echo \"monotone\")\n(check-sat)\n(pop)\n\
             (push)\n\
             (assert (not (= (line_badness shortfall is_last preference)\n\
               (* shortfall (badness_weight is_last preference)))))\n\
             (echo \"control\")\n(check-sat)\n(pop)\n"
        );
        Ok(Self { script, maximum })
    }
}

/// Read Rust through the shared semantic parser.
fn parsed(source: &str) -> Result<syn::File, SmtError> {
    let file = syntax::parse_file(source)
        .map_err(|error| SmtError(format!("invalid Rust source: {error}")))?;
    if !documentation_only(&file.attrs) {
        return Err(SmtError("unsupported source-file inner attributes".into()));
    }
    scalar_names(&file)?;
    Ok(file)
}

/// Refuse aliases or definitions that would change builtin scalar semantics.
fn scalar_names(file: &syn::File) -> Result<(), SmtError> {
    for item in &file.items {
        let name = if let Item::Type(alias) = item {
            Some(&alias.ident)
        } else if let Item::Struct(structure) = item {
            Some(&structure.ident)
        } else if let Item::Enum(enumeration) = item {
            Some(&enumeration.ident)
        } else {
            None
        };
        if name.is_some_and(|name| {
            ["u64", "u16", "bool"]
                .iter()
                .any(|expected| name == expected)
        }) {
            return Err(SmtError(
                "a source declaration shadows a builtin scalar type".into(),
            ));
        }
        if let Item::Use(import) = item {
            let mut imported = Vec::new();
            use_names(&import.tree, &[], &mut imported)?;
            if imported.iter().any(|path| {
                path.last()
                    .is_some_and(|binding| ["u64", "u16", "bool"].contains(&binding.as_str()))
            }) {
                return Err(SmtError(
                    "a source import shadows a builtin scalar type".into(),
                ));
            }
        }
    }
    Ok(())
}

/// Bind the selected files to unique external modules in the compiled source graph.
fn source_graph(library: &str, pipeline: &str) -> Result<(), SmtError> {
    let library = syntax::parse_file(library)
        .map_err(|error| SmtError(format!("invalid library source: {error}")))?;
    library_attributes(&library)?;
    for name in ["arith", "style", "pipeline"] {
        external_module(&library, name)?;
    }
    external_module(&parsed(pipeline)?, "cost")
}

fn library_attributes(library: &syn::File) -> Result<(), SmtError> {
    if library.attrs.iter().any(|attribute| {
        !["doc", "no_std", "forbid"]
            .iter()
            .any(|name| path_is(attribute.path(), &[name]))
    }) {
        return Err(SmtError("unsupported library inner attributes".into()));
    }
    Ok(())
}

/// A required source file has one external, unconditional module declaration.
fn external_module(file: &syn::File, name: &str) -> Result<(), SmtError> {
    let declarations: Vec<_> = file
        .items
        .iter()
        .filter_map(|item| {
            if let Item::Mod(module) = item {
                (module.ident == name).then_some(module)
            } else {
                None
            }
        })
        .collect();
    match declarations.as_slice() {
        [module]
            if module.content.is_none()
                && module.semi.is_some()
                && documentation_only(&module.attrs) =>
        {
            Ok(())
        },
        _ => Err(SmtError(format!(
            "`{name}` must be one unconditional external module"
        ))),
    }
}

/// Find exactly one top-level production function.
fn function<'source>(file: &'source syn::File, name: &str) -> Result<&'source ItemFn, SmtError> {
    let found: Vec<_> = file
        .items
        .iter()
        .filter_map(|item| {
            if let Item::Fn(declared) = item {
                (declared.sig.ident == name).then_some(declared)
            } else {
                None
            }
        })
        .collect();
    match found.as_slice() {
        [function] => Ok(function),
        _ => Err(SmtError(format!(
            "expected one production function `{name}`"
        ))),
    }
}

/// Whether a Rust path has exactly the stated segments and no generic arguments.
fn path_is(path: &syn::Path, expected: &[&str]) -> bool {
    path.leading_colon.is_none()
        && path.segments.len() == expected.len()
        && path
            .segments
            .iter()
            .zip(expected)
            .all(|(segment, wanted)| segment.ident == *wanted && segment.arguments.is_none())
}

/// Whether a type is a bare path of the admitted sort.
fn type_is(ty: &Type, expected: &str) -> bool {
    matches!(ty, Type::Path(path) if path.qself.is_none() && path_is(&path.path, &[expected]))
}

/// Reject attributes that can change the executable source being translated.
fn documentation_only(attributes: &[syn::Attribute]) -> bool {
    attributes
        .iter()
        .all(|attribute| path_is(attribute.path(), &["doc"]))
}

/// Read an explicitly typed unsigned literal constant.
fn constant(items: &[Item], name: &str, expected_type: &str) -> Result<u64, SmtError> {
    let found: Vec<_> = items
        .iter()
        .filter_map(|item| {
            if let Item::Const(declared) = item {
                (declared.ident == name).then_some(declared)
            } else {
                None
            }
        })
        .collect();
    let [constant] = found.as_slice() else {
        return Err(SmtError(format!("expected one constant `{name}`")));
    };
    if !type_is(&constant.ty, expected_type) || !documentation_only(&constant.attrs) {
        return Err(SmtError(format!(
            "constant `{name}` has unsupported type or attributes"
        )));
    }
    unsigned_literal(&constant.expr, expected_type)
}

/// Read one checked production constant without a partial map lookup.
fn required_constant(constants: &BTreeMap<String, u64>, name: &str) -> Result<u64, SmtError> {
    constants
        .get(name)
        .copied()
        .ok_or_else(|| SmtError(format!("missing production constant `{name}`")))
}

/// Read an unsigned literal without accepting a changed scalar type.
fn unsigned_literal(expression: &Expr, expected_type: &str) -> Result<u64, SmtError> {
    let Expr::Lit(literal) = expression else {
        return Err(SmtError("expected an unsigned integer literal".into()));
    };
    let Lit::Int(value) = &literal.lit else {
        return Err(SmtError("expected an unsigned integer literal".into()));
    };
    if !literal.attrs.is_empty() {
        return Err(SmtError("unsupported attributed integer literal".into()));
    }
    if !value.suffix().is_empty() && value.suffix() != expected_type {
        return Err(SmtError("integer literal has an unsupported suffix".into()));
    }
    value
        .base10_parse()
        .map_err(|error| SmtError(format!("integer literal exceeds u64: {error}")))
}

/// Extract the operational unit from the production newtype's associated constant.
fn em_units(arith: &syn::File) -> Result<u64, SmtError> {
    let mut units = Vec::new();
    for item in &arith.items {
        if let Item::Impl(implementation) = item {
            if implementation.trait_.is_none() && type_is(&implementation.self_ty, "Em720") {
                if !documentation_only(&implementation.attrs)
                    || !implementation.generics.params.is_empty()
                {
                    return Err(SmtError("unsupported Em720 implementation".into()));
                }
                for member in &implementation.items {
                    if let syn::ImplItem::Const(constant) = member {
                        if constant.ident == "PER_EM" {
                            if !type_is(&constant.ty, "u16") || !documentation_only(&constant.attrs)
                            {
                                return Err(SmtError("unsupported Em720::PER_EM constant".into()));
                            }
                            units.push(unsigned_literal(&constant.expr, "u16")?);
                        }
                    }
                }
            }
        }
    }
    match units.as_slice() {
        [units] if u16::try_from(*units).is_ok() => Ok(*units),
        _ => Err(SmtError("expected one u16 Em720::PER_EM constant".into())),
    }
}

/// Check the complete production preference domain before assigning Boolean encodings.
fn preferences(style: &syn::File) -> Result<(), SmtError> {
    let found: Vec<_> = style
        .items
        .iter()
        .filter_map(|item| {
            if let Item::Enum(enumeration) = item {
                (enumeration.ident == "AdjustmentPreference").then_some(enumeration)
            } else {
                None
            }
        })
        .collect();
    let [enumeration] = found.as_slice() else {
        return Err(SmtError("expected one AdjustmentPreference enum".into()));
    };
    let attributes_supported = enumeration.attrs.iter().all(|attribute| {
        ["doc", "derive", "non_exhaustive"]
            .iter()
            .any(|name| path_is(attribute.path(), &[name]))
    });
    let names: Vec<_> = enumeration
        .variants
        .iter()
        .map(|variant| variant.ident.to_string())
        .collect();
    if !attributes_supported
        || !enumeration.generics.params.is_empty()
        || names != ["LeastAdjustment", "EvenTexture"]
        || enumeration.variants.iter().any(|variant| {
            !matches!(variant.fields, syn::Fields::Unit)
                || variant.discriminant.is_some()
                || !documentation_only(&variant.attrs)
        })
    {
        return Err(SmtError(
            "unsupported or incomplete AdjustmentPreference domain".into(),
        ));
    }
    Ok(())
}

/// Confirm that translated bare names resolve to the production arithmetic and style.
fn imports(cost: &syn::File) -> Result<(), SmtError> {
    let mut names = Vec::new();
    for item in &cost.items {
        if let Item::Use(import) = item {
            if !documentation_only(&import.attrs) || import.leading_colon.is_some() {
                return Err(SmtError(
                    "unsupported attributed or absolute source import".into(),
                ));
            }
            use_names(&import.tree, &[], &mut names)?;
        }
    }
    for (module, name) in [
        ("arith", "multiply_up_to"),
        ("style", "AdjustmentPreference"),
    ] {
        let matching: Vec<_> = names
            .iter()
            .filter(|path| path.last().is_some_and(|binding| binding == name))
            .collect();
        let [binding] = matching.as_slice() else {
            return Err(SmtError(format!(
                "`{name}` must resolve to one production module"
            )));
        };
        if binding.iter().map(String::as_str).collect::<Vec<_>>() != ["crate", module, name] {
            return Err(SmtError(format!(
                "`{name}` must resolve to its production module"
            )));
        }
    }
    if cost
        .items
        .iter()
        .any(|item| matches!(item, Item::Fn(function) if function.sig.ident == "multiply_up_to"))
    {
        return Err(SmtError(
            "a local function shadows production multiply_up_to".into(),
        ));
    }
    Ok(())
}

/// Expand explicit use paths; glob and renamed imports have no admitted resolution.
fn use_names(
    tree: &syn::UseTree,
    prefix: &[String],
    names: &mut Vec<Vec<String>>,
) -> Result<(), SmtError> {
    match tree {
        syn::UseTree::Path(path) => {
            let mut prefix = prefix.to_vec();
            prefix.push(path.ident.to_string());
            use_names(&path.tree, &prefix, names)
        },
        syn::UseTree::Name(name) => {
            let mut path = prefix.to_vec();
            path.push(name.ident.to_string());
            names.push(path);
            Ok(())
        },
        syn::UseTree::Group(group) => {
            for item in &group.items {
                use_names(item, prefix, names)?;
            }
            Ok(())
        },
        syn::UseTree::Glob(_) | syn::UseTree::Rename(_) => {
            Err(SmtError("unsupported glob or renamed source import".into()))
        },
    }
}

/// Translate a checked function signature and its single tail expression.
fn definition(
    function: &ItemFn,
    parameters: &[(&str, Sort)],
    constants: &BTreeMap<String, u64>,
) -> Result<String, SmtError> {
    let signature = &function.sig;
    if !documentation_only(&function.attrs)
        || signature.asyncness.is_some()
        || !matches!(signature.safety, syn::Safety::Default)
        || signature.abi.is_some()
        || signature.variadic.is_some()
        || !signature.generics.params.is_empty()
        || signature.generics.where_clause.is_some()
        || signature.inputs.len() != parameters.len()
        || !matches!(&signature.output, ReturnType::Type(_, ty) if type_is(ty, "u64"))
    {
        return Err(SmtError(format!(
            "unsupported signature of `{}`",
            signature.ident
        )));
    }
    let mut locals = BTreeMap::new();
    for (argument, (name, sort)) in signature.inputs.iter().zip(parameters) {
        let FnArg::Typed(argument) = argument else {
            return Err(SmtError("a translated function cannot take self".into()));
        };
        if !matches!(&*argument.pat, Pat::Ident(identifier) if identifier.ident == *name
            && identifier.by_ref.is_none() && identifier.mutability.is_none() && identifier.subpat.is_none()
            && identifier.attrs.is_empty())
            || !argument.attrs.is_empty()
            || !type_is(&argument.ty, sort.rust())
        {
            return Err(SmtError(format!(
                "unsupported parameter `{name}` of `{}`",
                signature.ident
            )));
        }
        locals.insert((*name).to_owned(), *sort);
    }
    let translated = Translator {
        constants,
        locals: &locals,
    }
    .block(&function.block)?;
    if translated.sort != Sort::Unsigned {
        return Err(SmtError("translated return expression is not u64".into()));
    }
    let parameters = parameters
        .iter()
        .map(|(name, sort)| format!("({name} {})", sort.smt()))
        .collect::<Vec<_>>()
        .join(" ");
    Ok(format!(
        "(define-fun {} ({parameters}) Int {})",
        signature.ident, translated.expression
    ))
}

/// The reviewed translation boundary for a small typed expression subset.
struct Translator<'source> {
    constants: &'source BTreeMap<String, u64>,
    locals: &'source BTreeMap<String, Sort>,
}

impl Translator<'_> {
    /// A block contains exactly one tail expression, without bindings or effects.
    fn block(&self, block: &syn::Block) -> Result<Term, SmtError> {
        match block.stmts.as_slice() {
            [Stmt::Expr(expression, None)] => self.expression(expression),
            _ => Err(SmtError(
                "unsupported statements in translated function".into(),
            )),
        }
    }

    /// Map admitted Rust expressions to their unsigned integer or Boolean semantics.
    fn expression(&self, expression: &Expr) -> Result<Term, SmtError> {
        if let Expr::Path(path) = expression {
            return self.named(path);
        }
        if let Expr::Paren(parentheses) = expression {
            if parentheses.attrs.is_empty() {
                return self.expression(&parentheses.expr);
            }
        }
        if let Expr::Group(group) = expression {
            if group.attrs.is_empty() {
                return self.expression(&group.expr);
            }
        }
        if let Expr::Lit(literal) = expression {
            return Self::literal(literal);
        }
        if let Expr::MethodCall(method) = expression {
            return self.method(method);
        }
        if let Expr::Call(call) = expression {
            return self.call(call);
        }
        if let Expr::If(branch) = expression {
            return self.branch(branch);
        }
        if let Expr::Block(block) = expression {
            if block.attrs.is_empty() && block.label.is_none() {
                return self.block(&block.block);
            }
        }
        if let Expr::Match(matched) = expression {
            if matched.attrs.is_empty() {
                return self.preference_match(matched);
            }
        }
        Err(SmtError(
            "unsupported Rust expression in SMT translation".into(),
        ))
    }

    /// Resolve a bare identifier only within the current function and source module.
    fn named(&self, path: &syn::ExprPath) -> Result<Term, SmtError> {
        let Some(segment) = path.path.segments.first() else {
            return Err(SmtError("empty expression path".into()));
        };
        if path.qself.is_some()
            || path.path.segments.len() != 1
            || path.path.leading_colon.is_some()
            || !segment.arguments.is_none()
            || !path.attrs.is_empty()
        {
            return Err(SmtError(
                "unsupported attributed, qualified or generic expression path".into(),
            ));
        }
        let name = segment.ident.to_string();
        if let Some(sort) = self.locals.get(&name) {
            Ok(Term {
                expression: name,
                sort: *sort,
            })
        } else if let Some(value) = self.constants.get(&name) {
            Ok(Term {
                expression: value.to_string(),
                sort: Sort::Unsigned,
            })
        } else {
            Err(SmtError(format!("unknown expression path `{name}`")))
        }
    }

    /// Admit only Boolean or explicitly unsigned integer literals.
    fn literal(literal: &syn::ExprLit) -> Result<Term, SmtError> {
        if !literal.attrs.is_empty() {
            return Err(SmtError("unsupported attributed literal".into()));
        }
        if let Lit::Bool(value) = &literal.lit {
            return Ok(Term {
                expression: value.value.to_string(),
                sort: Sort::Boolean,
            });
        }
        if let Lit::Int(value) = &literal.lit {
            if value.suffix().is_empty() || value.suffix() == "u64" {
                let value: u64 = value
                    .base10_parse()
                    .map_err(|error| SmtError(format!("integer literal exceeds u64: {error}")))?;
                return Ok(Term {
                    expression: value.to_string(),
                    sort: Sort::Unsigned,
                });
            }
        }
        Err(SmtError("unsupported expression literal".into()))
    }

    /// Interpret only the two admitted methods on checked unsigned operands.
    fn method(&self, method: &syn::ExprMethodCall) -> Result<Term, SmtError> {
        if !method.attrs.is_empty() || method.turbofish.is_some() || method.args.len() != 1 {
            return Err(SmtError("unsupported method attributes or arity".into()));
        }
        let receiver = self.unsigned(&method.receiver)?;
        let argument = method
            .args
            .first()
            .ok_or_else(|| SmtError("missing method argument".into()))?;
        let argument = self.unsigned(argument)?;
        let formula = match method.method.to_string().as_str() {
            "min" => minimum(&receiver, &argument),
            "saturating_mul" => {
                minimum(&format!("(* {receiver} {argument})"), &u64::MAX.to_string())
            },
            _ => return Err(SmtError(format!("unsupported method `{}`", method.method))),
        };
        Ok(Term {
            expression: formula,
            sort: Sort::Unsigned,
        })
    }

    /// Admit calls only to the two checked definitions with their exact argument types.
    fn call(&self, call: &syn::ExprCall) -> Result<Term, SmtError> {
        let Expr::Path(callee) = &*call.func else {
            return Err(SmtError("unsupported indirect call".into()));
        };
        if !call.attrs.is_empty() || !callee.attrs.is_empty() || callee.qself.is_some() {
            return Err(SmtError("unsupported attributed or qualified call".into()));
        }
        let (name, signature): (&str, &[Sort]) = if path_is(&callee.path, &["multiply_up_to"]) {
            (
                "multiply_up_to",
                &[Sort::Unsigned, Sort::Unsigned, Sort::Unsigned],
            )
        } else if path_is(&callee.path, &["badness_weight"]) {
            ("badness_weight", &[Sort::Boolean, Sort::Preference])
        } else {
            return Err(SmtError("unsupported called function".into()));
        };
        if call.args.len() != signature.len() {
            return Err(SmtError("translated call has a changed arity".into()));
        }
        let mut arguments = Vec::new();
        for (argument, sort) in call.args.iter().zip(signature) {
            let translated = self.expression(argument)?;
            if translated.sort != *sort {
                return Err(SmtError(
                    "translated call has a changed argument type".into(),
                ));
            }
            arguments.push(translated.expression);
        }
        Ok(Term {
            expression: format!("({name} {})", arguments.join(" ")),
            sort: Sort::Unsigned,
        })
    }

    /// Preserve a Boolean conditional with two unsigned branches.
    fn branch(&self, branch: &syn::ExprIf) -> Result<Term, SmtError> {
        if !branch.attrs.is_empty() {
            return Err(SmtError("unsupported attributed conditional".into()));
        }
        let condition = self.expression(&branch.cond)?;
        let yes = self.block(&branch.then_branch)?;
        let no = branch
            .else_branch
            .as_ref()
            .ok_or_else(|| SmtError("translated if has no else".into()))?;
        let no = self.expression(&no.1)?;
        if condition.sort != Sort::Boolean
            || yes.sort != Sort::Unsigned
            || no.sort != Sort::Unsigned
        {
            return Err(SmtError(
                "translated if has unsupported branch types".into(),
            ));
        }
        Ok(Term {
            expression: format!(
                "(ite {} {} {})",
                condition.expression, yes.expression, no.expression
            ),
            sort: Sort::Unsigned,
        })
    }

    /// Require an expression of the admitted unsigned type.
    fn unsigned(&self, expression: &Expr) -> Result<String, SmtError> {
        let translated = self.expression(expression)?;
        if translated.sort == Sort::Unsigned {
            Ok(translated.expression)
        } else {
            Err(SmtError(
                "unsigned method applied to a non-u64 expression".into(),
            ))
        }
    }

    /// Translate an exhaustive match over the complete two-variant source domain.
    fn preference_match(&self, matched: &syn::ExprMatch) -> Result<Term, SmtError> {
        const PREFERENCE_VARIANT_COUNT: usize = 2;
        let scrutinee = self.expression(&matched.expr)?;
        if scrutinee.sort != Sort::Preference || matched.arms.len() != PREFERENCE_VARIANT_COUNT {
            return Err(SmtError("unsupported preference match domain".into()));
        }
        let mut branches = BTreeMap::new();
        for arm in &matched.arms {
            let Pat::Path(pattern) = &arm.pat else {
                return Err(SmtError("unsupported preference match pattern".into()));
            };
            let variant = ["LeastAdjustment", "EvenTexture"]
                .into_iter()
                .find(|name| {
                    pattern.qself.is_none()
                        && path_is(&pattern.path, &["AdjustmentPreference", name])
                })
                .ok_or_else(|| SmtError("unknown preference match variant".into()))?;
            if !arm.attrs.is_empty() || !pattern.attrs.is_empty() {
                return Err(SmtError("unsupported guarded or attributed match".into()));
            }
            if branches
                .insert(variant, self.unsigned(&arm.body)?)
                .is_some()
            {
                return Err(SmtError("duplicate preference match variant".into()));
            }
        }
        let least = branches
            .get("LeastAdjustment")
            .ok_or_else(|| SmtError("missing least-adjustment branch".into()))?;
        let even = branches
            .get("EvenTexture")
            .ok_or_else(|| SmtError("missing even-texture branch".into()))?;
        Ok(Term {
            expression: format!("(ite {} {even} {least})", scrutinee.expression),
            sort: Sort::Unsigned,
        })
    }
}

/// The minimum of two exact nonnegative integers.
fn minimum(first: &str, second: &str) -> String {
    format!("(ite (< {first} {second}) {first} {second})")
}

/// Refuse a missing, changed or ambiguous solver version.
fn version(report: &str) -> Result<(), SmtError> {
    if report.trim() == format!("Z3 version {Z3_VERSION} - 64 bit") {
        Ok(())
    } else {
        Err(SmtError(format!(
            "expected Z3 {Z3_VERSION}, observed {report:?}"
        )))
    }
}

/// Accept exactly the named queries and their required satisfiability results.
fn report(output: &str) -> Result<(), SmtError> {
    let mut lines = output.lines();
    for (name, expected) in ANSWERS {
        let label = lines.next();
        let answer = lines.next();
        if label != Some(name) || answer != Some(expected) {
            return Err(SmtError(format!(
                "{name}: expected {expected}, observed label {label:?} and answer {answer:?}"
            )));
        }
    }
    if lines.next().is_some() {
        return Err(SmtError("unexpected additional solver output".into()));
    }
    Ok(())
}

/// Run Z3 through the process adapter over an owned scratch input.
fn solve(contract: &Contract, label: &str) -> io::Result<()> {
    let version_output =
        process::program(Path::new("z3"), &[OsStr::new("-version")]).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("Z3 {Z3_VERSION} is required by the smt gate: {error}"),
            )
        })?;
    if !version_output.succeeded() || !version_output.stderr.is_empty() {
        return Err(io::Error::other(format!(
            "z3 -version failed: {}",
            version_output.stderr_text()?
        )));
    }
    version(version_output.stdout_text()?).map_err(io::Error::other)?;
    let scratch = write::Scratch::empty(label)?;
    let input = scratch.path().join("badness.smt2");
    write::file(&input, contract.script.as_bytes())?;
    let time_limit = format!("-T:{SOLVER_SECONDS}");
    let output = process::program(
        Path::new("z3"),
        &[
            OsStr::new("-smt2"),
            OsStr::new(&time_limit),
            input.as_os_str(),
        ],
    )?;
    if !output.succeeded() || !output.stderr.is_empty() {
        return Err(io::Error::other(format!(
            "z3 failed with status {:?}: {}",
            output.code,
            output.stderr_text()?
        )));
    }
    report(output.stdout_text()?).map_err(io::Error::other)
}

/// Check the current source and require a complete pinned solver run.
fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    if let Some(argument) = arguments.first() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("smt takes no arguments, observed `{argument}`"),
        ));
    }
    let root = shared::workspace_root()?;
    let contract = source_contract(&root)?;
    solve(&contract, "smt")?;
    println!(
        "smt: 3 production functions, shortfalls 0..={}, all preference branches, 3 proven obligations and 2 SAT controls under Z3 {Z3_VERSION}",
        contract.maximum
    );
    Ok(Vec::new())
}

fn source_contract(root: &Path) -> io::Result<Contract> {
    core_source_identity(root)?;
    let [cost, arith, style, library, pipeline] =
        SOURCES.map(|path| fs::read_to_string(root.join(path)));
    source_graph(&library?, &pipeline?).map_err(io::Error::other)?;
    Contract::from_sources(&cost?, &arith?, &style?).map_err(io::Error::other)
}

pub(crate) fn core_source_identity(root: &Path) -> io::Result<()> {
    let manifest = root.join("Cargo.toml");
    let metadata = process::cargo(
        root,
        &[
            OsStr::new("metadata"),
            OsStr::new("--no-deps"),
            OsStr::new("--format-version"),
            OsStr::new("1"),
            OsStr::new("--locked"),
            OsStr::new("--manifest-path"),
            manifest.as_os_str(),
        ],
        &[],
    )?;
    if !metadata.succeeded() {
        return Err(io::Error::other(format!(
            "SMT source identity query failed: {}",
            metadata.stderr_text()?.trim()
        )));
    }
    let metadata = Json::parse(metadata.stdout_text()?)
        .map_err(|error| io::Error::other(format!("invalid Cargo metadata: {error:?}")))?;
    source_identity(&metadata, root).map_err(io::Error::other)
}

pub(crate) fn core_module_link(source: &str, name: &str) -> io::Result<()> {
    let file = syntax::parse_file(source).map_err(io::Error::other)?;
    if matches!(name, "pipeline" | "axis" | "arith" | "region") {
        library_attributes(&file).map_err(io::Error::other)?;
    } else if !documentation_only(&file.attrs) {
        return Err(io::Error::other(
            "unsupported parent module inner attributes",
        ));
    }
    external_module(&file, name).map_err(io::Error::other)
}

fn source_identity(metadata: &Json, root: &Path) -> Result<(), SmtError> {
    if !root.is_absolute()
        || metadata
            .get("workspace_root")
            .and_then(Json::as_text)
            .map(Path::new)
            != Some(root)
    {
        return Err(SmtError(
            "Cargo workspace differs from the verified source root".into(),
        ));
    }
    let packages = metadata
        .get("packages")
        .and_then(Json::as_array)
        .ok_or_else(|| SmtError("Cargo metadata names no packages".into()))?;
    let matching: Vec<_> = packages
        .iter()
        .filter(|package| package.get("name").and_then(Json::as_text) == Some("jlreq-core"))
        .collect();
    let [package] = matching.as_slice() else {
        return Err(SmtError(
            "Cargo metadata must name exactly one jlreq-core package".into(),
        ));
    };
    let manifest = root.join("crates/jlreq-core/Cargo.toml");
    if package
        .get("manifest_path")
        .and_then(Json::as_text)
        .map(Path::new)
        != Some(manifest.as_path())
    {
        return Err(SmtError(
            "Cargo package manifest differs from the verified package".into(),
        ));
    }
    let member = package.get("id").and_then(Json::as_text).is_some_and(|id| {
        metadata
            .get("workspace_members")
            .and_then(Json::as_array)
            .is_some_and(|members| {
                members
                    .iter()
                    .filter(|member| member.as_text() == Some(id))
                    .count()
                    == 1
            })
    });
    if !member {
        return Err(SmtError(
            "the verified package must be one Cargo workspace member".into(),
        ));
    }
    library_identity(package, root)
}

fn library_identity(package: &Json, root: &Path) -> Result<(), SmtError> {
    let targets = package
        .get("targets")
        .and_then(Json::as_array)
        .ok_or_else(|| SmtError("Cargo metadata names no package targets".into()))?;
    let libraries: Vec<_> = targets
        .iter()
        .filter(|target| {
            target
                .get("kind")
                .and_then(Json::as_array)
                .is_some_and(|kinds| matches!(kinds, [kind] if kind.as_text() == Some("lib")))
        })
        .collect();
    let [library] = libraries.as_slice() else {
        return Err(SmtError(
            "Cargo metadata must name exactly one jlreq-core library".into(),
        ));
    };
    if library.get("name").and_then(Json::as_text) != Some("jlreq_core") {
        return Err(SmtError(
            "Cargo library target differs from jlreq_core".into(),
        ));
    }
    let expected = root.join(LIBRARY_SOURCE);
    if library
        .get("src_path")
        .and_then(Json::as_text)
        .map(Path::new)
        != Some(expected.as_path())
    {
        return Err(SmtError(
            "Cargo library entrypoint differs from the verified source graph".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Contract, report, solve, source_graph, version};

    const COST: &str = include_str!("../../crates/jlreq-core/src/pipeline/cost.rs");
    const ARITH: &str = include_str!("../../crates/jlreq-core/src/arith.rs");
    const STYLE: &str = include_str!("../../crates/jlreq-core/src/style.rs");
    const LIBRARY: &str = include_str!("../../crates/jlreq-core/src/lib.rs");
    const PIPELINE: &str = include_str!("../../crates/jlreq-core/src/pipeline.rs");

    #[test]
    fn core_module_links_refuse_disabled_or_rebound_parent_files() {
        for (parent, child) in [
            (LIBRARY, "pipeline"),
            (LIBRARY, "region"),
            (PIPELINE, "adjustment"),
        ] {
            super::core_module_link(parent, child).expect("the production parent is unconditional");
            for attribute in [
                "#![cfg(any())]",
                "#![cfg_attr(all(), cfg(any()))]",
                "#![no_implicit_prelude]",
            ] {
                assert!(
                    super::core_module_link(&format!("{attribute}\n{parent}"), child).is_err(),
                    "{attribute}: {child}"
                );
            }
        }
    }

    #[test]
    fn metadata_binds_one_workspace_member_and_its_exact_library_target() {
        let root = if cfg!(windows) {
            "C:/workspace"
        } else {
            "/workspace"
        };
        let source = r#"{"workspace_root":"/workspace","workspace_members":["core-id"],"packages":[{"name":"jlreq-core","id":"core-id","manifest_path":"/workspace/crates/jlreq-core/Cargo.toml","targets":[{"name":"jlreq_core","kind":["lib"],"src_path":"/workspace/crates/jlreq-core/src/lib.rs"}]}]}"#
            .replace("/workspace", root);
        let check = |metadata_text: &str| {
            let metadata =
                crate::conform::Json::parse(metadata_text).expect("metadata fixture parses");
            super::source_identity(&metadata, std::path::Path::new(root))
        };
        check(&source).expect("the declared library is the verified graph");
        for (changed, reason) in [
            (
                source.replace(
                    &format!("\"workspace_root\":\"{root}\""),
                    "\"workspace_root\":\"elsewhere\"",
                ),
                "workspace differs",
            ),
            (
                source.replace("\"name\":\"jlreq-core\"", "\"name\":\"other\""),
                "exactly one jlreq-core package",
            ),
            (
                source.replace("\"packages\":[", "\"packages\":[{\"name\":\"jlreq-core\"},"),
                "exactly one jlreq-core package",
            ),
            (
                source.replace("crates/jlreq-core/Cargo.toml", "other/Cargo.toml"),
                "package manifest differs",
            ),
            (
                source.replace(
                    "\"workspace_members\":[\"core-id\"]",
                    "\"workspace_members\":[]",
                ),
                "one Cargo workspace member",
            ),
            (
                source.replace(
                    "\"workspace_members\":[\"core-id\"]",
                    "\"workspace_members\":[\"core-id\",\"core-id\"]",
                ),
                "one Cargo workspace member",
            ),
            (
                source.replace("\"kind\":[\"lib\"]", "\"kind\":[\"bin\"]"),
                "exactly one jlreq-core library",
            ),
            (
                source.replace("\"targets\":[", "\"targets\":[{\"kind\":[\"lib\"]},"),
                "exactly one jlreq-core library",
            ),
            (
                source.replace("\"name\":\"jlreq_core\"", "\"name\":\"other\""),
                "library target differs",
            ),
            (
                source.replace("src/lib.rs", "alternate.rs"),
                "library entrypoint differs",
            ),
        ] {
            let error = check(&changed).expect_err("changed source identity must fail closed");
            assert!(error.to_string().contains(reason), "{error}");
        }
    }

    #[test]
    fn cargo_entrypoint_drift_is_refused_with_the_old_source_graph_present() {
        let manifest =
            "[package]\nname = \"jlreq-core\"\nversion = \"0.0.0\"\nedition = \"2024\"\n";
        let scratch = crate::write::Scratch::new(
            "smt-entrypoint",
            &[
                (
                    "Cargo.toml",
                    "[workspace]\nmembers = [\"crates/jlreq-core\"]\nresolver = \"3\"\n",
                ),
                (
                    "Cargo.lock",
                    "version = 4\n[[package]]\nname = \"jlreq-core\"\nversion = \"0.0.0\"\n",
                ),
                ("crates/jlreq-core/Cargo.toml", manifest),
                ("crates/jlreq-core/src/lib.rs", LIBRARY),
                ("crates/jlreq-core/src/arith.rs", ARITH),
                ("crates/jlreq-core/src/style.rs", STYLE),
                ("crates/jlreq-core/src/pipeline.rs", PIPELINE),
                ("crates/jlreq-core/src/pipeline/cost.rs", COST),
                (
                    "crates/jlreq-core/alternate.rs",
                    "pub const OTHER_IMPLEMENTATION: bool = true;\n",
                ),
            ],
        )
        .expect("the isolated Cargo workspace exists");
        super::source_contract(scratch.path()).expect("Cargo selects the verified source graph");
        crate::write::file(
            &scratch.path().join("crates/jlreq-core/Cargo.toml"),
            format!("{manifest}\n[lib]\npath = \"alternate.rs\"\n").as_bytes(),
        )
        .expect("the fixture redirects only Cargo's entrypoint");
        let error = super::source_contract(scratch.path())
            .expect_err("a detached old source graph must not be verified");
        assert!(
            error
                .to_string()
                .contains("Cargo library entrypoint differs from the verified source graph"),
            "{error}"
        );
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("crates/jlreq-core/src/lib.rs"))
                .expect("the old root remains present"),
            LIBRARY
        );
    }

    #[test]
    fn production_source_has_a_supported_typed_contract() {
        let contract =
            Contract::from_sources(COST, ARITH, STYLE).expect("the production contract translates");
        assert_eq!(contract.maximum, 720_000);
        source_graph(LIBRARY, PIPELINE).expect("the files are compiled production modules");
    }

    #[test]
    fn redirected_inline_conditional_and_duplicate_modules_are_refused() {
        for changed in [
            LIBRARY.replace("mod arith;", "#[path = \"elsewhere.rs\"] mod arith;"),
            LIBRARY.replace("mod arith;", "mod arith {}"),
            LIBRARY.replace("mod arith;", "#[cfg(test)] mod arith;"),
            LIBRARY.replace("mod arith;", "mod arith; mod arith;"),
            format!("#![cfg(test)]\n{LIBRARY}"),
        ] {
            source_graph(&changed, PIPELINE).expect_err("a changed source graph must be refused");
        }
        let redirected = PIPELINE.replace("mod cost;", "#[path = \"elsewhere.rs\"] mod cost;");
        source_graph(LIBRARY, &redirected).expect_err("a redirected cost module must be refused");
    }

    #[test]
    fn guards_attributes_resolution_changes_and_scalar_aliases_are_refused() {
        for changed in [
            COST.replace(
                "AdjustmentPreference::LeastAdjustment =>",
                "AdjustmentPreference::LeastAdjustment if is_last =>",
            ),
            COST.replace("use crate::arith::", "#[cfg(test)] use crate::arith::"),
            COST.replace("use crate::arith::", "use ::crate::arith::"),
            format!("#![cfg(test)]\n{COST}"),
            COST.replace("use crate::arith::", "type u64 = u32;\nuse crate::arith::"),
            COST.replace("use crate::arith::", "use other::u64;\nuse crate::arith::"),
        ] {
            Contract::from_sources(&changed, ARITH, STYLE)
                .expect_err("unsupported source semantics must be refused");
        }
    }

    #[test]
    #[ignore = "requires pinned Z3; just smt-selftest runs this required check"]
    fn the_solver_proves_production_and_rejects_a_changed_multiplication() {
        let contract =
            Contract::from_sources(COST, ARITH, STYLE).expect("the production contract translates");
        solve(&contract, "smt-production-test")
            .expect("the actual source satisfies every obligation");
        let changed = COST.replace(
            "multiply_up_to(shortfall, shortfall, COST_CEILING)",
            "shortfall",
        );
        let broken = Contract::from_sources(&changed, ARITH, STYLE)
            .expect("the changed expression is supported");
        let error =
            solve(&broken, "smt-mutation-test").expect_err("linear badness violates exactness");
        assert!(
            error.to_string().contains("exact: expected unsat"),
            "{error}"
        );
        assert!(error.to_string().contains("Some(\"sat\")"), "{error}");
    }

    #[test]
    fn unknown_methods_and_changed_signatures_are_refused() {
        let unknown = ARITH.replace("first.saturating_mul(second)", "first.wrapping_mul(second)");
        Contract::from_sources(COST, &unknown, STYLE)
            .expect_err("wrapping multiplication must be refused");
        let signed = COST.replace("shortfall: u64", "shortfall: i64");
        Contract::from_sources(&signed, ARITH, STYLE).expect_err("signed inputs must be refused");
    }

    #[test]
    fn a_new_preference_cannot_escape_the_translated_domain() {
        let changed = STYLE.replace(
            "pub enum AdjustmentPreference {",
            "pub enum AdjustmentPreference { NewPreference,",
        );
        Contract::from_sources(COST, ARITH, &changed)
            .expect_err("a new preference needs a translated domain");
    }

    #[test]
    fn an_arithmetic_constant_cannot_resolve_to_the_cost_modules_constant() {
        let changed = ARITH
            .replace(
                "first.saturating_mul(second).min(ceiling)",
                "first.saturating_mul(second).min(COST_CEILING)",
            )
            .replace(
                "use core::num::",
                "const COST_CEILING: u64 = 1;\nuse core::num::",
            );
        let error = Contract::from_sources(COST, &changed, STYLE)
            .expect_err("arithmetic source cannot read constants from another module");
        assert!(
            error
                .to_string()
                .contains("unknown expression path `COST_CEILING`"),
            "{error}"
        );
    }

    #[test]
    fn the_solver_version_is_present_exact_and_unambiguous() {
        version("Z3 version 5.1.0 - 64 bit\n").expect("the pinned solver");
        for output in [
            "",
            "Z3 version 5.0.0 - 64 bit",
            "Z3 version 5.1.0 - 64 bit\nextra",
        ] {
            version(output).expect_err("missing, wrong or ambiguous version must be refused");
        }
    }

    #[test]
    fn every_expected_solver_answer_is_required() {
        let good = "domain\nsat\nexact\nunsat\nbounded\nunsat\nmonotone\nunsat\ncontrol\nsat\n";
        report(good).expect("all claims and both nonempty controls ran");
        for output in [
            "",
            "unsat",
            "domain\nunsat\nexact\nunsat\nbounded\nunsat\nmonotone\nunsat\ncontrol\nsat\n",
            "domain\nsat\nexact\nunknown\nbounded\nunsat\nmonotone\nunsat\ncontrol\nsat\n",
            "domain\nsat\nexact\nunsat\nbounded\nunsat\nmonotone\nunsat\ncontrol\nunsat\n",
            "(error \"bad input\")",
            "timeout",
        ] {
            report(output)
                .expect_err("incomplete, unknown or failing solver answers must be refused");
        }
    }
}
