// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lean source under `proofs/lean`, read for what the `lean` gate holds it to.
//!
//! The lexer of the `comments` gate says where a source's comments and literals lie, and every check here reads the code that is left, so a word is refused where it is code and never where it is prose or a string.
//! A word is a run of the characters a Lean name is made of, dots included, and a word refused by name is refused wherever it is a component of one: `decide +native` holds the word `native`, and `Lean.ofReduceBool` the word `ofReduceBool`.
//! A `#` command is refused whatever follows its `#`, so `#eval!` is refused as surely as `#eval`, and a refused word is written as a name literal only in the one file [`EXCEPTIONS`] names it for.
//!
//! A theorem is found at every `theorem` keyword, and named by the `namespace` scopes around it.
//! Its statement is everything between its name and the first `:=` outside brackets, with every run of whitespace made one space; a line that starts at the first column before that `:=` is the next command, and leaves the theorem with no statement the gate can read.
//! A definition is found at every `def` keyword and named the same way, with the words it uses: every word from its name to the next line that starts at the first column.
//! A string literal is read with the words that follow it up to the bracket that closes around it, which is how the gate finds what the oracle computes a vector file from: `("half_rounded_up", halfRoundedUpVectors)`.

use std::ops::Range;

use crate::comments;

/// Which part of the Lean package a source belongs to, which decides what it may import and which words it may write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Part {
    /// The library: `Jlreq.lean` and everything under `Jlreq/`, whose theorems are the ones exported.
    Library,
    /// `Audit.lean`, the executable that lists every exported theorem with its axioms.
    Audit,
    /// `Oracle.lean` and everything under `Oracle/`, the executable that writes the vectors.
    Oracle,
}

impl Part {
    /// The part of the package the file at `path` is, or `None` for a file that is none of the three.
    pub(super) fn of(path: &str) -> Option<Self> {
        let inside = path.strip_prefix("proofs/lean/")?;
        if inside == "Jlreq.lean" || inside.starts_with("Jlreq/") {
            Some(Self::Library)
        } else if inside == "Audit.lean" {
            Some(Self::Audit)
        } else if inside == "Oracle.lean" || inside.starts_with("Oracle/") {
            Some(Self::Oracle)
        } else {
            None
        }
    }

    /// The module roots a source of this part may import: Lean's own libraries, and the package's.
    ///
    /// Only the audit reads the compiler's environment, so only the audit imports `Lean`.
    pub(super) const fn imports(self) -> &'static [&'static str] {
        match self {
            Self::Library => &["Init", "Std", "Jlreq"],
            Self::Audit => &["Init", "Std", "Lean", "Jlreq"],
            Self::Oracle => &["Init", "Std", "Jlreq", "Oracle"],
        }
    }

    /// Why this part may perform input and output, or `None` for the library, which may not.
    pub(super) const fn effects(self) -> Option<&'static str> {
        match self {
            Self::Library => None,
            Self::Audit => Some(
                "the audit imports the library's build from disk and prints its report, which is what it is for",
            ),
            Self::Oracle => Some("the oracle writes the vector files, which is what it is for"),
        }
    }
}

/// What a notation would let in.
const NOTATION: &str = "a notation, which can change what a statement means";

/// What an instance would let in.
const INSTANCE: &str = "an instance, which can change what a statement means";

/// Every word refused in every source, with what writing it would let in.
///
/// A notation, an instance and an attribute are refused because each can change what the same text elaborates to: a statement whose text the catalogue froze could come to mean something else.
/// The type the audit prints, which the catalogue freezes as well, would show the change; refusing the words means no source gets that far.
/// A theorem may still derive an instance with `deriving`, which names none of them.
const REFUSED: [(&str, &str); 41] = [
    ("sorry", "an unfinished proof"),
    ("sorryAx", "an unfinished proof"),
    ("admit", "an unfinished proof"),
    ("native_decide", "a proof that trusts compiled code"),
    ("bv_decide", "a proof that trusts compiled code"),
    (
        "native",
        "`decide +native`, a proof that trusts compiled code",
    ),
    ("ofReduceBool", "a proof that trusts compiled code"),
    ("ofReduceNat", "a proof that trusts compiled code"),
    ("trustCompiler", "a proof that trusts compiled code"),
    ("axiom", "an assumption no proof discharges"),
    ("unsafe", "code the kernel does not check"),
    ("partial", "a definition the kernel cannot unfold"),
    ("opaque", "a definition whose value no theorem can see"),
    (
        "implemented_by",
        "compiled code other than the definition the theorems are about",
    ),
    (
        "extern",
        "compiled code other than the definition the theorems are about",
    ),
    ("set_option", "an option lakefile.toml does not hold"),
    (
        "debug.skipKernelTC",
        "a declaration the kernel does not check",
    ),
    (
        "macro",
        "syntax whose expansion no reader of the source sees",
    ),
    (
        "macro_rules",
        "syntax whose expansion no reader of the source sees",
    ),
    (
        "syntax",
        "syntax whose expansion no reader of the source sees",
    ),
    (
        "declare_syntax_cat",
        "syntax whose expansion no reader of the source sees",
    ),
    (
        "binder_predicate",
        "syntax whose expansion no reader of the source sees",
    ),
    ("notation", NOTATION),
    ("infix", NOTATION),
    ("infixl", NOTATION),
    ("infixr", NOTATION),
    ("prefix", NOTATION),
    ("postfix", NOTATION),
    ("instance", INSTANCE),
    ("default_instance", INSTANCE),
    (
        "unif_hint",
        "a unification hint, which can change what a statement means",
    ),
    (
        "attribute",
        "an attribute given after the fact, such as a local instance, which can change what a statement means",
    ),
    ("elab", "an elaborator written beside the proofs"),
    ("elab_rules", "an elaborator written beside the proofs"),
    ("command_elab", "an elaborator written beside the proofs"),
    ("term_elab", "an elaborator written beside the proofs"),
    ("run_cmd", "code run while the source is elaborated"),
    ("run_elab", "code run while the source is elaborated"),
    ("run_meta", "code run while the source is elaborated"),
    ("initialize", "code run when a module is imported"),
    ("builtin_initialize", "code run when a module is imported"),
];

/// The refused words a source may still write, each in one file and only as a name literal, ``` ``word ```, which is a name and never a use, with why that file names it.
///
/// An exception no word of its file uses any more is a finding, so the list stays exact.
const EXCEPTIONS: [(&str, &str, &str); 1] = [(
    "proofs/lean/Audit.lean",
    "sorryAx",
    "the audit names the axiom an unfinished proof rests on, to say why it rejects a declaration that rests on it",
)];

/// What a `#` command would let in: every word that opens with `#` and a letter is one, and none is refused by its name alone, so `#eval!` is refused as surely as `#eval`.
///
/// No committed source needs one: `#eval`, `#eval!` and `#guard` run code while the source is elaborated, `#exit` leaves the rest of the source unread, and `#check` and `#print` only print.
const COMMAND: &str = "a `#` command, which runs code while the source is elaborated, leaves the rest of it unread, or only prints";

/// The words for input and output, which the library refuses and the two executables may write.
const EFFECTS: [&str; 3] = ["IO", "EIO", "BaseIO"];

/// The words that may stand between a declaration's attributes and its keyword.
const MODIFIERS: [&str; 3] = ["private", "protected", "noncomputable"];

/// The brackets that open a nested expression, and those that close one.
const OPENING: [char; 5] = ['(', '[', '{', '⟨', '⦃'];

/// The brackets that close a nested expression.
const CLOSING: [char; 5] = [')', ']', '}', '⟩', '⦄'];

/// One theorem a source declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Theorem {
    /// Its full name, the `namespace` scopes around it included.
    pub(super) name: String,
    /// Whether it is declared `private`.
    pub(super) private: bool,
    /// Its binders and its type with every run of whitespace made one space, or `None` when no `:=` ends it.
    pub(super) statement: Option<String>,
    /// Whether a `/--` comment documents it.
    pub(super) documented: bool,
    /// The line its keyword is on.
    pub(super) line: usize,
}

/// One term, abbreviation or inductive type declared in a source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Definition {
    /// Its full name, the `namespace` scopes around it included.
    pub(super) name: String,
    /// Whether it is declared `private`.
    pub(super) private: bool,
    /// The line its keyword is on.
    pub(super) line: usize,
    /// Every word of the code from its name to the next command, in order: its binders, its type and its value.
    pub(super) uses: Vec<String>,
}

/// One string literal of the code, and what follows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Literal {
    /// Its text between the quotes, as the source writes it.
    pub(super) text: String,
    /// The line it is on.
    pub(super) line: usize,
    /// Every word after it, up to the bracket that closes around it or the next command, in order.
    pub(super) beside: Vec<String>,
}

/// What reading one source found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Reading {
    /// Every theorem it declares, in source order.
    pub(super) theorems: Vec<Theorem>,
    /// Every definition it declares with `def`, in source order.
    pub(super) definitions: Vec<Definition>,
    /// Type declarations checked at protocol boundaries, separate from executable models.
    pub(super) types: Vec<Definition>,
    /// Every string literal that is not part of an interpolated string, in source order.
    pub(super) literals: Vec<Literal>,
    /// Every module it imports, in source order.
    pub(super) imports: Vec<String>,
    /// Whether it writes a word for input and output.
    pub(super) effects: bool,
    /// Every finding, each naming the file and the line.
    pub(super) findings: Vec<String>,
}

/// A run of name characters in the code.
#[derive(Debug, Clone, Copy)]
struct Word<'code> {
    /// The one-based source line.
    line: usize,
    /// Its first byte.
    start: usize,
    /// The byte after its last.
    end: usize,
    /// The word.
    text: &'code str,
    /// Whether a `.` stands right before it, which makes it a field and never a keyword.
    dotted: bool,
}

impl Word<'_> {
    /// Whether this is the keyword `keyword`, and not a field of that name.
    fn is(&self, keyword: &str) -> bool {
        !self.dotted && self.text == keyword
    }
}

/// The source three ways: as code alone, as code with its documentation, and as code with its literals.
#[derive(Debug)]
struct Texts<'source> {
    /// Comments, documentation and literals blanked.
    code: String,
    /// Comments and literals blanked, documentation kept.
    documented: String,
    /// Comments and documentation blanked, literals kept: what a statement is read from.
    written: String,
    /// Where each documentation comment is.
    documentation: &'source [Range<usize>],
}

/// A scope a source opens and an `end` closes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Scope {
    /// `namespace A.B`, which names every declaration inside it.
    Namespace(String),
    /// `section`, named or not, or `mutual`.
    Unnamed,
}

/// Read the source at `path`, a file of `part`.
pub(super) fn read(path: &str, part: Part, source: &str) -> Reading {
    let mut reading = Reading::default();
    let lexemes = match comments::lean_lexemes(source) {
        Ok(lexemes) => lexemes,
        Err(error) => {
            reading
                .findings
                .push(format!("{path}: does not lex: {error}"));
            return reading;
        },
    };
    let texts = Texts {
        code: masked(
            source,
            &[&lexemes.documentation, &lexemes.comments, &lexemes.literals],
        ),
        documented: masked(source, &[&lexemes.comments, &lexemes.literals]),
        written: masked(source, &[&lexemes.documentation, &lexemes.comments]),
        documentation: &lexemes.documentation,
    };
    let Some(words) = words(&texts.code) else {
        reading
            .findings
            .push(format!("{path}: line number overflow"));
        return reading;
    };
    let (refused, effects) = refusals(path, part, &texts.code, &words);
    reading.findings.extend(refused);
    reading.effects = effects;
    reading.imports = imports(&words);
    reading.literals = literals(source, &texts.code, &lexemes.literals, &words);
    declarations(path, &texts, &words, &mut reading);
    reading
}

/// Every string literal of `source` among `ranges` that opens and closes with a quote of its own, with the words of `code` after it up to the bracket that closes around it.
///
/// The text of an interpolated string is split at each braced expression, so a run of it opens or closes with a brace and is not read.
fn literals(source: &str, code: &str, ranges: &[Range<usize>], words: &[Word<'_>]) -> Vec<Literal> {
    ranges
        .iter()
        .filter_map(|range| {
            let quoted = source.get(range.clone())?;
            let text = quoted.strip_prefix('"')?.strip_suffix('"')?;
            let end = enclosed(code, range.end)?;
            Some(Literal {
                text: text.to_owned(),
                line: line_of(code, range.start),
                beside: between(words, range.end..end),
            })
        })
        .collect()
}

/// Where what follows `from` in `code` ends: at the first bracket that closes one opened before `from`, at the first line that starts at the first column, or at the end.
fn enclosed(code: &str, from: usize) -> Option<usize> {
    let mut depth = 0_usize;
    let mut previous = ' ';
    for (offset, character) in code.get(from..)?.char_indices() {
        let closes = CLOSING.contains(&character);
        if (closes && depth == 0) || (previous == '\n' && !character.is_whitespace()) {
            return from.checked_add(offset);
        }
        if OPENING.contains(&character) {
            depth = depth.checked_add(1)?;
        } else if closes {
            depth = depth.checked_sub(1)?;
        }
        previous = character;
    }
    Some(code.len())
}

/// `source` with every character inside `ranges` but a line feed replaced by as many spaces as it has bytes, so every offset still names the same place.
pub(super) fn masked(source: &str, ranges: &[&[Range<usize>]]) -> String {
    mask_spans(source, ranges.iter().flat_map(|kind| kind.iter()))
}

/// The first span ending after the current byte also starts no later than any remaining span.
fn mask_spans<'a>(source: &str, ranges: impl Iterator<Item = &'a Range<usize>>) -> String {
    let mut spans: Vec<_> = ranges.collect();
    spans.sort_unstable_by_key(|span| span.start);
    let mut pending = spans.into_iter();
    let mut current = pending.next();
    let mut text = String::with_capacity(source.len());
    for (at, character) in source.char_indices() {
        while current.is_some_and(|span| span.end <= at) {
            current = pending.next();
        }
        if character != '\n' && current.is_some_and(|span| span.start <= at) {
            text.extend(std::iter::repeat_n(' ', character.len_utf8()));
        } else {
            text.push(character);
        }
    }
    text
}

/// Whether `character` can open a word: a letter, an underscore, or the `#` of a command such as `#eval`.
fn opens_word(character: char) -> bool {
    character.is_alphabetic() || character == '_' || character == '#'
}

/// Whether `character` can continue a word: a letter, a digit, a subscript, `_`, `'`, `!`, `?` or the `.` between the components of a name.
fn continues_word(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '\'' | '!' | '?' | '.')
}

/// Every word of `code`, in order.
fn words(code: &str) -> Option<Vec<Word<'_>>> {
    let mut found = Vec::new();
    let mut line = 1_usize;
    let mut open: Option<usize> = None;
    let mut previous = ' ';
    let mut before_open = ' ';
    for (at, character) in code
        .char_indices()
        .chain(std::iter::once((code.len(), ' ')))
    {
        if open.is_some() && continues_word(character) {
            previous = character;
            continue;
        }
        if let Some(start) = open.take() {
            if let Some(text) = code.get(start..at) {
                found.push(Word {
                    line,
                    start,
                    end: at,
                    text,
                    dotted: before_open == '.',
                });
            }
        }
        if opens_word(character) {
            open = Some(at);
            before_open = previous;
        }
        if character == '\n' {
            line = line.checked_add(1)?;
        }
        previous = character;
    }
    Some(found)
}

/// The one-based line of the byte at `at`.
fn line_of(text: &str, at: usize) -> usize {
    text.get(..at)
        .map_or(0, |before| before.split('\n').count())
}

/// Whether `word` holds `refused` as a run of its dot-separated components.
fn names(word: &str, refused: &str) -> bool {
    if !word.contains('.') {
        return word == refused;
    }
    let parts: Vec<&str> = word.split('.').collect();
    let wanted: Vec<&str> = refused.split('.').collect();
    parts
        .windows(wanted.len())
        .any(|run| run == wanted.as_slice())
}

/// Whether `word` is a `#` command: a `#` and a letter, which leaves out the `#` of an array literal `#[…]`.
fn is_command(word: &str) -> bool {
    word.strip_prefix('#')
        .and_then(|rest| rest.chars().next())
        .is_some_and(char::is_alphabetic)
}

/// Every refused word of the source, and whether it performs input and output.
fn refusals(path: &str, part: Part, code: &str, words: &[Word<'_>]) -> (Vec<String>, bool) {
    let mut findings = Vec::new();
    let mut effects = false;
    let mut excepted = Vec::new();
    for word in words {
        for (refused, why) in REFUSED {
            if !names(word.text, refused) {
                continue;
            }
            if is_exception(path, code, word, refused) {
                excepted.push(refused);
            } else {
                let line = word.line;
                findings.push(format!("{path}:{line}: `{refused}` is refused here: {why}"));
            }
        }
        if is_command(word.text) {
            let line = word.line;
            findings.push(format!(
                "{path}:{line}: `{}` is refused here: {COMMAND}",
                word.text
            ));
        }
        if EFFECTS.iter().any(|effect| names(word.text, effect)) {
            if part.effects().is_some() {
                effects = true;
            } else {
                let line = word.line;
                findings.push(format!(
                    "{path}:{line}: `{}` performs input or output, which the library does not; only Audit.lean and the oracle may",
                    word.text
                ));
            }
        }
    }
    for (file, word, why) in EXCEPTIONS {
        if file == path && !excepted.contains(&word) {
            findings.push(format!(
                "{path}: may name `{word}` because {why}, and names it nowhere; take the exception out of xtask/src/lean/source.rs"
            ));
        }
    }
    (findings, effects)
}

/// Whether `word`, which names the refused word `refused`, is an exception [`EXCEPTIONS`] makes for the file at `path`: that word exactly, written as a name literal.
fn is_exception(path: &str, code: &str, word: &Word<'_>, refused: &str) -> bool {
    word.text == refused
        && code
            .get(..word.start)
            .is_some_and(|before| before.ends_with('`'))
        && EXCEPTIONS
            .iter()
            .any(|(file, excepted, _)| *file == path && *excepted == refused)
}

/// The module each `import` names, in order.
fn imports(words: &[Word<'_>]) -> Vec<String> {
    const IMPORT_TOKEN_WINDOW: usize = 2;
    words
        .windows(IMPORT_TOKEN_WINDOW)
        .filter_map(|pair| match pair {
            [keyword, module] if keyword.is("import") => Some(module.text.to_owned()),
            _ => None,
        })
        .collect()
}

/// A keyword that opens or closes a scope, or declares a theorem or a definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keyword {
    /// `namespace`, followed by the name it opens.
    Namespace,
    /// `section`, followed by a name on the same line or by none.
    Section,
    /// `mutual`, followed by no name.
    Mutual,
    /// `end`, followed by the name of what it closes on the same line, or by none.
    End,
    /// `theorem`, followed by the theorem's name.
    Theorem,
    /// `def`, followed by the definition's name.
    Def,
    /// An abbreviation, inductive type or structure.
    Type,
}

impl Keyword {
    /// The keyword `word` is, if it is one of these.
    fn of(word: &Word<'_>) -> Option<Self> {
        [
            ("namespace", Self::Namespace),
            ("section", Self::Section),
            ("mutual", Self::Mutual),
            ("end", Self::End),
            ("theorem", Self::Theorem),
            ("def", Self::Def),
            ("abbrev", Self::Type),
            ("inductive", Self::Type),
            ("structure", Self::Type),
        ]
        .into_iter()
        .find_map(|(text, keyword)| word.is(text).then_some(keyword))
    }

    /// Whether `next` is the name this keyword at `word` is followed by: the next word for a namespace, a theorem and a definition, and the next word on the same line for the others.
    fn named_by(self, code: &str, word: &Word<'_>, next: &Word<'_>) -> bool {
        match self {
            Self::Namespace | Self::Theorem | Self::Def | Self::Type => true,
            Self::Section | Self::Mutual | Self::End => same_line(code, word.end, next.start),
        }
    }
}

/// Find every theorem and definition the source declares, naming each by the scopes around it.
fn declarations(path: &str, texts: &Texts<'_>, words: &[Word<'_>], reading: &mut Reading) {
    let mut scopes: Vec<Scope> = Vec::new();
    let mut remaining = words.iter().peekable();
    while let Some(word) = remaining.next() {
        let Some(keyword) = Keyword::of(word) else {
            continue;
        };
        let named = remaining.next_if(|next| keyword.named_by(&texts.code, word, next));
        let problem = match (keyword, named) {
            (Keyword::Namespace, Some(name)) => {
                scopes.push(Scope::Namespace(name.text.to_owned()));
                None
            },
            (Keyword::Theorem, Some(name)) => {
                reading.theorems.push(theorem(texts, &scopes, word, name));
                None
            },
            (Keyword::Def | Keyword::Type, Some(name)) => {
                let (_, private) = declaration_start(&texts.code, word.start);
                let end = next_command(&texts.code, name.end).unwrap_or(texts.code.len());
                let target = if keyword == Keyword::Type {
                    &mut reading.types
                } else {
                    &mut reading.definitions
                };
                target.push(Definition {
                    name: qualified(&scopes, name.text),
                    private,
                    line: word.line,
                    uses: between(words, name.end..end),
                });
                None
            },
            (Keyword::Namespace | Keyword::Theorem | Keyword::Def | Keyword::Type, None) => {
                Some(format!("`{}` names nothing", word.text))
            },
            (Keyword::Section, _) | (Keyword::Mutual, None) => {
                scopes.push(Scope::Unnamed);
                None
            },
            (Keyword::Mutual, Some(_)) => {
                scopes.push(Scope::Unnamed);
                Some("`mutual` takes no name".to_owned())
            },
            (Keyword::End, _) => scopes
                .pop()
                .is_none()
                .then(|| "`end` closes no `namespace`, `section` or `mutual`".to_owned()),
        };
        if let Some(problem) = problem {
            let line = word.line;
            reading.findings.push(format!("{path}:{line}: {problem}"));
        }
    }
}

/// Whether nothing but spaces and tabs stands in `code` between `from` and `to`.
fn same_line(code: &str, from: usize, to: usize) -> bool {
    code.get(from..to)
        .is_some_and(|between| !between.contains('\n'))
}

/// The theorem whose keyword is `keyword` and whose name is `name`.
fn theorem(texts: &Texts<'_>, scopes: &[Scope], keyword: &Word<'_>, name: &Word<'_>) -> Theorem {
    let (start, private) = declaration_start(&texts.code, keyword.start);
    Theorem {
        name: qualified(scopes, name.text),
        private,
        statement: statement(&texts.code, &texts.written, name.end),
        documented: documented(&texts.documented, texts.documentation, start),
        line: keyword.line,
    }
}

/// The text of every word of `words` that starts inside `span`, in order.
fn between(words: &[Word<'_>], span: Range<usize>) -> Vec<String> {
    let first = words.partition_point(|word| word.start < span.start);
    words
        .iter()
        .skip(first)
        .take_while(|word| word.start < span.end)
        .map(|word| word.text.to_owned())
        .collect()
}

/// Where the next command after `from` in `code` starts: the first line that starts at the first column, or the end.
fn next_command(code: &str, from: usize) -> Option<usize> {
    let rest = code.get(from..)?;
    let found = rest
        .char_indices()
        .zip(rest.chars().skip(1))
        .find(|((_, character), next)| *character == '\n' && !next.is_whitespace());
    match found {
        Some(((offset, _), _)) => from.checked_add(offset)?.checked_add(1),
        None => Some(code.len()),
    }
}

/// The full name a declaration named `name` has inside `scopes`.
fn qualified(scopes: &[Scope], name: &str) -> String {
    if let Some(rooted) = name.strip_prefix("_root_.") {
        return rooted.to_owned();
    }
    scopes
        .iter()
        .filter_map(|scope| match scope {
            Scope::Namespace(named) => Some(named.as_str()),
            Scope::Unnamed => None,
        })
        .chain(std::iter::once(name))
        .collect::<Vec<&str>>()
        .join(".")
}

/// Where the declaration whose keyword starts at `keyword` starts, past its modifiers, and whether one of them is `private`.
fn declaration_start(code: &str, keyword: usize) -> (usize, bool) {
    let mut start = keyword;
    let mut private = false;
    loop {
        let before = code.get(..start).unwrap_or_default().trim_end();
        let found = MODIFIERS.iter().find_map(|modifier| {
            let rest = before.strip_suffix(modifier)?;
            let separated = rest
                .chars()
                .next_back()
                .is_none_or(|character| !continues_word(character));
            separated.then_some((*modifier, rest.len()))
        });
        let Some((modifier, at)) = found else {
            return (start, private);
        };
        private |= modifier == "private";
        start = at;
    }
}

/// Whether a documentation comment ends right before the declaration starting at `start`, an attribute list between the two aside.
fn documented(documented: &str, documentation: &[Range<usize>], start: usize) -> bool {
    let before = documented.get(..start).unwrap_or_default().trim_end();
    let before = attribute_start(before)
        .and_then(|at| before.get(..at))
        .map_or(before, str::trim_end);
    documentation.iter().any(|range| range.end == before.len())
}

/// Where the `@[…]` that `text` ends with starts, when it ends with one.
fn attribute_start(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    for (at, character) in text.char_indices().rev() {
        if CLOSING.contains(&character) {
            depth = depth.checked_add(1)?;
        } else if OPENING.contains(&character) {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return text.get(..at)?.strip_suffix('@').map(str::len);
            }
        } else if depth == 0 {
            return None;
        }
    }
    None
}

/// The statement that follows a theorem's name ending at `from`: `written` from there to the first `:=` outside brackets in `code`, whitespace made single spaces.
fn statement(code: &str, written: &str, from: usize) -> Option<String> {
    let mut depth = 0_usize;
    let mut previous = ' ';
    for (offset, character) in code.get(from..)?.char_indices() {
        if OPENING.contains(&character) {
            depth = depth.checked_add(1)?;
        } else if CLOSING.contains(&character) {
            depth = depth.checked_sub(1)?;
        } else if depth == 0 && previous == ':' && character == '=' {
            let end = from.checked_add(offset)?.checked_sub(1)?;
            let text = written.get(from..end)?;
            return Some(text.split_whitespace().collect::<Vec<&str>>().join(" "));
        } else if depth == 0 && previous == '\n' && !character.is_whitespace() {
            return None;
        }
        previous = character;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{
        Definition, Literal, Part, Theorem, attribute_start, line_of, names, read, statement, words,
    };

    /// The header every fixture source opens with.
    const HEADER: &str = "-- SPDX-FileCopyrightText: 2026 jlreq contributors\n--\n-- SPDX-License-Identifier: MIT OR Apache-2.0\n";

    #[test]
    fn masking_reads_each_span_once_and_preserves_utf8_offsets() {
        let source = "αb\n日cだ\nz";
        let ranges = [8..11, 3..7, 0..2, 4..6, 23..40, 5..5];
        let reads = std::cell::Cell::new(0_usize);
        let observed = super::mask_spans(
            source,
            ranges.iter().inspect(|_| {
                reads.set(reads.get().checked_add(1).expect("short source"));
            }),
        );
        assert_eq!(observed, "  b\n   c   \nz");
        assert_eq!(reads.get(), ranges.len());
    }

    #[test]
    fn overlapping_masks_match_the_union_of_the_two_byte_ranges() {
        let source = "λ\nあb";
        let ranges: Vec<_> = (0..=8)
            .flat_map(|first| (0..=8).map(move |end| first..end))
            .collect();
        for a in &ranges {
            for b in &ranges {
                let mut expected = source.as_bytes().to_vec();
                for (at, bytes) in [(0, 0..2), (3, 3..6), (6, 6..7)] {
                    if a.contains(&at) || b.contains(&at) {
                        expected
                            .get_mut(bytes)
                            .expect("fixture character")
                            .fill(b' ');
                    }
                }
                let actual =
                    super::masked(source, &[std::slice::from_ref(a), std::slice::from_ref(b)]);
                assert_eq!(actual.as_bytes(), expected, "{a:?}, {b:?}");
            }
        }
    }

    #[test]
    fn every_file_of_the_package_is_one_of_its_three_parts() {
        assert_eq!(Part::of("proofs/lean/Jlreq.lean"), Some(Part::Library));
        assert_eq!(
            Part::of("proofs/lean/Jlreq/Contract/Basic.lean"),
            Some(Part::Library)
        );
        assert_eq!(Part::of("proofs/lean/Audit.lean"), Some(Part::Audit));
        assert_eq!(Part::of("proofs/lean/Oracle.lean"), Some(Part::Oracle));
        assert_eq!(Part::of("proofs/lean/Oracle/Lcg.lean"), Some(Part::Oracle));
        assert_eq!(Part::of("proofs/lean/Scratch.lean"), None);
        assert_eq!(Part::of("proofs/lean-canary/Canary.lean"), None);
        assert!(Part::Audit.imports().contains(&"Lean"));
        assert!(!Part::Library.imports().contains(&"Lean"));
        assert!(Part::Library.effects().is_none());
        assert!(Part::Oracle.effects().is_some());
    }

    #[test]
    fn a_word_is_a_name_and_a_keyword_after_a_dot_is_a_field() {
        let found =
            words("theorem a.b (x : Nat) : x.end = #eval f' h! := by\n  simp").expect("two lines");
        let texts: Vec<&str> = found.iter().map(|word| word.text).collect();
        assert_eq!(
            texts,
            [
                "theorem", "a.b", "x", "Nat", "x.end", "#eval", "f'", "h!", "by", "simp"
            ]
        );
        let field = words("(x).end").expect("one line");
        assert!(
            field
                .first()
                .is_some_and(|word| word.text == "x" && !word.dotted)
                && field
                    .get(1)
                    .is_some_and(|word| word.text == "end" && word.dotted),
            "{field:?}"
        );
        assert!(names("Lean.ofReduceBool", "ofReduceBool"));
        assert!(names("debug.skipKernelTC", "debug.skipKernelTC"));
        assert!(names("IO.println", "IO"));
        assert!(!names("sorryAx", "sorry"));
        assert!(!names("BaseIO", "IO"));
        assert_eq!(line_of("a\nb\nc", 4), 3);
        assert_eq!(line_of("a", 9), 0, "an offset past the text is on no line");
    }

    #[test]
    fn a_theorem_is_named_by_its_namespaces_and_its_statement_ends_at_its_proof() {
        let source = format!(
            "{HEADER}\nimport Jlreq.A\n\n/-! Module. -/\n\nnamespace Jlreq.B\n\nsection\n\n/-- Doc. -/\n@[simp]\nprotected theorem one (v : Int)\n    (h : 0 ≤ v := by omega) :\n    v = ⟨v⟩ ∧ \"a := b\" = s := by\n  rfl\n\nend\n\n/-- Doc. -/\nprivate theorem two : True :=\n  trivial\n\ntheorem _root_.three : True := trivial\n\nend Jlreq.B\n\ntheorem four : True\n  | _ => trivial\n"
        );
        let reading = read("proofs/lean/Jlreq/B.lean", Part::Library, &source);
        assert_eq!(reading.findings, Vec::<String>::new());
        assert_eq!(reading.imports, ["Jlreq.A"]);
        assert_eq!(
            reading.theorems,
            [
                Theorem {
                    name: "Jlreq.B.one".to_owned(),
                    private: false,
                    statement: Some(
                        "(v : Int) (h : 0 ≤ v := by omega) : v = ⟨v⟩ ∧ \"a := b\" = s".to_owned()
                    ),
                    documented: true,
                    line: 15,
                },
                Theorem {
                    name: "Jlreq.B.two".to_owned(),
                    private: true,
                    statement: Some(": True".to_owned()),
                    documented: true,
                    line: 23,
                },
                Theorem {
                    name: "three".to_owned(),
                    private: false,
                    statement: Some(": True".to_owned()),
                    documented: false,
                    line: 26,
                },
                Theorem {
                    name: "four".to_owned(),
                    private: false,
                    statement: None,
                    documented: false,
                    line: 30,
                },
            ]
        );
    }

    #[test]
    fn a_definition_is_read_with_its_uses_and_a_literal_with_what_follows_it() {
        let reading = read(
            "proofs/lean/Oracle.lean",
            Part::Oracle,
            "namespace O\n\n/-- Rows. -/\nprivate def rows (n : Nat) : List String :=\n  [s!\"{f n}\", \"b\"]\n\n/-- Files. -/\ndef files : List (String × List String) := [(\"a\", rows 1), (\"c\", g.map h)]\n\nend O\n\ndef main : IO Unit := pure ()",
        );
        assert_eq!(reading.findings, Vec::<String>::new());
        let definition = |name: &str, private, line, uses: &[&str]| Definition {
            name: name.to_owned(),
            private,
            line,
            uses: uses.iter().map(|word| (*word).to_owned()).collect(),
        };
        assert_eq!(
            reading.definitions,
            [
                definition(
                    "O.rows",
                    true,
                    4,
                    &["n", "Nat", "List", "String", "s!", "f", "n"]
                ),
                definition(
                    "O.files",
                    false,
                    8,
                    &["List", "String", "List", "String", "rows", "g.map", "h"]
                ),
                definition("main", false, 12, &["IO", "Unit", "pure"]),
            ]
        );
        let literal = |text: &str, line, beside: &[&str]| Literal {
            text: text.to_owned(),
            line,
            beside: beside.iter().map(|word| (*word).to_owned()).collect(),
        };
        assert_eq!(
            reading.literals,
            [
                literal("b", 5, &[]),
                literal("a", 8, &["rows"]),
                literal("c", 8, &["g.map", "h"]),
            ]
        );
        let unclosed = read("p.lean", Part::Oracle, "def a := (\"x\", y\ndef b := z");
        assert_eq!(unclosed.literals, [literal("x", 1, &["y"])]);
        let ended = read("p.lean", Part::Oracle, "def a := (\"x\", y");
        assert_eq!(ended.literals, [literal("x", 1, &["y"])]);
        let bare = read("p.lean", Part::Library, "def");
        assert_eq!(bare.findings, ["p.lean:1: `def` names nothing"]);
    }

    #[test]
    fn every_refused_word_is_found_in_code_and_never_in_prose_or_a_string() {
        let source = format!(
            "{HEADER}\n/-- Never `sorry`, `axiom` or `IO`. -/\ndef s : String := \"sorry native_decide IO\"\n\ntheorem t : 1 = 1 := by\n  decide +native\n\nset_option maxHeartbeats 0 in\ntheorem u : True := by sorry\n\n@[implemented_by f] def g : Nat := 1\ndef h : IO Unit := pure ()\n"
        );
        let reading = read("proofs/lean/Jlreq/C.lean", Part::Library, &source);
        assert_eq!(
            reading.findings,
            [
                "proofs/lean/Jlreq/C.lean:9: `native` is refused here: `decide +native`, a proof that trusts compiled code",
                "proofs/lean/Jlreq/C.lean:11: `set_option` is refused here: an option lakefile.toml does not hold",
                "proofs/lean/Jlreq/C.lean:12: `sorry` is refused here: an unfinished proof",
                "proofs/lean/Jlreq/C.lean:14: `implemented_by` is refused here: compiled code other than the definition the theorems are about",
                "proofs/lean/Jlreq/C.lean:15: `IO` performs input or output, which the library does not; only Audit.lean and the oracle may",
            ]
        );
        assert!(!reading.effects);
        let oracle = read(
            "proofs/lean/Oracle.lean",
            Part::Oracle,
            "def main : IO Unit := pure ()\n",
        );
        assert!(oracle.findings.is_empty() && oracle.effects, "{oracle:?}");
    }

    #[test]
    fn every_hash_command_is_refused_and_an_array_literal_is_not() {
        let reading = read(
            "proofs/lean/Oracle.lean",
            Part::Oracle,
            "def a : Array Nat := #[1]\n#eval! IO.println 1\n#guard true\n#check a\n",
        );
        let command = "is refused here: a `#` command, which runs code while the source is elaborated, leaves the rest of it unread, or only prints";
        assert_eq!(
            reading.findings,
            [
                format!("proofs/lean/Oracle.lean:2: `#eval!` {command}"),
                format!("proofs/lean/Oracle.lean:3: `#guard` {command}"),
                format!("proofs/lean/Oracle.lean:4: `#check` {command}"),
            ]
        );
    }

    #[test]
    fn a_refused_word_is_excepted_only_as_a_name_literal_in_its_one_file() {
        let audit = read(
            "proofs/lean/Audit.lean",
            Part::Audit,
            "def s : Name := ``sorryAx\ndef t : Name := `sorryAx\n",
        );
        assert!(audit.findings.is_empty(), "{audit:?}");
        let oracle = read(
            "proofs/lean/Oracle.lean",
            Part::Oracle,
            "def s : Name := ``sorryAx\n",
        );
        assert_eq!(
            oracle.findings,
            ["proofs/lean/Oracle.lean:1: `sorryAx` is refused here: an unfinished proof"]
        );
        let unused = read("proofs/lean/Audit.lean", Part::Audit, "def s := 1\n");
        assert!(
            unused
                .findings
                .iter()
                .any(|finding| finding.contains("may name `sorryAx`")),
            "{unused:?}"
        );
    }

    #[test]
    fn a_scope_closed_twice_or_a_keyword_with_nothing_after_it_is_a_finding() {
        let reading = read(
            "p.lean",
            Part::Library,
            "section\nend\nend\nmutual x\nend\nnamespace",
        );
        assert_eq!(
            reading.findings,
            [
                "p.lean:3: `end` closes no `namespace`, `section` or `mutual`",
                "p.lean:4: `mutual` takes no name",
                "p.lean:6: `namespace` names nothing",
            ]
        );
        let bare = read("p.lean", Part::Library, "theorem");
        assert_eq!(bare.findings, ["p.lean:1: `theorem` names nothing"]);
        let unreadable = read("p.lean", Part::Library, "/- open");
        assert_eq!(
            unreadable.findings,
            ["p.lean: does not lex: line 1: an unterminated block comment"]
        );
    }

    #[test]
    fn a_statement_needs_its_brackets_to_close_before_its_proof() {
        assert_eq!(
            statement("x : (a := b) := c", "x : (a := b) := c", 1),
            Some(": (a := b)".to_owned())
        );
        assert_eq!(statement(" : a) := c", " : a) := c", 0), None);
        assert_eq!(statement(" : a", " : a", 0), None);
        assert_eq!(statement(" : a", " : a", 9), None);
        assert_eq!(attribute_start("x @[simp, grind =]"), Some(2));
        assert_eq!(attribute_start("x [a]"), None);
        assert_eq!(attribute_start("x a]"), None);
        assert_eq!(attribute_start("]]"), None);
    }
}
