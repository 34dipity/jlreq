// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Name the tests that observe each public operation in the all-features build.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::{self, Visit};

use super::source::{Sources, test_build};
use crate::syntax::{constant, same_binding};

type Names = BTreeSet<String>;

#[derive(Default)]
struct Body {
    names: Names,
    observations: Names,
    calls: Names,
    reads: Names,
    bindings: Vec<(String, Option<String>)>,
}

fn identifiers(tokens: TokenStream, names: &mut Names) {
    let mut qualifier = None;
    let mut separator = String::new();
    for token in tokens {
        match token {
            TokenTree::Punct(punct) if matches!(punct.as_char(), ':' | '.') => {
                separator.push(punct.as_char());
                continue;
            },
            TokenTree::Ident(name) if name != "true" && name != "false" => {
                if separator == "." {
                    names.insert(format!(".{name}"));
                }
                if let (Some(prefix), "::") = (&qualifier, separator.as_str()) {
                    names.insert(format!("{prefix}::{name}"));
                }
                names.insert(name.to_string());
                qualifier = Some(name);
            },
            TokenTree::Group(group) => {
                identifiers(group.stream(), names);
                qualifier = None;
            },
            TokenTree::Ident(_) | TokenTree::Punct(_) | TokenTree::Literal(_) => qualifier = None,
        }
        separator.clear();
    }
}

fn initializers<'a>(
    pattern: &syn::Pat,
    value: &'a syn::Expr,
    visit: &mut impl FnMut(&syn::Pat, &'a syn::Expr),
) {
    match (pattern, value) {
        (syn::Pat::Type(typed), _) => initializers(&typed.pat, value, visit),
        (syn::Pat::Paren(group), _) => initializers(&group.pat, value, visit),
        (_, syn::Expr::Paren(group)) => initializers(pattern, &group.expr, visit),
        (syn::Pat::Tuple(bindings), syn::Expr::Tuple(values))
            if bindings.elems.len() == values.elems.len() =>
        {
            for (binding, expr) in bindings.elems.iter().zip(&values.elems) {
                initializers(binding, expr, visit);
            }
        },
        _ => visit(pattern, value),
    }
}

impl Body {
    fn receiver(&self, base: &syn::Expr) -> Option<String> {
        if let Some(receiver) = explicit_receiver(base) {
            return Some(receiver.to_string());
        }
        let syn::Expr::Path(variable) = base else {
            return None;
        };
        let name = variable.path.get_ident()?;
        let (_, receiver) = self.bindings.iter().rev().find(|(key, _)| name == key)?;
        receiver.clone()
    }

    fn bind(&mut self, local: &syn::Local) {
        if !test_build(&local.attrs) {
            return;
        }
        Shadows(&mut self.reads).visit_pat(&local.pat);
        let Some(init) = &local.init else {
            return;
        };
        let mut bindings = Vec::new();
        initializers(&local.pat, &init.expr, &mut |pattern, expr| {
            if let syn::Pat::Ident(binding) = pattern {
                bindings.push((binding.ident.to_string(), self.receiver(expr)));
            }
        });
        self.bindings.extend(bindings);
    }

    fn member(&mut self, base: &syn::Expr, name: &syn::Ident) {
        self.names.insert(name.to_string());
        let key = match self.receiver(base) {
            Some(receiver) => format!("{receiver}::{name}"),
            None => format!(".{name}"),
        };
        self.names.insert(key);
    }

    /// A method can change a receiver that a later assertion reads.
    fn discarded(&self, expr: &syn::Expr) -> bool {
        if let syn::Expr::MethodCall(call) = expr {
            if matches!(
                call.method.to_string().as_str(),
                "unwrap" | "expect" | "unwrap_err" | "expect_err"
            ) {
                return false;
            }
            let mut receiver = Self::default();
            receiver.visit_expr(&call.receiver);
            return receiver.reads.is_disjoint(&self.reads);
        }
        let syn::Expr::Call(call) = expr else {
            return false;
        };
        let syn::Expr::Path(path) = &*call.func else {
            return false;
        };
        path.path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "drop")
    }

    /// Walk backwards so each read reaches only the nearest binding in scope.
    fn reads_binding(&mut self, pattern: &syn::Pat) -> bool {
        let syn::Pat::Ident(binding) = pattern else {
            return !matches!(pattern, syn::Pat::Wild(_));
        };
        self.reads.remove(&binding.ident.to_string())
    }

    fn operands(&mut self, invocation: &syn::Macro, operands: usize) {
        let Ok(expressions) = invocation.parse_body_with(
            syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated,
        ) else {
            return;
        };
        let mut pair = expressions.iter();
        if operands == 2
            && pair
                .next()
                .zip(pair.next())
                .is_some_and(|(left, right)| same_binding(left, right))
        {
            return;
        }
        let mut checked = Self {
            bindings: self.bindings.clone(),
            ..Self::default()
        };
        for expression in expressions.iter().take(operands) {
            checked.visit_expr(expression);
        }
        self.observations.extend(checked.names.iter().cloned());
        self.names.extend(checked.names);
        self.calls.extend(checked.calls);
        self.reads.extend(checked.reads);
    }
}

struct Shadows<'a>(&'a mut Names);

impl Visit<'_> for Shadows<'_> {
    fn visit_pat_ident(&mut self, binding: &syn::PatIdent) {
        self.0.remove(&binding.ident.to_string());
        visit::visit_pat_ident(self, binding);
    }
}

fn explicit_receiver(expression: &syn::Expr) -> Option<&syn::Ident> {
    if let syn::Expr::Paren(group) = expression {
        return explicit_receiver(&group.expr);
    }
    if let syn::Expr::Reference(reference) = expression {
        return explicit_receiver(&reference.expr);
    }
    if let syn::Expr::Call(call) = expression {
        let syn::Expr::Path(constructor) = call.func.as_ref() else {
            return None;
        };
        let mut segments = constructor.path.segments.iter().rev();
        if segments.next()?.ident != "new" {
            return None;
        }
        return Some(&segments.next()?.ident);
    }
    let (syn::Expr::Path(syn::ExprPath { path, .. })
    | syn::Expr::Struct(syn::ExprStruct { path, .. })) = expression
    else {
        return None;
    };
    let mut segments = path.segments.iter().rev();
    let name = &segments.next()?.ident;
    if let Some(parent) = segments.next()
        && parent.ident.to_string().starts_with(char::is_uppercase)
    {
        return Some(&parent.ident);
    }
    name.to_string()
        .starts_with(char::is_uppercase)
        .then_some(name)
}

impl Visit<'_> for Body {
    fn visit_item(&mut self, _: &syn::Item) {}

    fn visit_block(&mut self, block: &syn::Block) {
        let outer = self.reads.clone();
        let mut scopes = Vec::new();
        for statement in &block.stmts {
            scopes.push(self.bindings.len());
            if let syn::Stmt::Local(local) = statement {
                self.bind(local);
            }
        }
        for (statement, scope) in block.stmts.iter().zip(scopes).rev() {
            self.bindings.truncate(scope);
            self.visit_stmt(statement);
        }
        self.reads.extend(outer);
    }

    fn visit_stmt(&mut self, statement: &syn::Stmt) {
        if let syn::Stmt::Expr(expr, Some(_)) = statement
            && self.discarded(expr)
        {
            return;
        }
        visit::visit_stmt(self, statement);
    }

    fn visit_expr_path(&mut self, path: &syn::ExprPath) {
        if let Some(name) = path.path.get_ident() {
            self.reads.insert(name.to_string());
        }
        visit::visit_expr_path(self, path);
    }

    fn visit_local(&mut self, local: &syn::Local) {
        if !test_build(&local.attrs) {
            return;
        }
        let Some(init) = &local.init else {
            self.reads_binding(&local.pat);
            return;
        };
        if init.diverge.is_some() {
            visit::visit_local(self, local);
            return;
        }
        let mut live = Vec::new();
        initializers(&local.pat, &init.expr, &mut |pattern, expr| {
            if self.reads_binding(pattern) {
                live.push(expr);
            }
        });
        for expr in live {
            self.visit_expr(expr);
        }
    }

    fn visit_path(&mut self, path: &syn::Path) {
        for (parent, child) in path.segments.iter().zip(path.segments.iter().skip(1)) {
            self.names
                .insert(format!("{}::{}", parent.ident, child.ident));
        }
        self.names.extend(
            path.segments
                .iter()
                .map(|segment| segment.ident.to_string()),
        );
        visit::visit_path(self, path);
    }

    fn visit_stmt_macro(&mut self, statement: &syn::StmtMacro) {
        if test_build(&statement.attrs) {
            self.visit_macro(&statement.mac);
        }
    }

    fn visit_expr_binary(&mut self, expr: &syn::ExprBinary) {
        if matches!(
            expr.op,
            syn::BinOp::Eq(_)
                | syn::BinOp::Le(_)
                | syn::BinOp::Ge(_)
                | syn::BinOp::Ne(_)
                | syn::BinOp::Lt(_)
                | syn::BinOp::Gt(_)
        ) && same_binding(&expr.left, &expr.right)
        {
            return;
        }
        let value = matches!(expr.op, syn::BinOp::Or(_));
        if !(value || matches!(expr.op, syn::BinOp::And(_)))
            || !(constant(&expr.left, value) || constant(&expr.right, value))
        {
            visit::visit_expr_binary(self, expr);
        }
    }

    fn visit_expr_if(&mut self, branch: &syn::ExprIf) {
        if !test_build(&branch.attrs) {
            return;
        }
        if constant(&branch.cond, true) {
            self.visit_block(&branch.then_branch);
        } else if constant(&branch.cond, false) {
            if let Some((_, other)) = &branch.else_branch {
                self.visit_expr(other);
            }
        } else {
            visit::visit_expr_if(self, branch);
        }
    }

    fn visit_expr_method_call(&mut self, call: &syn::ExprMethodCall) {
        self.member(&call.receiver, &call.method);
        visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_field(&mut self, field: &syn::ExprField) {
        if let syn::Member::Named(name) = &field.member {
            self.member(&field.base, name);
        }
        visit::visit_expr_field(self, field);
    }

    fn visit_expr_call(&mut self, call: &syn::ExprCall) {
        if let syn::Expr::Path(path) = &*call.func
            && path.qself.is_none()
            && path.path.leading_colon.is_none()
            && path.path.segments.len() == 1
            && let Some(segment) = path.path.segments.first()
        {
            self.calls.insert(segment.ident.to_string());
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_macro(&mut self, invocation: &syn::Macro) {
        let Some(name) = invocation.path.segments.last() else {
            return;
        };
        let kind = name.ident.to_string();
        match kind.as_str() {
            "stringify" | "format_args" | "format" | "println" | "eprintln" => return,
            "assert" | "check" | "ensure" => return self.operands(invocation, 1),
            "assert_eq" | "assert_ne" | "check_eq" | "ensure_eq" | "ensure_ne" => {
                return self.operands(invocation, 2);
            },
            _ => {},
        }
        let mut names = Names::new();
        identifiers(invocation.tokens.clone(), &mut names);
        self.reads.extend(names.iter().cloned());
        self.calls.extend(names.iter().cloned());
        self.names.extend(names);
    }
}

fn is_test(function: &syn::ItemFn) -> bool {
    function
        .attrs
        .iter()
        .any(|attr| attr.path().is_ident("test"))
}

fn checked_names(mut body: Body, helpers: &BTreeMap<String, Body>) -> Option<Names> {
    let mut visited = Names::new();
    while let Some(call) = body.calls.pop_first() {
        let Some(helper) = helpers.get(&call) else {
            continue;
        };
        if visited.insert(call) {
            body.names.extend(helper.names.iter().cloned());
            body.observations
                .extend(helper.observations.iter().cloned());
            body.calls.extend(helper.calls.iter().cloned());
        }
    }
    (!body.observations.is_empty()).then_some(body.names)
}

fn module(prefix: &str, items: &[syn::Item], checks: &mut BTreeMap<String, Names>) {
    if !items
        .iter()
        .any(|item| matches!(item, syn::Item::Fn(function) if is_test(function)))
    {
        return;
    }
    let mut helpers = BTreeMap::new();
    let mut tests = BTreeMap::new();
    for item in items {
        let syn::Item::Fn(function) = item else {
            continue;
        };
        if !test_build(&function.attrs) {
            continue;
        }
        let is_test = is_test(function);
        if !is_test && prefix.ends_with("/lib#") {
            continue;
        }
        let mut body = Body::default();
        body.visit_signature(&function.sig);
        body.visit_block(&function.block);
        let functions = if is_test { &mut tests } else { &mut helpers };
        functions.insert(function.sig.ident.to_string(), body);
    }
    for (name, body) in tests {
        if let Some(names) = checked_names(body, &helpers) {
            checks.insert(format!("{prefix}{name}"), names);
        }
    }
}

pub(super) struct Checks(BTreeMap<String, Names>);

impl Checks {
    pub(super) fn read(sources: &Sources) -> io::Result<Self> {
        let mut checks = BTreeMap::new();
        sources.tests(&mut |prefix, items| module(prefix, items, &mut checks))?;
        Ok(Self(checks))
    }

    pub(super) fn aliases(&mut self, receivers: &BTreeSet<String>) {
        for names in self.0.values_mut() {
            let mut extra = Names::new();
            for (parent, member) in names.iter().filter_map(|name| name.split_once("::")) {
                if receivers.contains(parent) {
                    extra.extend(receivers.iter().map(|name| format!("{name}::{member}")));
                }
            }
            names.append(&mut extra);
        }
    }

    pub(super) fn observes(&self, test: &str, path: &str, member: &str) -> bool {
        let Some(names) = self.0.get(test) else {
            return false;
        };
        let Some((module, name)) = path.rsplit_once("::") else {
            return false;
        };
        if member == super::operations::WHOLE_ITEM {
            return module
                .rsplit("::")
                .next()
                .is_some_and(|parent| names.contains(&format!("{parent}::{name}")));
        }
        names.contains(&format!("{name}::{member}"))
            || (!member.starts_with(char::is_uppercase) && names.contains(&format!(".{member}")))
    }
}

#[cfg(test)]
mod tests {
    use super::{Checks, module};
    use std::collections::BTreeMap;

    /// Whether the test `width` observes a member of `jlreq::Existing`, whose method call `CALL` abbreviates.
    fn observes(source: &str, member: &str) -> bool {
        let source = source.replace("CALL", "jlreq::Existing.units()");
        let file: syn::File = syn::parse_str(&source).expect(&source);
        let mut checks = BTreeMap::new();
        module("contract#", &file.items, &mut checks);
        Checks(checks).observes("contract#width", "jlreq::Existing", member)
    }

    fn width(body: &str) -> String {
        format!("#[test] fn width() {{ {body} }}")
    }

    #[test]
    fn an_assertion_observes_the_values_that_reach_it() {
        for source in [
            width("assert_eq!(CALL, 7);"),
            width("let value: u8 = CALL; let (width, _) = (value, 1); assert_eq!(width, 7);"),
            width("let x = jlreq::Existing; assert_eq!(x.units(), 7);"),
            width("if true { assert!(CALL == 7); }"),
            format!(
                "fn measure() -> u8 {{ CALL }} {}",
                width("assert_eq!(measure(), 7);")
            ),
        ] {
            assert!(observes(&source, "units"), "{source}");
        }
        let built = width("assert_eq!(jlreq::Existing::new().units(), 7);");
        assert!(observes(&built, "new") && observes(&built, "units"));
    }

    #[test]
    fn a_test_that_does_not_run_observes_nothing() {
        for source in [
            "#[test] fn removed() { assert_eq!(CALL, 7); }",
            "#[test] #[ignore] fn width() { assert_eq!(CALL, 7); }",
            "#[cfg(any())] #[test] fn width() { assert_eq!(CALL, 7); }",
            "fn width() { assert_eq!(CALL, 7); }",
        ] {
            assert!(!observes(source, "units"), "{source}");
        }
    }

    #[test]
    fn a_value_that_reaches_no_assertion_is_not_observed() {
        for body in [
            r#"assert_eq!("CALL", "unrelated");"#,
            "let _ = CALL; assert!(true);",
            "let x = 1; { let x = CALL; } assert_eq!(x, 1);",
            "let x = 1; { let x: u8 = CALL; } assert_eq!(x, 1);",
            "let x = 1; { let (x, _) = (CALL, 2); } assert_eq!(x, 1);",
            "let x = 1; { let x = jlreq::Existing; x.units(); } assert_eq!(x, 1);",
            "CALL; let x = 1; assert_eq!(x, 1);",
            "let _x = jlreq::Existing; _x.units(); let y = 1; assert_eq!(y, 1);",
            "let x = CALL; drop(x); let y = 1; assert_eq!(y, 1);",
            "let x = CALL; core::mem::drop(x); let y = 1; assert_eq!(y, 1);",
            "let unused: u8 = CALL; let x = 1; assert_eq!(x, 1);",
            "let (unused, _) = (CALL, 1); let x = 1; assert_eq!(x, 1);",
            "let (unused, x) = (CALL, 1); assert_eq!(x, 1);",
            "let (_unused, (x, _)) = (0, (1, CALL)); assert_eq!(x, 1);",
            "let value = CALL; let unused = value; let x = 1; assert_eq!(x, 1);",
            "let value = CALL; let value = 1; assert_eq!(value, 1);",
            r#"let x = 1; assert_eq!(x, 1, "{}", CALL);"#,
            r#"let x = 1; assert!(x > 0, "{}", CALL);"#,
        ] {
            assert!(!observes(&width(body), "units"), "{body}");
        }
        let helper = "fn measure() -> u8 { CALL }";
        let body = width("let unused = measure(); let x = 1; assert_eq!(x, 1);");
        assert!(!observes(&format!("{helper} {body}"), "units"));
    }

    #[test]
    fn an_assertion_that_cannot_fail_observes_nothing() {
        for body in [
            "let x = CALL; assert_eq!(x, x);",
            "let x = CALL; assert_eq!((x), x);",
            "let x = CALL; assert!(x == x);",
            "let x = CALL; assert!(x <= x);",
            "assert!(true || CALL == 7);",
            "assert!(!(false && CALL == 7));",
            "let x = CALL; assert!((x == 7) || true);",
            "let x = 1; assert!((x == 1) && (true || CALL == 7));",
            "let x = 1; if (false && CALL == 7) || !true { assert!(false); } assert_eq!(x, 1);",
            "let x = 1; #[cfg(any())] assert_eq!(CALL, 7); assert_eq!(x, 1);",
            "let x = 1; if false { assert_eq!(CALL, 7); } assert_eq!(x, 1);",
            "let x = 1; if !(false || true) { assert_eq!(CALL, 7); } assert_eq!(x, 1);",
        ] {
            assert!(!observes(&width(body), "units"), "{body}");
        }
    }

    #[test]
    fn another_type_observes_no_member_of_the_public_one() {
        let other =
            "struct Other; impl Other { fn new() -> Self { Self } fn units(self) -> u8 { 7 } }";
        for (body, member) in [
            ("assert_eq!(Other::new().units(), 7);", "new"),
            ("assert_eq!(Other::units(Other::new()), 7);", "units"),
            ("assert_eq!(Other.units(), 7);", "units"),
            ("let x = Other; assert_eq!(x.units(), 7);", "units"),
            (
                "let x = jlreq::Existing; let x = Other; assert_eq!(x.units(), 7);",
                "units",
            ),
            (
                "let x = Other; { let x = jlreq::Existing; } assert_eq!(x.units(), 7);",
                "units",
            ),
        ] {
            let source = format!("{other} {}", width(body));
            assert!(!observes(&source, member), "{source}");
        }
    }
}
