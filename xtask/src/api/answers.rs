// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::ops::Range;

use syn::spanned::Spanned as _;

use super::Direction;

struct Replacement {
    range: Range<usize>,
    expression: String,
}

pub(super) fn expand(source: &str, direction: Direction) -> String {
    let Ok(file) = crate::syntax::parse_file(source) else {
        return source.to_owned();
    };
    let bom = if source.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let Some(prefix) = bom.checked_add(file.shebang.as_ref().map_or(0, String::len)) else {
        return source.to_owned();
    };
    let replacements = match direction {
        Direction::Writes => writer_routes(&file),
        Direction::Reads => reader_routes(&file),
    };
    let Some(mut replacements) = replacements else {
        return source.to_owned();
    };
    replacements.sort_by_key(|replacement| replacement.range.start);
    let mut expanded = source.to_owned();
    for replacement in replacements.into_iter().rev() {
        let Some(range) = source_range(replacement.range, prefix) else {
            return source.to_owned();
        };
        if expanded.get(range.clone()).is_none() {
            return source.to_owned();
        }
        expanded.replace_range(range, &replacement.expression);
    }
    expanded
}

fn source_range(range: Range<usize>, prefix: usize) -> Option<Range<usize>> {
    if range.is_empty() {
        return None;
    }
    Some(range.start.checked_add(prefix)?..range.end.checked_add(prefix)?)
}

fn method<'a>(file: &'a syn::File, owner: &str, name: &str) -> Option<&'a syn::ImplItemFn> {
    file.items.iter().find_map(|item| {
        let syn::Item::Impl(implementation) = item else {
            return None;
        };
        let syn::Type::Path(target) = implementation.self_ty.as_ref() else {
            return None;
        };
        if implementation.trait_.is_some() || !target.path.is_ident(owner) {
            return None;
        }
        implementation.items.iter().find_map(|associated| {
            let syn::ImplItem::Fn(method) = associated else {
                return None;
            };
            (method.sig.ident == name).then_some(method)
        })
    })
}

const fn single_expression(block: &syn::Block) -> Option<&syn::Expr> {
    let [syn::Stmt::Expr(expression, _)] = block.stmts.as_slice() else {
        return None;
    };
    Some(expression)
}

fn member_chain(expression: &syn::Expr) -> Option<Vec<String>> {
    if named(expression, "self") {
        return Some(vec!["self".to_owned()]);
    }
    if let syn::Expr::Field(field) = expression {
        let syn::Member::Named(member) = &field.member else {
            return None;
        };
        let mut chain = member_chain(&field.base)?;
        chain.push(member.to_string());
        return Some(chain);
    }
    None
}

fn field_owner<'a>(file: &'a syn::File, name: &str) -> Option<&'a syn::Ident> {
    let fields = file.items.iter().find_map(|item| {
        let syn::Item::Struct(structure) = item else {
            return None;
        };
        (structure.ident == "Style").then_some(&structure.fields)
    })?;
    let field = fields
        .iter()
        .find(|field| field.ident.as_ref().is_some_and(|ident| ident == name))?;
    let syn::Type::Path(path) = &field.ty else {
        return None;
    };
    path.path.get_ident()
}

fn writer_routes(file: &syn::File) -> Option<Vec<Replacement>> {
    let Some(writer) = method(file, "Style", "answers") else {
        return Some(Vec::new());
    };
    let syn::Expr::Array(array) = single_expression(&writer.block)? else {
        return None;
    };
    let mut replacements = Vec::new();
    for entry in &array.elems {
        let syn::Expr::Tuple(tuple) = entry else {
            return None;
        };
        let elements = tuple.elems.iter().collect::<Vec<_>>();
        let [_, expression] = elements.as_slice() else {
            return None;
        };
        let syn::Expr::MethodCall(call) = expression else {
            continue;
        };
        if call.method != "answer" || !call.args.is_empty() || call.turbofish.is_some() {
            return None;
        }
        let chain = member_chain(&call.receiver)?;
        let [receiver, field] = chain.as_slice() else {
            return None;
        };
        if receiver != "self" {
            return None;
        }
        let owner = field_owner(file, field)?.to_string();
        let pairs = checked_pairs(file, &owner)?;
        let mut arms = String::new();
        for (variant, answer) in &pairs {
            if writeln!(arms, "{owner}::{variant} => {answer:?},").is_err() {
                return None;
            }
        }
        replacements.push(Replacement {
            range: call.span().byte_range(),
            expression: format!("match self.{field} {{\n{arms}}}"),
        });
    }
    Some(replacements)
}

fn reader_routes(file: &syn::File) -> Option<Vec<Replacement>> {
    let Some(reader) = method(file, "StyleBuilder", "answer") else {
        return Some(Vec::new());
    };
    let Some(syn::Stmt::Expr(syn::Expr::Match(questions), _)) = reader.block.stmts.first() else {
        return None;
    };
    let mut replacements = Vec::new();
    for arm in &questions.arms {
        if matches!(arm.pat, syn::Pat::Wild(_)) {
            continue;
        }
        let syn::Expr::Block(block) = arm.body.as_ref() else {
            return None;
        };
        let syn::Expr::Assign(assignment) = single_expression(&block.block)? else {
            return None;
        };
        if matches!(assignment.right.as_ref(), syn::Expr::Match(_)) {
            continue;
        }
        let syn::Expr::Try(attempt) = assignment.right.as_ref() else {
            return None;
        };
        let syn::Expr::Call(call) = attempt.expr.as_ref() else {
            return None;
        };
        let syn::Expr::Path(function) = call.func.as_ref() else {
            return None;
        };
        let path = function
            .path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect::<Vec<_>>();
        let [owner, helper] = path.as_slice() else {
            return None;
        };
        if helper != "parse_answer"
            || call.args.len() != 1
            || !call
                .args
                .first()
                .is_some_and(|argument| named(argument, "answer"))
        {
            return None;
        }
        let chain = member_chain(&assignment.left)?;
        let [receiver, style, field] = chain.as_slice() else {
            return None;
        };
        if receiver != "self" || style != "style" || field_owner(file, field)? != owner {
            return None;
        }
        let pairs = checked_pairs(file, owner)?;
        let mut arms = String::new();
        for (variant, answer) in &pairs {
            if writeln!(arms, "{answer:?} => {owner}::{variant},").is_err() {
                return None;
            }
        }
        replacements.push(Replacement {
            range: attempt.span().byte_range(),
            expression: format!("match answer {{\n{arms}}}"),
        });
    }
    Some(replacements)
}

fn named(expression: &syn::Expr, expected: &str) -> bool {
    matches!(expression, syn::Expr::Path(path) if path.path.is_ident(expected))
}

fn checked_pairs(file: &syn::File, owner: &str) -> Option<Vec<(String, String)>> {
    let writer = helper_pairs(method(file, owner, "answer")?, Direction::Writes)?;
    let reader = helper_pairs(method(file, owner, "parse_answer")?, Direction::Reads)?;
    let variants = file.items.iter().find_map(|item| {
        let syn::Item::Enum(enumeration) = item else {
            return None;
        };
        (enumeration.ident == owner).then(|| {
            enumeration
                .variants
                .iter()
                .map(|variant| variant.ident.to_string())
                .collect::<BTreeSet<_>>()
        })
    })?;
    let covered = writer
        .iter()
        .map(|(variant, _)| variant.clone())
        .collect::<BTreeSet<_>>();
    (writer == reader && covered == variants && writer.len() == covered.len()).then_some(writer)
}

fn helper_pairs(method: &syn::ImplItemFn, direction: Direction) -> Option<Vec<(String, String)>> {
    let syn::Expr::Match(choices) = single_expression(&method.block)? else {
        return None;
    };
    let input = match direction {
        Direction::Writes => "self",
        Direction::Reads => "answer",
    };
    if !named(&choices.expr, input) {
        return None;
    }
    let mut pairs = Vec::new();
    let mut refuses_unknown = false;
    for arm in &choices.arms {
        if matches!(arm.pat, syn::Pat::Wild(_)) {
            if direction != Direction::Reads || !unknown_answer(&arm.body) {
                return None;
            }
            refuses_unknown = true;
            continue;
        }
        let pair = match direction {
            Direction::Writes => {
                let syn::Pat::Path(path) = &arm.pat else {
                    return None;
                };
                (variant(&path.path)?, string_literal(&arm.body)?)
            },
            Direction::Reads => {
                let syn::Pat::Lit(literal) = &arm.pat else {
                    return None;
                };
                let syn::Lit::Str(answer) = &literal.lit else {
                    return None;
                };
                let syn::Expr::Call(call) = arm.body.as_ref() else {
                    return None;
                };
                if !named(&call.func, "Ok") || call.args.len() != 1 {
                    return None;
                }
                let syn::Expr::Path(path) = call.args.first()? else {
                    return None;
                };
                (variant(&path.path)?, answer.value())
            },
        };
        pairs.push(pair);
    }
    (direction == Direction::Writes || refuses_unknown).then_some(pairs)
}

fn variant(path: &syn::Path) -> Option<String> {
    let segments = path.segments.iter().collect::<Vec<_>>();
    let [owner, variant] = segments.as_slice() else {
        return None;
    };
    (owner.ident == "Self").then(|| variant.ident.to_string())
}

fn string_literal(expression: &syn::Expr) -> Option<String> {
    let syn::Expr::Lit(literal) = expression else {
        return None;
    };
    let syn::Lit::Str(text) = &literal.lit else {
        return None;
    };
    Some(text.value())
}

fn unknown_answer(expression: &syn::Expr) -> bool {
    let syn::Expr::Call(call) = expression else {
        return false;
    };
    if !named(&call.func, "Err") || call.args.len() != 1 {
        return false;
    }
    let Some(syn::Expr::Path(path)) = call.args.first() else {
        return false;
    };
    let segments = path.path.segments.iter().collect::<Vec<_>>();
    matches!(segments.as_slice(), [owner, constant] if owner.ident == "StyleError" && constant.ident == "UNKNOWN_ANSWER")
}

#[cfg(test)]
mod tests {
    use super::super::{Direction, policy};
    use super::{expand, source_range};

    const SOUND: &str = r#"
pub enum Choice { Loose, Strict }
pub struct Style { choice: Choice }
pub struct StyleBuilder { style: Style }
pub struct StyleError;
impl Choice {
    const fn answer(self) -> &'static str {
        match self { Self::Loose => "loose", Self::Strict => "strict" }
    }
    fn parse_answer(answer: &str) -> Result<Self, StyleError> {
        match answer {
            "loose" => Ok(Self::Loose), "strict" => Ok(Self::Strict),
            _ => Err(StyleError::UNKNOWN_ANSWER),
        }
    }
}
impl Style {
    pub const fn answers(&self) -> [(&'static str, &'static str); 1] {
        [("kinsoku.level", self.choice.answer())]
    }
}
impl StyleBuilder {
    pub fn answer(mut self, question: &str, answer: &str) -> Result<Self, StyleError> {
        match question {
            "kinsoku.level" => { self.style.choice = Choice::parse_answer(answer)?; },
            _ => return Err(StyleError::UNKNOWN_QUESTION),
        }
        Ok(self)
    }
}
"#;

    fn violations(source: &str) -> Vec<String> {
        let answers = ["loose", "strict"].map(str::to_owned).to_vec();
        policy::names(source, &[("kinsoku.level".to_owned(), answers)].into())
    }

    #[test]
    fn both_tables_publish_the_recorded_names() {
        let inline = SOUND
            .replace(
                "self.choice.answer()",
                "match self.choice {\nChoice::Loose => \"loose\",\nChoice::Strict => \"strict\",\n}",
            )
            .replace(
                "Choice::parse_answer(answer)?",
                "match answer {\n\"loose\" => Choice::Loose,\n\"strict\" => Choice::Strict,\n_ => return Err(E),\n}",
            );
        assert_eq!(violations(&inline), [""; 0]);
        let drifted = inline.replace("Strict => \"strict\"", "Strict => \"stricter\"");
        let [writer] = &*violations(&drifted) else {
            panic!("{:?}", violations(&drifted));
        };
        assert!(writer.contains("Style::answers") && writer.contains("stricter"));
        assert_eq!(violations(&inline.replace(".level", ".levels")).len(), 4);
        assert_eq!(violations("").len(), 2);
    }

    #[test]
    fn literal_helpers_are_read_through_the_field_and_enum_owner() {
        assert!(violations(SOUND).is_empty(), "{:?}", violations(SOUND));
        for (before, after) in [
            ("choice: Choice", "choice: Decoy"),
            ("impl Choice", "impl Decoy"),
            (
                "Choice::parse_answer(answer)",
                "Decoy::parse_answer(answer)",
            ),
            ("self.choice.answer()", "self.other.answer()"),
            ("self.style.choice =", "self.style.other ="),
        ] {
            let changed = SOUND.replace(before, after);
            assert!(
                !violations(&changed).is_empty(),
                "accepted {before} => {after}"
            );
        }
    }

    #[test]
    fn unavailable_or_overflowing_source_spans_cannot_become_insertions() {
        assert_eq!(source_range(0..0, 0), None);
        assert_eq!(source_range(1..2, usize::MAX), None);
        assert_eq!(source_range(4..8, 3), Some(7..11));
    }

    #[test]
    fn native_source_replacements_preserve_prefixes_and_call_formatting() {
        for prefix in [
            "",
            "// あ\n",
            "\u{feff}",
            "#!/usr/bin/rustc\n",
            "\u{feff}#!/usr/bin/rustc\n",
        ] {
            for (writer, reader) in [
                ("self.choice.answer()", "Choice::parse_answer(answer)?"),
                (
                    "self.choice . answer ()",
                    "Choice :: parse_answer (answer) ?",
                ),
                (
                    "self.choice\n . answer\n ()",
                    "Choice\n :: parse_answer\n (answer)\n ?",
                ),
            ] {
                let source = format!(
                    "{prefix}{}",
                    SOUND
                        .replace("self.choice.answer()", writer)
                        .replace("Choice::parse_answer(answer)?", reader)
                );
                for direction in [Direction::Writes, Direction::Reads] {
                    let route = match direction {
                        Direction::Writes => "writer",
                        Direction::Reads => "reader",
                    };
                    let expanded = expand(&source, direction);
                    assert_ne!(expanded, source, "{route}: native span was not replaced");
                    assert!(
                        crate::syntax::parse_file(&expanded).is_ok(),
                        "{route}: {expanded}"
                    );
                }
                assert!(violations(&source).is_empty(), "{:?}", violations(&source));
            }
        }
    }

    #[test]
    fn drifted_or_nonliteral_helpers_cannot_close_a_question() {
        for (before, after) in [
            ("Self::Strict => \"strict\"", "Self::Strict => \"stricter\""),
            (
                "\"strict\" => Ok(Self::Strict)",
                "\"strict\" => Ok(Self::Loose)",
            ),
            ("Self::Strict => \"strict\"", "Self::Strict => dynamic()"),
            ("Err(StyleError::UNKNOWN_ANSWER)", "Ok(Self::Loose)"),
            ("Self::Strict => \"strict\"", "_ => \"strict\""),
        ] {
            let changed = SOUND.replace(before, after);
            assert!(
                !violations(&changed).is_empty(),
                "accepted {before} => {after}"
            );
        }
        let reformatted = SOUND.replace("Self::Strict =>", "Self::Strict\n =>");
        assert!(
            violations(&reformatted).is_empty(),
            "{:?}",
            violations(&reformatted)
        );
    }
}
