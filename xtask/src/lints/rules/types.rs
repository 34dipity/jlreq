// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Types and aliases: what a type owns, what it may become, and what it lets its callers forget.
//!
//! This family owns `owned-trait-object`, `trait-object-alias`, `owned-pointer-alias`, `string-alias`, `result-alias`, `variant-list-complete`, `semver-openness`, `implicit-scalar-erasure` and `tri-state-bool`, and enforces all nine.
//! The four alias kinds live together here, so the one reading of what a type alias or a renamed import stands for serves all of them.
//!
//! The rules read syntax, and resolve names only as far as a reader without a compiler can.
//! Before any file is walked, the declarations of every file are read: each `type` item, each `use … as …`, each enum with its variants, and each struct, which is a newtype when it has exactly one field.
//! A name means what the standard library's item of that name is (`String` and `str`, `Box`, `Rc` and `Arc`, `Result`, `Option`, `bool`), or what an alias or a renamed import anywhere in the tree makes it mean, followed through aliases of aliases.
//! A name some file declares as a struct, an enum, a union or a trait, and a name two aliases give two meanings, means nothing, because a guess is how a rule starts refusing the wrong thing.
//! An enum or a struct is looked up by its name among the declarations of the crate the file belongs to when that crate declares one, and among every crate's otherwise.
//!
//! - `owned-trait-object` refuses every `dyn Trait`, and every alias of one, that is not the referent of a reference or a raw pointer: owned by a `Box`, an `Rc` or an `Arc`, held in any other type argument, or held by value.
//!   An alias's own target, the self type of an `impl` and the self type of a qualified path hold nothing.
//!   `Box<dyn Error>` as the error of the `Result` a `#[test]` function returns, or that `fn main` returns in a file under a package's `tests/` or `examples/`, is excused, and nothing else is.
//! - `trait-object-alias` refuses a type alias whose target is a trait object, and a renamed import of such an alias.
//! - `owned-pointer-alias` refuses a renamed import of `Box`, `Rc` or `Arc`, and a type alias that hands one of its own type parameters to one, which would let a caller own a trait object behind a name.
//! - `string-alias` refuses a type alias or a renamed import of `String` or `str`, including one behind a reference, a `Box`, an `Rc`, an `Arc` or a `Cow`.
//! - `result-alias` refuses a type alias or a renamed import of `Result`, and a type alias that hands one of its own type parameters to the error of a `Result` inside it.
//! - `variant-list-complete` refuses a hand-written array, or a `vec!`, whose elements name every variant of one enum exactly once, unless the function or the constant that writes it also holds a `match` over that enum naming every variant with no arm catching the rest.
//!   It also refuses an `ALL` constant of an enum's `impl` that misses or repeats a variant.
//!   A list over a `#[non_exhaustive]` enum another crate declares is not refused, because no `match` outside that crate can be exhaustive.
//! - `semver-openness` holds the two published libraries, `jlreq` and `jlreq-core`, to one rule: every `pub` struct and enum declared at a module's level in their sources is `#[non_exhaustive]` or named in the `closed` list of `docs/public-api.toml`, and not both.
//!   A struct whose fields are all private is open already, so it needs neither, and listing it is refused.
//!   A `pub` constant or static of either library that lists every variant of one of that library's own `#[non_exhaustive]` enums, or is that enum's `ALL`, is refused too, because a list of every variant is the promise the mark withdraws.
//!   Anywhere in the tree, `#[non_exhaustive]` on a type that is not `pub`, or on a struct whose fields are all private, is refused as saying nothing.
//!   When the tree holds a library's `src/lib.rs`, every name the list gives that library must be one of its `pub` structs or enums, so the list cannot keep a name the code has dropped.
//! - `implicit-scalar-erasure` refuses an `impl` of `Deref`, `DerefMut`, `AsRef`, `AsMut`, `Borrow`, `BorrowMut` or `Into` for a newtype, and an `impl From<Newtype>` for what the newtype wraps or for a primitive type.
//! - `tri-state-bool` refuses `Option<bool>` wherever a path spells it, in a type or a turbofish, with either half named through an alias.
//!
//! A macro's tokens are read too.
//! A macro whose tokens parse as expressions or as statements is walked like any other code, and a `vec!` is a list.
//! The tokens of a `macro_rules!` definition, and of any macro whose tokens parse as neither, are read as tokens: a `dyn` not after `&` or a raw pointer, `Option<bool>`, a `type` whose target is one of the refused shapes, a `use … as …` of one, and an `impl` of an erasing trait for a newtype the tree or the macro itself declares.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;

use std::path::Path;

use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::visit::Visit;

use super::Check;
use crate::lints::{Finding, Kind, Source, Tree};
use crate::shared;

const MIN_ENUM_VARIANTS: usize = 2;
const FIRST_GENERIC_ARGUMENT_OFFSET: usize = 2;
const FIRST_GENERIC_ARGUMENT_CLOSE_OFFSET: usize = 3;
const WORKSPACE_PACKAGE_SOURCE_SEGMENT: usize = 2;
const LIFETIME_TOKENS: usize = 2;
const METAVARIABLE_NAME_OFFSET: usize = 2;

/// The two libraries `docs/public-api.toml` holds to a compatibility promise: where each one's sources are, and the name its callers write.
const PUBLISHED: [(&str, &str); 2] = [
    ("crates/jlreq/src/", "jlreq"),
    ("crates/jlreq-core/src/", "jlreq_core"),
];

/// The file whose `closed` list names the published types that are not `#[non_exhaustive]`, as a repository path.
const CONTRACT: &str = "docs/public-api.toml";

/// The key of that list.
const CLOSED: &str = "closed";

/// The attribute that keeps a type open to growth.
const OPEN: &str = "non_exhaustive";

/// The name of the constant that claims to list every variant of the enum whose `impl` declares it.
const WHOLE: &str = "ALL";

/// The traits whose implementation on a newtype hands out what it wraps without naming the act.
const ERASING: [&str; 7] = [
    "Deref",
    "DerefMut",
    "AsRef",
    "AsMut",
    "Borrow",
    "BorrowMut",
    "Into",
];

/// The conversion that erases a newtype when it turns one back into what it wraps.
const FROM: &str = "From";

/// The primitive types, and `String`: a newtype converted into one has been erased whatever it wraps.
const PRIMITIVES: &[&str] = &[
    "bool", "char", "str", "String", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16",
    "u32", "u64", "u128", "usize", "f32", "f64",
];

/// The rules of this family.
#[derive(Debug)]
pub(super) struct Rules;

impl Check for Rules {
    const ENFORCED: &'static [Kind] = &[
        Kind::OwnedTraitObject,
        Kind::TraitObjectAlias,
        Kind::OwnedPointerAlias,
        Kind::StringAlias,
        Kind::ResultAlias,
        Kind::VariantListComplete,
        Kind::SemverOpenness,
        Kind::ImplicitScalarErasure,
        Kind::TriStateBool,
    ];

    fn check(tree: &Tree<'_>) -> io::Result<Vec<Finding>> {
        let names = Names::of(tree.sources);
        let contract = Contract::read(tree.root)?;
        let context = Context {
            names: &names,
            contract: &contract,
        };
        let mut found = Vec::new();
        let mut declared = Vec::new();
        for source in tree.sources {
            let mut walk = Walk::new(source, context, &mut found);
            walk.visit_file(&source.syntax);
            declared.append(&mut walk.declared);
        }
        found.extend(contract.violations(tree, &declared));
        Ok(found)
    }
}

/// What a name stands for, as far as these rules need to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Meaning {
    /// `String` or `str`.
    Text,
    /// A trait object.
    Object,
    /// `Box`, `Rc` or `Arc`, owning what its parameter names.
    Pointer,
    /// `Result`.
    Outcome,
    /// `Option`, holding what its parameter names.
    Optional,
    /// `bool`.
    Truth,
}

impl Meaning {
    /// What `name` means before any alias: what the standard library's own item of that name is.
    fn standard(name: &str) -> Option<Self> {
        match name {
            "String" | "str" => Some(Self::Text),
            "Box" | "Rc" | "Arc" => Some(Self::Pointer),
            "Result" => Some(Self::Outcome),
            "Option" => Some(Self::Optional),
            "bool" => Some(Self::Truth),
            _ => None,
        }
    }
}

/// One enum as it is declared.
#[derive(Debug, Clone)]
struct Shape {
    /// Its variants, in declaration order.
    variants: Vec<String>,
    /// Whether it is marked `#[non_exhaustive]`.
    open: bool,
    /// The crate that declares it, as [`home`] names crates.
    home: String,
}

impl Shape {
    /// Whether `listed` names every variant of this enum and nothing else.
    fn is_listed_by(&self, listed: &BTreeSet<String>) -> bool {
        self.variants.len() == listed.len()
            && self.variants.iter().all(|variant| listed.contains(variant))
    }
}

/// One struct as it is declared.
#[derive(Debug, Clone)]
struct Record {
    /// The crate that declares it, as [`home`] names crates.
    home: String,
    /// The type its one field holds, as its last segments spell it, when it has exactly one field and so is a newtype.
    wrapped: Option<String>,
}

/// The declarations of `name` among `declared` that the crate `home` can mean: its own, when it declares any, and every crate's otherwise.
fn declared_in<'a, T>(
    declared: &'a BTreeMap<String, Vec<T>>,
    name: &str,
    home: &str,
    home_of: impl Fn(&T) -> &str,
) -> Vec<&'a T> {
    let every: Vec<&T> = declared
        .get(name)
        .map(|all| all.iter().collect())
        .unwrap_or_default();
    let own: Vec<&T> = every
        .iter()
        .copied()
        .filter(|one| home_of(one) == home)
        .collect();
    if own.is_empty() { every } else { own }
}

/// One type alias as it is written.
#[derive(Debug)]
struct Alias<'a> {
    /// Its name.
    name: String,
    /// Its type parameters.
    parameters: BTreeSet<String>,
    /// What it stands for.
    held: &'a syn::Type,
}

/// What every name of the tree stands for, read from the declarations of every file.
#[derive(Debug, Default)]
struct Names {
    /// The names aliases and renamed imports give a meaning, other than the standard ones.
    meanings: BTreeMap<String, Meaning>,
    /// The names given two meanings, which mean nothing.
    ambiguous: BTreeSet<String>,
    /// The names some file declares as a struct, an enum, a union or a trait.
    concrete: BTreeSet<String>,
    /// The names renamed imports give an erasing trait or `From`, with the trait each one is.
    traits: BTreeMap<String, &'static str>,
    /// Every enum, by its name, with each declaration of that name.
    enums: BTreeMap<String, Vec<Shape>>,
    /// Every struct, by its name, with each declaration of that name.
    structs: BTreeMap<String, Vec<Record>>,
}

impl Names {
    /// Read the declarations of every file of `sources`, and follow every alias and rename until nothing changes.
    ///
    /// It takes at most one round for every alias and every rename, and one more.
    fn of(sources: &[Source]) -> Self {
        let mut declared = Declarations::default();
        for source in sources {
            declared.home = home(&source.path);
            declared.visit_file(&source.syntax);
        }
        let mut names = Self {
            concrete: declared.concrete,
            enums: declared.enums,
            structs: declared.structs,
            ..Self::default()
        };
        let rounds = (0..=declared.aliases.len()).chain(0..declared.renames.len());
        for _round in rounds {
            let mut changed = false;
            for (from, to) in &declared.renames {
                if let Some(meaning) = names.meaning(from) {
                    changed |= names.insert(to, meaning);
                }
                if let Some(original) = names.trait_named(from) {
                    changed |= names.traits.insert(to.clone(), original) != Some(original);
                }
            }
            for alias in &declared.aliases {
                if let Some(meaning) = names.top(alias.held, &alias.parameters) {
                    changed |= names.insert(&alias.name, meaning);
                }
            }
            if !changed {
                break;
            }
        }
        names
    }

    /// Give `name` the meaning `meaning`, unless it is declared as a type, has a standard meaning, or already has another; say whether anything changed.
    fn insert(&mut self, name: &str, meaning: Meaning) -> bool {
        if self.concrete.contains(name)
            || self.ambiguous.contains(name)
            || Meaning::standard(name).is_some()
        {
            return false;
        }
        match self.meanings.get(name) {
            Some(held) if *held == meaning => false,
            Some(_) => {
                self.meanings.remove(name);
                self.ambiguous.insert(name.to_owned())
            },
            None => {
                self.meanings.insert(name.to_owned(), meaning);
                true
            },
        }
    }

    /// What `name` means, if anything.
    fn meaning(&self, name: &str) -> Option<Meaning> {
        Meaning::standard(name).or_else(|| self.meanings.get(name).copied())
    }

    /// The erasing trait, or `From`, that `name` is, directly or through a renamed import.
    fn trait_named(&self, name: &str) -> Option<&'static str> {
        ERASING
            .iter()
            .chain(std::iter::once(&FROM))
            .copied()
            .find(|known| *known == name)
            .or_else(|| self.traits.get(name).copied())
    }

    /// The meaning of the last segment of `held`, when `held` is a plain path.
    fn head(&self, held: &syn::Type) -> Option<Meaning> {
        last_segment(held).and_then(|segment| self.meaning(&name(&segment.ident)))
    }

    /// Where the trait object `held` is, when it is one: a `dyn` type, or a path naming an alias of one.
    fn object_span(&self, held: &syn::Type) -> Option<Span> {
        let held = unwrapped(held);
        if let syn::Type::TraitObject(object) = held {
            return Some(object_start(object));
        }
        let last = last_segment(held)?;
        (self.meaning(&name(&last.ident)) == Some(Meaning::Object)).then(|| last.ident.span())
    }

    /// Whether `held` is text: `String` or `str`, or one of them behind a reference, an owning pointer or a `Cow`.
    fn is_text(&self, held: &syn::Type) -> bool {
        let held = unwrapped(held);
        if let syn::Type::Reference(reference) = held {
            return self.is_text(&reference.elem);
        }
        last_segment(held).is_some_and(|segment| {
            let holds_text = || {
                type_arguments(segment)
                    .iter()
                    .any(|argument| self.is_text(argument))
            };
            match self.meaning(&name(&segment.ident)) {
                Some(Meaning::Text) => true,
                Some(Meaning::Pointer) => holds_text(),
                _ => segment.ident == "Cow" && holds_text(),
            }
        })
    }

    /// Whether `held` is `bool`, spelled any way or named through an alias.
    fn is_truth(&self, held: &syn::Type) -> bool {
        self.head(held) == Some(Meaning::Truth)
    }

    /// What an alias holding `held` with the type parameters `parameters` stands for, as a name other code writes.
    fn top(&self, held: &syn::Type, parameters: &BTreeSet<String>) -> Option<Meaning> {
        if self.object_span(held).is_some() {
            return Some(Meaning::Object);
        }
        if self.is_text(held) {
            return Some(Meaning::Text);
        }
        let segment = last_segment(held)?;
        let arguments = type_arguments(segment);
        match self.meaning(&name(&segment.ident))? {
            Meaning::Outcome => Some(Meaning::Outcome),
            Meaning::Truth => Some(Meaning::Truth),
            Meaning::Optional => arguments
                .first()
                .is_some_and(|argument| is_parameter(argument, parameters))
                .then_some(Meaning::Optional),
            Meaning::Pointer => arguments
                .iter()
                .any(|argument| uses_parameter(argument, parameters))
                .then_some(Meaning::Pointer),
            Meaning::Text | Meaning::Object => None,
        }
    }

    /// Every kind an alias holding `held` with the type parameters `parameters` is refused as, with what about it is refused.
    fn alias_kinds(&self, held: &syn::Type, parameters: &BTreeSet<String>) -> Vec<(Kind, String)> {
        let mut kinds = Vec::new();
        let written = render(held, Style::Full);
        if self.object_span(held).is_some() {
            kinds.push((
                Kind::TraitObjectAlias,
                format!("names the trait object `{written}`"),
            ));
        }
        if self.is_text(held) {
            kinds.push((Kind::StringAlias, format!("is `{written}`")));
        }
        if let Some(owner) = self.forwarded(held, parameters, Meaning::Pointer) {
            kinds.push((
                Kind::OwnedPointerAlias,
                format!("hands its type parameter to `{owner}`"),
            ));
        }
        let outcome = self.head(held) == Some(Meaning::Outcome)
            || self.forwarded(held, parameters, Meaning::Outcome).is_some();
        if outcome {
            kinds.push((Kind::ResultAlias, format!("is `{written}`")));
        }
        kinds
    }

    /// The name of the first owning pointer in `held` that owns one of `parameters`, or of the first `Result` whose error holds one, as `meaning` asks.
    fn forwarded(
        &self,
        held: &syn::Type,
        parameters: &BTreeSet<String>,
        meaning: Meaning,
    ) -> Option<String> {
        let mut forwarded = Forwarded {
            names: self,
            parameters,
            meaning,
            found: None,
        };
        forwarded.visit_type(held);
        forwarded.found
    }

    /// The enums named `name` that the crate `home` can mean.
    fn shapes(&self, name: &str, home: &str) -> Vec<&Shape> {
        declared_in(&self.enums, name, home, |shape| shape.home.as_str())
    }

    /// What the newtype named `name`, as the crate `home` means it, wraps: nothing when no struct of that name it can mean has exactly one field.
    fn wrapped(&self, name: &str, home: &str) -> Vec<String> {
        declared_in(&self.structs, name, home, |record| record.home.as_str())
            .into_iter()
            .filter_map(|record| record.wrapped.clone())
            .collect()
    }

    /// The variant an element of a list written in the crate `home` names, as its enum and its own name, when that crate can mean an enum of that name with that variant.
    fn variant_of(
        &self,
        element: &syn::Expr,
        own: Option<&str>,
        home: &str,
    ) -> Option<(String, String)> {
        if let Some(inner) = enclosed(element) {
            return self.variant_of(inner, own, home);
        }
        let (owner, variant) = owned_variant(element_path(element)?, own)?;
        let declared = self
            .shapes(&owner, home)
            .iter()
            .any(|shape| shape.variants.contains(&variant));
        declared.then_some((owner, variant))
    }

    /// The enum every element of `elements`, written in the crate `home`, names a variant of, with the variants in the order they are written, when there is one.
    fn listed<'e>(
        &self,
        elements: impl Iterator<Item = &'e syn::Expr>,
        own: Option<&str>,
        home: &str,
    ) -> Option<(String, Vec<String>)> {
        let mut owner: Option<String> = None;
        let mut variants = Vec::new();
        for element in elements {
            let (named, variant) = self.variant_of(element, own, home)?;
            match &owner {
                Some(held) if *held != named => return None,
                Some(_) => {},
                None => owner = Some(named),
            }
            variants.push(variant);
        }
        owner.map(|owner| (owner, variants))
    }
}

/// The declarations of the tree, before any alias is followed.
#[derive(Debug, Default)]
struct Declarations<'a> {
    /// Every type alias.
    aliases: Vec<Alias<'a>>,
    /// Every renamed import, as the name it imports and the name it gives it.
    renames: Vec<(String, String)>,
    /// Every name declared as a struct, an enum, a union or a trait.
    concrete: BTreeSet<String>,
    /// Every enum.
    enums: BTreeMap<String, Vec<Shape>>,
    /// Every struct.
    structs: BTreeMap<String, Vec<Record>>,
    /// The crate of the file being read.
    home: String,
}

impl<'a> Visit<'a> for Declarations<'a> {
    fn visit_item_type(&mut self, item: &'a syn::ItemType) {
        self.aliases.push(Alias {
            name: name(&item.ident),
            parameters: parameters(&item.generics),
            held: &item.ty,
        });
        syn::visit::visit_item_type(self, item);
    }

    fn visit_item_use(&mut self, item: &'a syn::ItemUse) {
        renames(&item.tree, &mut Vec::new(), &mut self.renames);
        syn::visit::visit_item_use(self, item);
    }

    fn visit_item_struct(&mut self, item: &'a syn::ItemStruct) {
        let named = name(&item.ident);
        self.concrete.insert(named.clone());
        let mut fields = item.fields.iter();
        let wrapped = match (fields.next(), fields.next()) {
            (Some(field), None) => Some(render(&field.ty, Style::Last)),
            _ => None,
        };
        self.structs.entry(named).or_default().push(Record {
            home: self.home.clone(),
            wrapped,
        });
        syn::visit::visit_item_struct(self, item);
    }

    fn visit_item_enum(&mut self, item: &'a syn::ItemEnum) {
        let named = name(&item.ident);
        self.concrete.insert(named.clone());
        self.enums.entry(named).or_default().push(Shape {
            variants: item
                .variants
                .iter()
                .map(|variant| name(&variant.ident))
                .collect(),
            open: open_mark(&item.attrs).is_some(),
            home: self.home.clone(),
        });
        syn::visit::visit_item_enum(self, item);
    }

    fn visit_item_union(&mut self, item: &'a syn::ItemUnion) {
        self.concrete.insert(name(&item.ident));
        syn::visit::visit_item_union(self, item);
    }

    fn visit_item_trait(&mut self, item: &'a syn::ItemTrait) {
        self.concrete.insert(name(&item.ident));
        syn::visit::visit_item_trait(self, item);
    }
}

/// Every renamed import in `tree`, below the segments `path`, as the name it imports and the name it gives it; a rename to `_` gives none.
fn renames(tree: &syn::UseTree, path: &mut Vec<String>, into: &mut Vec<(String, String)>) {
    match tree {
        syn::UseTree::Path(step) => {
            path.push(name(&step.ident));
            renames(&step.tree, path, into);
            path.pop();
        },
        syn::UseTree::Rename(renamed) => {
            let to = name(&renamed.rename);
            if to != "_" {
                into.push((imported(path, &name(&renamed.ident)), to));
            }
        },
        syn::UseTree::Group(group) => {
            for item in &group.items {
                renames(item, path, into);
            }
        },
        syn::UseTree::Name(_) | syn::UseTree::Glob(_) => {},
    }
}

/// The name of what the segment `segment` below the segments `path` imports: the segment itself, or for `self` the one above it.
fn imported(path: &[String], segment: &str) -> String {
    if segment == "self" {
        path.last().cloned().unwrap_or_default()
    } else {
        segment.to_owned()
    }
}

/// A search for a path segment of the sought meaning that receives a type parameter where that meaning makes it matter.
struct Forwarded<'a> {
    /// The names of the tree.
    names: &'a Names,
    /// The alias's type parameters.
    parameters: &'a BTreeSet<String>,
    /// [`Meaning::Pointer`], which owns any of its arguments, or [`Meaning::Outcome`], whose error is its second.
    meaning: Meaning,
    /// The first segment found.
    found: Option<String>,
}

impl Visit<'_> for Forwarded<'_> {
    fn visit_path_segment(&mut self, segment: &syn::PathSegment) {
        let named = name(&segment.ident);
        if self.found.is_none() && self.names.meaning(&named) == Some(self.meaning) {
            let arguments = type_arguments(segment);
            let receives = if self.meaning == Meaning::Outcome {
                arguments
                    .get(1)
                    .is_some_and(|error| uses_parameter(error, self.parameters))
            } else {
                arguments
                    .iter()
                    .any(|argument| uses_parameter(argument, self.parameters))
            };
            if receives {
                self.found = Some(named);
            }
        }
        syn::visit::visit_path_segment(self, segment);
    }
}

/// Whether some path segment in `held` is one of `parameters`.
fn uses_parameter(held: &syn::Type, parameters: &BTreeSet<String>) -> bool {
    let mut uses = Uses {
        parameters,
        found: false,
    };
    uses.visit_type(held);
    uses.found
}

/// Whether `held` is exactly one of `parameters`.
fn is_parameter(held: &syn::Type, parameters: &BTreeSet<String>) -> bool {
    let syn::Type::Path(path) = unwrapped(held) else {
        return false;
    };
    path.path
        .get_ident()
        .is_some_and(|ident| parameters.contains(&name(ident)))
}

/// A search for a path segment that is one of a set of type parameters.
struct Uses<'a> {
    /// The parameters.
    parameters: &'a BTreeSet<String>,
    /// Whether one was found.
    found: bool,
}

impl Visit<'_> for Uses<'_> {
    fn visit_path_segment(&mut self, segment: &syn::PathSegment) {
        self.found |= self.parameters.contains(&name(&segment.ident));
        syn::visit::visit_path_segment(self, segment);
    }
}

/// The enum and variant `path` names, `Self` read as `own`.
fn owned_variant(path: &syn::Path, own: Option<&str>) -> Option<(String, String)> {
    let mut segments = path.segments.iter().rev();
    let variant = name(&segments.next()?.ident);
    let owner = name(&segments.next()?.ident);
    if owner == "Self" {
        Some((own?.to_owned(), variant))
    } else {
        Some((owner, variant))
    }
}

/// What `docs/public-api.toml` says of the published types: which of them are closed, and what in its list cannot be read.
#[derive(Debug, Default)]
struct Contract {
    /// Whether the file has a `closed` list.
    listed: bool,
    /// Each type the list names, as its library and its name, with the line naming it.
    closed: BTreeMap<(String, String), usize>,
    /// Each line that does not say what it should, with what is wrong with it.
    problems: Vec<(usize, String)>,
}

impl Contract {
    /// Read the list from the repository at `root`; a repository without the file closes nothing.
    fn read(root: &Path) -> io::Result<Self> {
        match fs::read_to_string(root.join(CONTRACT)) {
            Ok(text) => Ok(Self::parse(&text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    /// Read the `closed` list among the keys before the file's first table.
    fn parse(text: &str) -> Self {
        let mut contract = Self::default();
        let mut open = false;
        let mut last = 0_usize;
        for (number, raw) in (1_usize..).zip(text.lines()) {
            last = number;
            let line = shared::before_comment(raw).trim();
            if open {
                open = contract.entries(line, number);
                continue;
            }
            if line.starts_with('[') {
                break;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if key.trim() != CLOSED {
                continue;
            }
            if contract.listed {
                contract
                    .problems
                    .push((number, format!("a second `{CLOSED}` list")));
                continue;
            }
            contract.listed = true;
            match value.trim().strip_prefix('[') {
                Some(rest) => open = contract.entries(rest, number),
                None => contract.problems.push((
                    number,
                    format!("`{CLOSED}` is a list of strings, written `{CLOSED} = [ … ]`"),
                )),
            }
        }
        if open {
            contract.problems.push((
                last,
                format!("the `{CLOSED}` list is never closed with `]`"),
            ));
        }
        contract
    }

    /// Read the entries on one line of the list, and say whether the list goes on past it.
    fn entries(&mut self, line: &str, number: usize) -> bool {
        let (body, goes_on) = match line.split_once(']') {
            Some((body, rest)) => {
                if !rest.trim().is_empty() {
                    self.problems.push((
                        number,
                        format!("`{}` follows the end of the `{CLOSED}` list", rest.trim()),
                    ));
                }
                (body, false)
            },
            None => (line, true),
        };
        for item in body
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
        {
            match shared::basic_string(item).and_then(qualified) {
                Some(named) => {
                    let written = format!("{}::{}", named.0, named.1);
                    if self.closed.insert(named, number).is_some() {
                        self.problems
                            .push((number, format!("lists `{written}` a second time")));
                    }
                },
                None => self.problems.push((
                    number,
                    format!(
                        "`{item}` is not a published type's name, written `\"jlreq::Name\"` or \
                         `\"jlreq_core::Name\"`"
                    ),
                )),
            }
        }
        goes_on
    }

    /// Whether the list closes `type_name` of `library`.
    fn closes(&self, library: &str, type_name: &str) -> bool {
        self.closed
            .contains_key(&(library.to_owned(), type_name.to_owned()))
    }

    /// What the list says that the tree does not, for each library whose `src/lib.rs` the tree holds.
    fn violations(&self, tree: &Tree<'_>, declared: &[Declared]) -> Vec<Finding> {
        let held: Vec<&str> = PUBLISHED
            .iter()
            .filter(|(directory, _)| {
                let root = format!("{directory}lib.rs");
                tree.sources.iter().any(|source| source.path == root)
            })
            .map(|(_, library)| *library)
            .collect();
        if held.is_empty() {
            return Vec::new();
        }
        let at = |line: usize, message: String| Finding {
            file: CONTRACT.to_owned(),
            line,
            kind: Kind::SemverOpenness,
            message,
        };
        let mut found: Vec<Finding> = self
            .problems
            .iter()
            .map(|(line, problem)| at(*line, problem.clone()))
            .collect();
        if !self.listed {
            found.push(at(
                1,
                format!(
                    "has no `{CLOSED} = [ … ]` list before its first table, so no reader can tell \
                     which published types are closed"
                ),
            ));
        }
        for ((library, type_name), line) in &self.closed {
            if !held.contains(&library.as_str()) {
                continue;
            }
            let present = declared
                .iter()
                .any(|one| one.library == library && one.name == *type_name);
            if !present {
                found.push(at(
                    *line,
                    format!(
                        "lists `{library}::{type_name}`, and {library} declares no `pub` struct or \
                         enum of that name"
                    ),
                ));
            }
        }
        found
    }
}

/// A list entry read as a published library's name and a type's.
fn qualified(entry: &str) -> Option<(String, String)> {
    let (library, type_name) = entry.split_once("::")?;
    let known = PUBLISHED.iter().any(|(_, published)| *published == library);
    let plain = !type_name.is_empty()
        && type_name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_');
    (known && plain).then(|| (library.to_owned(), type_name.to_owned()))
}

/// One `pub` struct or enum a published library declares at a module's level.
#[derive(Debug, Clone)]
struct Declared {
    /// The library, as its callers write it.
    library: &'static str,
    /// The type's name.
    name: String,
}

/// What every walk reads besides its own file.
#[derive(Debug, Clone, Copy)]
struct Context<'a> {
    /// The names of the tree.
    names: &'a Names,
    /// The closed list.
    contract: &'a Contract,
}

/// The walk over one file.
struct Walk<'a> {
    /// The file.
    source: &'a Source,
    /// The names of the tree.
    names: &'a Names,
    /// The closed list.
    contract: &'a Contract,
    /// Where each finding is put.
    found: &'a mut Vec<Finding>,
    /// Every `pub` type the file declares for a published library.
    declared: Vec<Declared>,
    /// The published library the file belongs to, if it does.
    published: Option<&'static str>,
    /// Whether the file is under a package's `tests/` or `examples/`.
    measuring: bool,
    /// The crate the file belongs to, as [`home`] names crates.
    home: String,
    /// Where the trait objects no owner holds are: each is borrowed, named by an alias or an `impl`, or excused.
    excused: BTreeSet<(usize, usize)>,
    /// The path segments whose arguments the walk is inside, innermost last.
    owners: Vec<String>,
    /// The self type of each `impl` the walk is inside, innermost last.
    selves: Vec<Option<String>>,
    /// The enums each function or constant the walk is inside matches exhaustively, innermost last.
    ///
    /// It holds one entry for each function body and constant or static initializer the walk is inside, so it is empty outside them all.
    guards: Vec<BTreeSet<String>>,
    /// Whether the walk is inside a `#[cfg(test)]` module.
    tests: bool,
}

impl<'a> Walk<'a> {
    /// A walk over `source`.
    fn new(source: &'a Source, context: Context<'a>, found: &'a mut Vec<Finding>) -> Self {
        Self {
            source,
            names: context.names,
            contract: context.contract,
            found,
            declared: Vec::new(),
            published: PUBLISHED
                .iter()
                .find(|(directory, _)| source.path.starts_with(directory))
                .map(|(_, library)| *library),
            measuring: measuring(&source.path),
            home: home(&source.path),
            excused: BTreeSet::new(),
            owners: Vec::new(),
            selves: Vec::new(),
            guards: Vec::new(),
            tests: false,
        }
    }

    /// Record a finding of `kind` at `span`.
    fn note(&mut self, span: Span, kind: Kind, message: String) {
        self.found
            .push(Finding::at(self.source, span, kind, message));
    }

    /// The self type of the innermost `impl`, if it is a named type.
    fn own(&self) -> Option<String> {
        self.selves.last().cloned().flatten()
    }

    /// The enums matched exhaustively by what `visit` walks, `Self` read as `own`.
    fn covered(&self, own: Option<&str>, visit: impl FnOnce(&mut Guards<'_>)) -> BTreeSet<String> {
        let mut guards = Guards {
            names: self.names,
            own,
            home: &self.home,
            covered: BTreeSet::new(),
        };
        visit(&mut guards);
        guards.covered
    }

    /// Mark the trait object `held` is, if it is one, as held by no owner.
    fn excuse(&mut self, held: &syn::Type) {
        if let Some(span) = self.names.object_span(held) {
            self.excused.insert(place(span));
        }
    }

    /// Record the trait object `written` at `span`, unless it is excused.
    fn object(&mut self, span: Span, written: &str) {
        if self.excused.contains(&place(span)) {
            return;
        }
        let message = match self.owners.last() {
            Some(owner) => format!("{written} owned by `{owner}`"),
            None => format!("{written} held by value"),
        };
        self.note(span, Kind::OwnedTraitObject, message);
    }

    /// Excuse `Box<dyn Error>` as the error a `#[test]` function, or a test's or an example's `fn main`, returns in its `Result`.
    fn excuse_return(&mut self, attributes: &[syn::Attribute], signature: &syn::Signature) {
        let tested = attributes
            .iter()
            .any(|attribute| attribute.path().is_ident("test"));
        let main = self.measuring && signature.ident == "main";
        if !tested && !main {
            return;
        }
        if let syn::ReturnType::Type(_, returned) = &signature.output {
            if let Some(span) = boxed_error(returned) {
                self.excused.insert(place(span));
            }
        }
    }

    /// Enter a function body or an initializer that matches the enums `covered` exhaustively.
    fn enter(&mut self, covered: BTreeSet<String>) {
        self.guards.push(covered);
    }

    /// Leave what [`Walk::enter`] entered.
    fn leave(&mut self) {
        self.guards.pop();
    }

    /// Record a type alias refused as any of the alias kinds.
    fn alias(&mut self, item: &syn::ItemType) {
        let written = format!(
            "type {}{}",
            name(&item.ident),
            generic_names(&item.generics)
        );
        for (kind, what) in self
            .names
            .alias_kinds(&item.ty, &parameters(&item.generics))
        {
            self.note(item.ident.span(), kind, format!("`{written}` {what}"));
        }
    }

    /// Record every renamed import in `tree`, below the segments `path`, that renames a refused shape.
    fn renamed(&mut self, tree: &syn::UseTree, path: &mut Vec<String>) {
        match tree {
            syn::UseTree::Path(step) => {
                path.push(name(&step.ident));
                self.renamed(&step.tree, path);
                path.pop();
            },
            syn::UseTree::Rename(renamed) => {
                let to = name(&renamed.rename);
                let segment = name(&renamed.ident);
                let original = imported(path, &segment);
                let kind = rename_kind(self.names.meaning(&original));
                if let (Some(kind), false) = (kind, to == "_") {
                    let mut written = path.clone();
                    written.push(segment);
                    self.note(
                        renamed.rename.span(),
                        kind,
                        format!("`use {} as {to}` renames `{original}`", written.join("::")),
                    );
                }
            },
            syn::UseTree::Group(group) => {
                for item in &group.items {
                    self.renamed(item, path);
                }
            },
            syn::UseTree::Name(_) | syn::UseTree::Glob(_) => {},
        }
    }

    /// Record `Option<bool>` at `segment`, when it spells one.
    fn tri_state(&mut self, segment: &syn::PathSegment) {
        let named = name(&segment.ident);
        if self.names.meaning(&named) != Some(Meaning::Optional) {
            return;
        }
        let Some(held) = type_arguments(segment).first().copied() else {
            return;
        };
        if !self.names.is_truth(held) {
            return;
        }
        let written = format!("{named}<{}>", render(held, Style::Full));
        let message = if written == "Option<bool>" {
            String::from("`Option<bool>`")
        } else {
            format!("`{written}`, which is `Option<bool>`")
        };
        self.note(segment.ident.span(), Kind::TriStateBool, message);
    }

    /// Record `elements`, written at `span`, if they name every variant of one enum and nothing beside them matches it exhaustively.
    fn list<'e>(&mut self, elements: impl Iterator<Item = &'e syn::Expr>, span: Span) {
        let own = self.own();
        let Some((owner, variants)) = self.names.listed(elements, own.as_deref(), &self.home)
        else {
            return;
        };
        let distinct: BTreeSet<String> = variants.iter().cloned().collect();
        if distinct.len() != variants.len() || variants.len() < MIN_ENUM_VARIANTS {
            return;
        }
        let matching: Vec<&Shape> = self
            .names
            .shapes(&owner, &self.home)
            .into_iter()
            .filter(|shape| shape.is_listed_by(&distinct))
            .collect();
        let unmatchable = matching
            .iter()
            .all(|shape| shape.open && shape.home != self.home);
        let guarded = self
            .guards
            .last()
            .is_some_and(|covered| covered.contains(&owner));
        if matching.is_empty() || unmatchable || guarded {
            return;
        }
        self.note(
            span,
            Kind::VariantListComplete,
            format!(
                "a hand-written list of all {count} variants of `{owner}`, and no exhaustive \
                 `match` over `{owner}` beside it",
                count = variants.len()
            ),
        );
    }

    /// Record an `ALL` constant of an enum's `impl` whose list misses or repeats a variant.
    fn all(&mut self, value: &syn::Expr) {
        let Some(own) = self.own() else {
            return;
        };
        let Some(array) = array_of(value) else {
            return;
        };
        let Some((owner, variants)) = self
            .names
            .listed(array.elems.iter(), Some(&own), &self.home)
        else {
            return;
        };
        let shapes = self.names.shapes(&owner, &self.home);
        let distinct: BTreeSet<String> = variants.iter().cloned().collect();
        let complete = distinct.len() == variants.len()
            && shapes.iter().any(|shape| shape.is_listed_by(&distinct));
        let Some(shape) = shapes.first() else {
            return;
        };
        if owner != own || complete {
            return;
        }
        let missing: Vec<&str> = shape
            .variants
            .iter()
            .filter(|variant| !distinct.contains(*variant))
            .map(String::as_str)
            .collect();
        let repeated: BTreeSet<&str> = variants
            .iter()
            .filter(|variant| variants.iter().filter(|other| other == variant).count() > 1)
            .map(String::as_str)
            .collect();
        let mut gaps = Vec::new();
        if !missing.is_empty() {
            gaps.push(format!("misses `{}`", missing.join("`, `")));
        }
        if !repeated.is_empty() {
            let repeated: Vec<&str> = repeated.into_iter().collect();
            gaps.push(format!("repeats `{}`", repeated.join("`, `")));
        }
        self.note(
            array.bracket_token.span.open(),
            Kind::VariantListComplete,
            format!(
                "`{owner}::{WHOLE}` claims every variant of `{owner}` and {}",
                gaps.join(" and ")
            ),
        );
    }

    /// Record `#[non_exhaustive]` where it says nothing, and a published type that is neither marked nor closed.
    fn openness(&mut self, declared: &Declaration<'_>) {
        let marked = open_mark(declared.attributes);
        let public = is_public(declared.visibility);
        let type_name = name(declared.ident);
        if let Some(span) = marked {
            if !public {
                self.note(
                    span,
                    Kind::SemverOpenness,
                    format!(
                        "`#[{OPEN}]` on `{type_name}`, which is not `pub`: no other crate sees it, \
                         so there is nothing for the mark to keep open"
                    ),
                );
            } else if declared.sealed {
                self.note(
                    span,
                    Kind::SemverOpenness,
                    format!(
                        "`#[{OPEN}]` on `{type_name}`, whose fields are all private: no other \
                         crate can build it or name every field already"
                    ),
                );
            }
        }
        let Some(library) = self.published else {
            return;
        };
        if !public || !self.guards.is_empty() || self.tests {
            return;
        }
        self.declared.push(Declared {
            library,
            name: type_name.clone(),
        });
        let listed = self.contract.closes(library, &type_name);
        match (listed, marked) {
            (false, None) if !declared.sealed => self.note(
                declared.ident.span(),
                Kind::SemverOpenness,
                format!(
                    "`pub {what} {type_name}` is neither `#[{OPEN}]` nor listed in `{CLOSED}` in \
                     {CONTRACT}",
                    what = declared.what
                ),
            ),
            (true, Some(span)) => self.note(
                span,
                Kind::SemverOpenness,
                format!(
                    "`{library}::{type_name}` is listed in `{CLOSED}` in {CONTRACT} and carries \
                     `#[{OPEN}]`; a type is one or the other"
                ),
            ),
            (true, None) if declared.sealed => self.note(
                declared.ident.span(),
                Kind::SemverOpenness,
                format!(
                    "`{library}::{type_name}` is listed in `{CLOSED}` in {CONTRACT}, and its fields \
                     are all private, so no list can close it"
                ),
            ),
            _ => {},
        }
    }

    /// Record a `pub` constant or static of a published library that lists every variant of one of the library's own `#[non_exhaustive]` enums, or is that enum's `ALL`.
    fn published_list(&mut self, item: &Constant<'_>) {
        let Some(library) = self.published else {
            return;
        };
        if !is_public(item.visibility) || !self.guards.is_empty() || self.tests {
            return;
        }
        let own = self.own();
        let Some(listed) = listed_enum(item.held, own.as_deref()) else {
            return;
        };
        let open: Vec<&Shape> = self
            .names
            .shapes(&listed, &self.home)
            .into_iter()
            .filter(|shape| shape.open && shape.home == self.home)
            .collect();
        let whole = item.ident == WHOLE
            || array_of(item.value)
                .and_then(|array| {
                    self.names
                        .listed(array.elems.iter(), own.as_deref(), &self.home)
                })
                .is_some_and(|(owner, variants)| {
                    let distinct: BTreeSet<String> = variants.iter().cloned().collect();
                    owner == listed
                        && distinct.len() == variants.len()
                        && open.iter().any(|shape| shape.is_listed_by(&distinct))
                });
        if !open.is_empty() && whole {
            self.note(
                item.ident.span(),
                Kind::SemverOpenness,
                format!(
                    "`{}` publishes every variant of `{library}::{listed}`, which is `#[{OPEN}]`: \
                     a list of every variant is the promise the mark withdraws",
                    name(item.ident)
                ),
            );
        }
    }

    /// Record an `impl` of an erasing trait for a newtype, or of `From` turning a newtype back into what it wraps.
    fn erasure(&mut self, item: &syn::ItemImpl) {
        let Some((path, _)) = &item.trait_ else {
            return;
        };
        let Some(segment) = path.segments.last() else {
            return;
        };
        let Some(erasing) = self.names.trait_named(&name(&segment.ident)) else {
            return;
        };
        let Some(target) = last_segment(&item.self_ty).map(|last| name(&last.ident)) else {
            return;
        };
        let written = render_path(path, Style::Last);
        let into = render(&item.self_ty, Style::Last);
        if erasing == FROM {
            let from = type_arguments(segment)
                .first()
                .and_then(|argument| last_segment(argument))
                .map(|last| name(&last.ident));
            let Some(from) = from else {
                return;
            };
            let wrapped = self.names.wrapped(&from, &self.home);
            let erased = wrapped.contains(&into) || PRIMITIVES.contains(&target.as_str());
            if !wrapped.is_empty() && erased {
                self.note(
                    segment.ident.span(),
                    Kind::ImplicitScalarErasure,
                    format!(
                        "`impl {written} for {into}` turns the newtype `{from}` back into `{into}`"
                    ),
                );
            }
            return;
        }
        let wrapped = self.names.wrapped(&target, &self.home);
        if !wrapped.is_empty() {
            self.note(
                segment.ident.span(),
                Kind::ImplicitScalarErasure,
                format!(
                    "`impl {written} for {into}` hands out what the newtype `{target}` wraps, `{}`",
                    wrapped.join("` or `")
                ),
            );
        }
    }

    /// Walk a macro's tokens: as code when they parse as expressions or statements, and as tokens otherwise.
    fn expand(&mut self, invocation: &syn::Macro) {
        if invocation.path.is_ident("macro_rules") {
            self.tokens(&invocation.tokens);
        } else if let Ok(elements) =
            invocation.parse_body_with(Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated)
        {
            if let Some(last) = invocation.path.segments.last() {
                if last.ident == "vec" {
                    self.list(elements.iter(), last.ident.span());
                }
            }
            for element in &elements {
                self.visit_expr(element);
            }
        } else if let Ok(statements) = invocation.parse_body_with(syn::Block::parse_within) {
            for statement in &statements {
                self.visit_stmt(statement);
            }
        } else {
            self.tokens(&invocation.tokens);
        }
    }

    /// Read a stream of tokens no parser took, for the shapes a token can show.
    fn tokens(&mut self, tokens: &TokenStream) {
        let mut pieces = Vec::new();
        flatten(tokens, &mut pieces);
        let local = local_newtypes(&pieces);
        for (index, piece) in pieces.iter().enumerate() {
            let Piece::Word(word, span) = piece else {
                continue;
            };
            match word.as_str() {
                "dyn" => self.token_object(&pieces, index, *span),
                "type" => self.token_alias(&pieces, index),
                "impl" => self.token_erasure(&pieces, index, &local),
                "use" => self.token_renames(&pieces, index),
                _ => self.token_tri_state(&pieces, index),
            }
        }
    }

    /// Record the `dyn` at `index` of `pieces` unless a reference or a raw pointer holds it, an alias names it, or an `impl` is written for it.
    fn token_object(&mut self, pieces: &[Piece], index: usize, span: Span) {
        let mut cursor = index;
        loop {
            match previous(pieces, cursor) {
                Some((at, Piece::Open(Delimiter::Parenthesis))) => cursor = at,
                Some((at, Piece::Word(word, _))) if word == "mut" || word == "const" => {
                    cursor = at;
                },
                Some((at, Piece::Word(..))) => match previous(pieces, at) {
                    Some((tick, Piece::Mark('\''))) => cursor = tick,
                    _ => break,
                },
                _ => break,
            }
        }
        match previous(pieces, cursor) {
            Some((_, Piece::Mark('&' | '*'))) => {},
            Some((_, Piece::Word(word, _))) if word == "impl" || word == "for" => {},
            Some((at, Piece::Mark('='))) => match alias_named(pieces, at) {
                Some((alias, alias_span)) => self.note(
                    alias_span,
                    Kind::TraitObjectAlias,
                    format!("`type {alias}` names a trait object, in a macro's tokens"),
                ),
                None => self.token_owned(span),
            },
            _ => self.token_owned(span),
        }
    }

    /// Record a `dyn` in a macro's tokens that nothing borrows.
    fn token_owned(&mut self, span: Span) {
        self.note(
            span,
            Kind::OwnedTraitObject,
            String::from("`dyn` in a macro's tokens, and no reference holds it"),
        );
    }

    /// Record the `type` at `index` of `pieces` when its target is one of the refused shapes.
    fn token_alias(&mut self, pieces: &[Piece], index: usize) {
        let Some((alias, alias_span, generic, target)) = alias_head(pieces, index) else {
            return;
        };
        let Some((head, after)) =
            skip_borrow(pieces, target).and_then(|start| path_head(pieces, start))
        else {
            return;
        };
        let kind = match self.names.meaning(&head) {
            Some(Meaning::Text) => Some(Kind::StringAlias),
            Some(Meaning::Outcome) => Some(Kind::ResultAlias),
            Some(Meaning::Object) => Some(Kind::TraitObjectAlias),
            Some(Meaning::Pointer) => {
                if self.token_text_argument(pieces, after) {
                    Some(Kind::StringAlias)
                } else if generic {
                    Some(Kind::OwnedPointerAlias)
                } else {
                    None
                }
            },
            _ => (head == "Cow" && self.token_text_argument(pieces, after))
                .then_some(Kind::StringAlias),
        };
        if let Some(kind) = kind {
            self.note(
                alias_span,
                kind,
                format!("`type {alias}` is `{head}`, in a macro's tokens"),
            );
        }
    }

    /// Whether the first type argument opened at `index` of `pieces` is text.
    fn token_text_argument(&self, pieces: &[Piece], index: usize) -> bool {
        first_argument(pieces, index)
            .is_some_and(|head| self.names.meaning(&head) == Some(Meaning::Text))
    }

    /// Record every renamed import of a refused shape in the `use` at `index` of `pieces`.
    fn token_renames(&mut self, pieces: &[Piece], index: usize) {
        for (cursor, piece) in pieces.iter().enumerate().skip(index).skip(1) {
            match piece {
                Piece::Mark(';') => return,
                Piece::Word(word, _) if word == "as" => {
                    let original = match previous(pieces, cursor) {
                        Some((at, Piece::Word(segment, _))) if segment == "self" => {
                            enclosing_segment(pieces, at)
                        },
                        Some((_, Piece::Word(segment, _))) => segment.clone(),
                        _ => String::new(),
                    };
                    if let Some(Piece::Word(to, span)) = ahead(pieces, cursor, 1) {
                        let kind = rename_kind(self.names.meaning(&original));
                        if let (Some(kind), false) = (kind, to == "_") {
                            self.note(
                                *span,
                                kind,
                                format!(
                                    "`use … {original} as {to}` renames `{original}`, in a \
                                     macro's tokens"
                                ),
                            );
                        }
                    }
                },
                Piece::Word(..)
                | Piece::Mark(_)
                | Piece::Open(_)
                | Piece::Close
                | Piece::Literal => {},
            }
        }
    }

    /// Record `Option<bool>` spelled from the word at `index` of `pieces`.
    fn token_tri_state(&mut self, pieces: &[Piece], index: usize) {
        let next = |step: usize| ahead(pieces, index, step);
        let (Some(Piece::Word(option, span)), Some(Piece::Mark('<'))) = (next(0), next(1)) else {
            return;
        };
        let (Some(Piece::Word(truth, _)), Some(Piece::Mark('>'))) = (
            next(FIRST_GENERIC_ARGUMENT_OFFSET),
            next(FIRST_GENERIC_ARGUMENT_CLOSE_OFFSET),
        ) else {
            return;
        };
        let optional = self.names.meaning(option) == Some(Meaning::Optional);
        if optional && self.names.meaning(truth) == Some(Meaning::Truth) {
            self.note(
                *span,
                Kind::TriStateBool,
                format!("`{option}<{truth}>`, in a macro's tokens"),
            );
        }
    }

    /// Record the `impl` at `index` of `pieces` when it implements an erasing trait for a newtype, or `From` out of one.
    fn token_erasure(
        &mut self,
        pieces: &[Piece],
        index: usize,
        local: &BTreeMap<String, Vec<String>>,
    ) {
        let Some(written) = token_impl(pieces, index) else {
            return;
        };
        let Some(erasing) = self.names.trait_named(&written.trait_name) else {
            return;
        };
        let newtype = |named: &str| {
            local
                .get(named)
                .cloned()
                .unwrap_or_else(|| self.names.wrapped(named, &self.home))
        };
        let erased = if erasing == FROM {
            written
                .argument
                .as_deref()
                .map(newtype)
                .is_some_and(|wrapped| {
                    !wrapped.is_empty()
                        && (wrapped.contains(&written.target)
                            || PRIMITIVES.contains(&written.target.as_str()))
                })
        } else {
            !newtype(&written.target).is_empty()
        };
        if erased {
            self.note(
                written.span,
                Kind::ImplicitScalarErasure,
                format!(
                    "`impl {} for {}` erases a newtype, in a macro's tokens",
                    written.trait_name, written.target
                ),
            );
        }
    }
}

/// What a declaration of a struct or an enum says that its openness depends on.
struct Declaration<'a> {
    /// `struct` or `enum`.
    what: &'static str,
    /// Its attributes.
    attributes: &'a [syn::Attribute],
    /// Its visibility.
    visibility: &'a syn::Visibility,
    /// Its name.
    ident: &'a syn::Ident,
    /// Whether it is a struct with at least one field and no `pub` one, which no other crate can build or name every field of.
    sealed: bool,
}

/// What a constant or a static says that a published list depends on.
struct Constant<'a> {
    /// Its visibility.
    visibility: &'a syn::Visibility,
    /// Its name.
    ident: &'a syn::Ident,
    /// Its type.
    held: &'a syn::Type,
    /// Its value.
    value: &'a syn::Expr,
}

impl<'ast> Visit<'ast> for Walk<'_> {
    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        self.excuse_return(&item.attrs, &item.sig);
        let covered = self.covered(None, |guards| guards.visit_block(&item.block));
        self.enter(covered);
        syn::visit::visit_item_fn(self, item);
        self.leave();
    }

    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        self.excuse_return(&item.attrs, &item.sig);
        let own = self.own();
        let covered = self.covered(own.as_deref(), |guards| {
            guards.visit_block(&item.block);
        });
        self.enter(covered);
        syn::visit::visit_impl_item_fn(self, item);
        self.leave();
    }

    fn visit_trait_item_fn(&mut self, item: &'ast syn::TraitItemFn) {
        let covered = item.default.as_ref().map_or_else(BTreeSet::new, |block| {
            self.covered(None, |guards| guards.visit_block(block))
        });
        self.enter(covered);
        syn::visit::visit_trait_item_fn(self, item);
        self.leave();
    }

    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.published_list(&Constant {
            visibility: &item.vis,
            ident: &item.ident,
            held: &item.ty,
            value: &item.expr,
        });
        let covered = self.covered(None, |guards| guards.visit_expr(&item.expr));
        self.enter(covered);
        syn::visit::visit_item_const(self, item);
        self.leave();
    }

    fn visit_impl_item_const(&mut self, item: &'ast syn::ImplItemConst) {
        self.published_list(&Constant {
            visibility: &item.vis,
            ident: &item.ident,
            held: &item.ty,
            value: &item.expr,
        });
        if item.ident == WHOLE {
            self.all(&item.expr);
        }
        let own = self.own();
        let covered = self.covered(own.as_deref(), |guards| {
            guards.visit_expr(&item.expr);
        });
        self.enter(covered);
        syn::visit::visit_impl_item_const(self, item);
        self.leave();
    }

    fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
        self.published_list(&Constant {
            visibility: &item.vis,
            ident: &item.ident,
            held: &item.ty,
            value: &item.expr,
        });
        let covered = self.covered(None, |guards| guards.visit_expr(&item.expr));
        self.enter(covered);
        syn::visit::visit_item_static(self, item);
        self.leave();
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        self.excuse(&item.self_ty);
        self.erasure(item);
        self.selves
            .push(last_segment(&item.self_ty).map(|last| name(&last.ident)));
        syn::visit::visit_item_impl(self, item);
        self.selves.pop();
    }

    fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
        self.selves.push(None);
        syn::visit::visit_item_trait(self, item);
        self.selves.pop();
    }

    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        let outer = self.tests;
        self.tests = outer || item.attrs.iter().any(is_cfg_test);
        syn::visit::visit_item_mod(self, item);
        self.tests = outer;
    }

    fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
        let fields: Vec<&syn::Field> = item.fields.iter().collect();
        let sealed = !fields.is_empty() && fields.iter().all(|field| !is_public(&field.vis));
        self.openness(&Declaration {
            what: "struct",
            attributes: &item.attrs,
            visibility: &item.vis,
            ident: &item.ident,
            sealed,
        });
        syn::visit::visit_item_struct(self, item);
    }

    fn visit_item_enum(&mut self, item: &'ast syn::ItemEnum) {
        self.openness(&Declaration {
            what: "enum",
            attributes: &item.attrs,
            visibility: &item.vis,
            ident: &item.ident,
            sealed: false,
        });
        if !is_public(&item.vis) {
            let enum_name = name(&item.ident);
            for variant in &item.variants {
                if let Some(span) = open_mark(&variant.attrs) {
                    self.note(
                        span,
                        Kind::SemverOpenness,
                        format!(
                            "`#[{OPEN}]` on `{enum_name}::{}`, a variant of an enum that is not \
                             `pub`: no other crate sees it",
                            name(&variant.ident)
                        ),
                    );
                }
            }
        }
        syn::visit::visit_item_enum(self, item);
    }

    fn visit_item_type(&mut self, item: &'ast syn::ItemType) {
        self.alias(item);
        self.excuse(&item.ty);
        syn::visit::visit_item_type(self, item);
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.renamed(&item.tree, &mut Vec::new());
        syn::visit::visit_item_use(self, item);
    }

    fn visit_type_reference(&mut self, reference: &'ast syn::TypeReference) {
        self.excuse(&reference.elem);
        syn::visit::visit_type_reference(self, reference);
    }

    fn visit_type_ptr(&mut self, pointer: &'ast syn::TypePtr) {
        self.excuse(&pointer.elem);
        syn::visit::visit_type_ptr(self, pointer);
    }

    fn visit_qself(&mut self, qself: &'ast syn::QSelf) {
        self.excuse(&qself.ty);
        syn::visit::visit_qself(self, qself);
    }

    fn visit_type_trait_object(&mut self, object: &'ast syn::TypeTraitObject) {
        let written = format!("`dyn {}`", bounds(&object.bounds, Style::Full));
        self.object(object_start(object), &written);
        syn::visit::visit_type_trait_object(self, object);
    }

    fn visit_type_path(&mut self, path: &'ast syn::TypePath) {
        if path.qself.is_none() {
            if let Some(last) = path.path.segments.last() {
                let alias = name(&last.ident);
                if self.names.meaning(&alias) == Some(Meaning::Object) {
                    let written = format!("`{alias}`, an alias of a trait object,");
                    self.object(last.ident.span(), &written);
                }
            }
        }
        syn::visit::visit_type_path(self, path);
    }

    fn visit_path_segment(&mut self, segment: &'ast syn::PathSegment) {
        self.tri_state(segment);
        self.owners.push(name(&segment.ident));
        syn::visit::visit_path_segment(self, segment);
        self.owners.pop();
    }

    fn visit_expr_array(&mut self, array: &'ast syn::ExprArray) {
        self.list(array.elems.iter(), array.bracket_token.span.open());
        syn::visit::visit_expr_array(self, array);
    }

    fn visit_macro(&mut self, invocation: &'ast syn::Macro) {
        self.expand(invocation);
        syn::visit::visit_macro(self, invocation);
    }
}

/// Every enum a `match` covers whole in one body: every variant named, and no arm catching the rest.
struct Guards<'a> {
    /// The names of the tree.
    names: &'a Names,
    /// The self type of the `impl` the body is in.
    own: Option<&'a str>,
    /// The crate the body is in.
    home: &'a str,
    /// The enums covered.
    covered: BTreeSet<String>,
}

impl Visit<'_> for Guards<'_> {
    fn visit_expr_match(&mut self, matching: &syn::ExprMatch) {
        let mut named: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut rest = false;
        for arm in &matching.arms {
            rest |= arm_variants(&arm.pat, self.own, &mut named);
        }
        if !rest {
            for (owner, variants) in named {
                let whole = self
                    .names
                    .shapes(&owner, self.home)
                    .iter()
                    .any(|shape| shape.is_listed_by(&variants));
                if whole {
                    self.covered.insert(owner);
                }
            }
        }
        syn::visit::visit_expr_match(self, matching);
    }
}

/// Collect the variants the arm pattern `pattern` names into `into`, and say whether the pattern catches whatever it does not name.
fn arm_variants(
    pattern: &syn::Pat,
    own: Option<&str>,
    into: &mut BTreeMap<String, BTreeSet<String>>,
) -> bool {
    if let syn::Pat::Or(alternatives) = pattern {
        let mut rest = false;
        for case in &alternatives.cases {
            rest |= arm_variants(case, own, into);
        }
        return rest;
    }
    if let Some(inner) = enclosed_pattern(pattern) {
        return arm_variants(inner, own, into);
    }
    if let syn::Pat::Ident(binding) = pattern {
        return match &binding.subpat {
            Some((_, inner)) => arm_variants(inner, own, into),
            None => true,
        };
    }
    if matches!(pattern, syn::Pat::Wild(_)) {
        return true;
    }
    let named = pattern_path(pattern).and_then(|path| owned_variant(path, own));
    if let Some((owner, variant)) = named {
        into.entry(owner).or_default().insert(variant);
    }
    false
}

/// The pattern `pattern` holds in parentheses or behind a reference.
fn enclosed_pattern(pattern: &syn::Pat) -> Option<&syn::Pat> {
    if let syn::Pat::Paren(inner) = pattern {
        return Some(&inner.pat);
    }
    if let syn::Pat::Reference(inner) = pattern {
        return Some(&inner.pat);
    }
    None
}

/// The path a pattern names a variant by: a path, a tuple struct's or a struct's.
const fn pattern_path(pattern: &syn::Pat) -> Option<&syn::Path> {
    if let syn::Pat::Path(named) = pattern {
        return Some(&named.path);
    }
    if let syn::Pat::TupleStruct(named) = pattern {
        return Some(&named.path);
    }
    if let syn::Pat::Struct(named) = pattern {
        return Some(&named.path);
    }
    None
}

/// The expression `element` holds behind a reference, in parentheses or in an invisible group.
fn enclosed(element: &syn::Expr) -> Option<&syn::Expr> {
    if let syn::Expr::Reference(inner) = element {
        return Some(&inner.expr);
    }
    if let syn::Expr::Paren(inner) = element {
        return Some(&inner.expr);
    }
    if let syn::Expr::Group(inner) = element {
        return Some(&inner.expr);
    }
    None
}

/// The path an element of a list names a variant by: a path, a call's function, or a struct literal's type.
fn element_path(element: &syn::Expr) -> Option<&syn::Path> {
    if let syn::Expr::Path(path) = element {
        return path.qself.is_none().then_some(&path.path);
    }
    if let syn::Expr::Call(call) = element {
        let syn::Expr::Path(path) = call.func.as_ref() else {
            return None;
        };
        return path.qself.is_none().then_some(&path.path);
    }
    if let syn::Expr::Struct(literal) = element {
        return Some(&literal.path);
    }
    None
}

/// The array `value` is, through a reference, parentheses or an invisible group.
fn array_of(value: &syn::Expr) -> Option<&syn::ExprArray> {
    if let syn::Expr::Array(array) = value {
        return Some(array);
    }
    enclosed(value).and_then(array_of)
}

/// The enum `held` is a list of: an array, a slice or a `Vec` of it, behind any reference or owning pointer, `Self` read as `own`.
fn listed_enum(held: &syn::Type, own: Option<&str>) -> Option<String> {
    let held = unwrapped(held);
    if let syn::Type::Reference(reference) = held {
        return listed_enum(&reference.elem, own);
    }
    if let syn::Type::Array(array) = held {
        return element_name(&array.elem, own);
    }
    if let syn::Type::Slice(slice) = held {
        return element_name(&slice.elem, own);
    }
    let last = last_segment(held)?;
    let first = type_arguments(last).first().copied()?;
    match name(&last.ident).as_str() {
        "Vec" => element_name(first, own),
        "Box" | "Rc" | "Arc" => listed_enum(first, own),
        _ => None,
    }
}

/// The name of the type `held` is, `Self` read as `own`.
fn element_name(held: &syn::Type, own: Option<&str>) -> Option<String> {
    let named = name(&last_segment(held)?.ident);
    if named == "Self" {
        own.map(str::to_owned)
    } else {
        Some(named)
    }
}

/// The kind a renamed import of what `meaning` names is refused as.
const fn rename_kind(meaning: Option<Meaning>) -> Option<Kind> {
    match meaning {
        Some(Meaning::Pointer) => Some(Kind::OwnedPointerAlias),
        Some(Meaning::Text) => Some(Kind::StringAlias),
        Some(Meaning::Outcome) => Some(Kind::ResultAlias),
        Some(Meaning::Object) => Some(Kind::TraitObjectAlias),
        Some(Meaning::Optional | Meaning::Truth) | None => None,
    }
}

/// Where the `dyn Error` of `Result<_, Box<dyn Error>>` is, when `held` is exactly that.
fn boxed_error(held: &syn::Type) -> Option<Span> {
    let result = last_segment(held).filter(|segment| segment.ident == "Result")?;
    let outcome = type_arguments(result);
    let [_, error] = outcome.as_slice() else {
        return None;
    };
    let boxed = last_segment(error).filter(|segment| segment.ident == "Box")?;
    let owned = type_arguments(boxed);
    let [inner] = owned.as_slice() else {
        return None;
    };
    let syn::Type::TraitObject(object) = unwrapped(inner) else {
        return None;
    };
    let mut bounds = object.bounds.iter();
    let (Some(syn::TypeParamBound::Trait(bound)), None) = (bounds.next(), bounds.next()) else {
        return None;
    };
    let path: Vec<String> = bound
        .path
        .segments
        .iter()
        .map(|segment| name(&segment.ident))
        .collect();
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    matches!(
        path.as_slice(),
        ["Error"] | ["error", "Error"] | ["std" | "core", "error", "Error"]
    )
    .then(|| object_start(object))
}

/// Where a trait object starts: its `dyn`, or its first bound when it has none.
fn object_start(object: &syn::TypeTraitObject) -> Span {
    object.dyn_token.as_ref().map_or_else(
        || match object.bounds.first() {
            Some(syn::TypeParamBound::Trait(bound)) => bound
                .path
                .segments
                .first()
                .map_or_else(Span::call_site, |segment| segment.ident.span()),
            _ => Span::call_site(),
        },
        |token| token.span,
    )
}

/// A span's start, as a key two spans of the same token share.
fn place(span: Span) -> (usize, usize) {
    let start = span.start();
    (start.line, start.column)
}

/// `held` without the parentheses or invisible groups around it.
fn unwrapped(held: &syn::Type) -> &syn::Type {
    if let syn::Type::Paren(inner) = held {
        return unwrapped(&inner.elem);
    }
    if let syn::Type::Group(inner) = held {
        return unwrapped(&inner.elem);
    }
    held
}

/// The last segment of `held`, when it is a path with no qualified self type.
fn last_segment(held: &syn::Type) -> Option<&syn::PathSegment> {
    let syn::Type::Path(path) = unwrapped(held) else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    path.path.segments.last()
}

/// The type arguments of `segment`, in order.
fn type_arguments(segment: &syn::PathSegment) -> Vec<&syn::Type> {
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return Vec::new();
    };
    arguments
        .args
        .iter()
        .filter_map(|argument| {
            let syn::GenericArgument::Type(held) = argument else {
                return None;
            };
            Some(held)
        })
        .collect()
}

/// The type parameters `generics` declares.
fn parameters(generics: &syn::Generics) -> BTreeSet<String> {
    generics
        .params
        .iter()
        .filter_map(|parameter| match parameter {
            syn::GenericParam::Type(declared) => Some(name(&declared.ident)),
            syn::GenericParam::Lifetime(_) | syn::GenericParam::Const(_) => None,
        })
        .collect()
}

/// The parameter list `generics` declares, as written after a name: `<'a, T>`, or nothing.
fn generic_names(generics: &syn::Generics) -> String {
    let names: Vec<String> = generics
        .params
        .iter()
        .map(|parameter| match parameter {
            syn::GenericParam::Type(declared) => name(&declared.ident),
            syn::GenericParam::Lifetime(declared) => format!("'{}", declared.lifetime.ident),
            syn::GenericParam::Const(declared) => name(&declared.ident),
        })
        .collect();
    if names.is_empty() {
        String::new()
    } else {
        format!("<{}>", names.join(", "))
    }
}

/// Whether `visibility` is `pub`, and not a restricted form of it.
const fn is_public(visibility: &syn::Visibility) -> bool {
    matches!(visibility, syn::Visibility::Public(_))
}

/// Whether `attribute` is `#[cfg(test)]`.
fn is_cfg_test(attribute: &syn::Attribute) -> bool {
    match &attribute.meta {
        syn::Meta::List(list) => {
            list.path.is_ident("cfg") && list.tokens.to_string().trim() == "test"
        },
        syn::Meta::Path(_) | syn::Meta::NameValue(_) => false,
    }
}

/// Where `#[non_exhaustive]` is among `attributes`, written directly or applied by a `cfg_attr`.
fn open_mark(attributes: &[syn::Attribute]) -> Option<Span> {
    attributes
        .iter()
        .find_map(|attribute| meta_opens(&attribute.meta))
}

/// Where `meta` is `non_exhaustive`, or a `cfg_attr` applying it.
fn meta_opens(meta: &syn::Meta) -> Option<Span> {
    let path = meta.path();
    let named = |wanted: &str| {
        path.get_ident()
            .is_some_and(|ident| ident.unraw() == wanted)
    };
    if named(OPEN) {
        return path.segments.first().map(|segment| segment.ident.span());
    }
    let syn::Meta::List(list) = meta else {
        return None;
    };
    if !named("cfg_attr") {
        return None;
    }
    let Ok(arguments) =
        list.parse_args_with(Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated)
    else {
        return None;
    };
    arguments.iter().skip(1).find_map(meta_opens)
}

/// The crate a file is compiled into, as far as `#[non_exhaustive]` is concerned.
///
/// The files under a package's `src/` form one, named by that directory.
/// Every other file, a test, an example, a benchmark, a build script or a fuzz target, is a crate of its own, named by its path.
fn home(path: &str) -> String {
    let segments: Vec<&str> = path.split('/').collect();
    let package = if segments.first() == Some(&"crates") {
        WORKSPACE_PACKAGE_SOURCE_SEGMENT
    } else {
        1
    };
    match segments.get(..=package) {
        Some(through) if through.last() == Some(&"src") => through.join("/"),
        _ => path.to_owned(),
    }
}

/// Whether a file is a test or an example: not under its package's `src/`, and under a directory named `tests` or `examples`.
fn measuring(path: &str) -> bool {
    home(path) == path
        && path
            .split('/')
            .any(|segment| segment == "tests" || segment == "examples")
}

/// `ident` as the name it declares, without the `r#` of a raw identifier.
fn name(ident: &syn::Ident) -> String {
    ident.unraw().to_string()
}

/// How much of each path a rendering keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    /// Every segment, as written.
    Full,
    /// Only the last segment, so that `std::string::String` and `String` read the same.
    Last,
}

/// `held` written out for a message, or for comparing two types by their last segments.
fn render(held: &syn::Type, style: Style) -> String {
    match held {
        syn::Type::Path(path) => render_path(&path.path, style),
        syn::Type::Reference(reference) => {
            let marker = if reference.mutability.is_some() {
                "&mut "
            } else {
                "&"
            };
            format!("{marker}{}", render(&reference.elem, style))
        },
        syn::Type::Slice(slice) => format!("[{}]", render(&slice.elem, style)),
        syn::Type::Array(array) => format!("[{}; _]", render(&array.elem, style)),
        syn::Type::Tuple(tuple) => {
            let elements: Vec<String> = tuple
                .elems
                .iter()
                .map(|element| render(element, style))
                .collect();
            format!("({})", elements.join(", "))
        },
        syn::Type::Paren(inner) => format!("({})", render(&inner.elem, style)),
        syn::Type::Group(inner) => render(&inner.elem, style),
        syn::Type::TraitObject(object) => format!("dyn {}", bounds(&object.bounds, style)),
        syn::Type::ImplTrait(implemented) => {
            format!("impl {}", bounds(&implemented.bounds, style))
        },
        syn::Type::Ptr(pointer) => format!("*{}", render(&pointer.elem, style)),
        syn::Type::Never(_) => String::from("!"),
        syn::Type::Infer(_) => String::from("_"),
        syn::Type::FnPtr(_) | syn::Type::Macro(_) | syn::Type::Verbatim(_) | _ => String::from("…"),
    }
}

/// `path` written out, as `style` asks.
fn render_path(path: &syn::Path, style: Style) -> String {
    let segments: Vec<String> = path
        .segments
        .iter()
        .map(|segment| {
            format!(
                "{}{}",
                name(&segment.ident),
                render_arguments(&segment.arguments, style)
            )
        })
        .collect();
    match style {
        Style::Last => segments.last().cloned().unwrap_or_default(),
        Style::Full if path.leading_colon.is_some() => format!("::{}", segments.join("::")),
        Style::Full => segments.join("::"),
    }
}

/// A segment's arguments written out: `<T, 'a>`, `(A) -> B`, or nothing.
fn render_arguments(arguments: &syn::PathArguments, style: Style) -> String {
    match arguments {
        syn::PathArguments::None => String::new(),
        syn::PathArguments::AngleBracketed(angle) => {
            let written: Vec<String> = angle
                .args
                .iter()
                .map(|argument| match argument {
                    syn::GenericArgument::Lifetime(lifetime) => format!("'{}", lifetime.ident),
                    syn::GenericArgument::Type(held) => render(held, style),
                    syn::GenericArgument::AssocType(bound) => {
                        format!("{} = {}", name(&bound.ident), render(&bound.ty, style))
                    },
                    syn::GenericArgument::Const(_)
                    | syn::GenericArgument::AssocConst(_)
                    | syn::GenericArgument::Constraint(_)
                    | _ => String::from("…"),
                })
                .collect();
            format!("<{}>", written.join(", "))
        },
        syn::PathArguments::Parenthesized(parenthesized) => {
            let inputs: Vec<String> = parenthesized
                .inputs
                .iter()
                .map(|input| render(&input.ty, style))
                .collect();
            let output = match &parenthesized.output {
                syn::ReturnType::Default => String::new(),
                syn::ReturnType::Type(_, returned) => format!(" -> {}", render(returned, style)),
            };
            format!("({}){output}", inputs.join(", "))
        },
    }
}

/// A trait object's or an `impl Trait`'s bounds written out.
fn bounds(bounds: &Punctuated<syn::TypeParamBound, syn::Token![+]>, style: Style) -> String {
    let written: Vec<String> = bounds
        .iter()
        .map(|bound| match bound {
            syn::TypeParamBound::Trait(bound) => render_path(&bound.path, style),
            syn::TypeParamBound::Lifetime(lifetime) => format!("'{}", lifetime.ident),
            syn::TypeParamBound::PreciseCapture(_) | syn::TypeParamBound::Verbatim(_) | _ => {
                String::from("…")
            },
        })
        .collect();
    written.join(" + ")
}

/// One token of a macro's stream, with its groups opened out.
#[derive(Debug, Clone)]
enum Piece {
    /// An identifier or a keyword, without `r#`.
    Word(String, Span),
    /// A punctuation character.
    Mark(char),
    /// The start of a group.
    Open(Delimiter),
    /// The end of a group.
    Close,
    /// A literal.
    Literal,
}

/// Append `tokens` to `into`, opening every group out between a [`Piece::Open`] and a [`Piece::Close`].
fn flatten(tokens: &TokenStream, into: &mut Vec<Piece>) {
    for tree in tokens.clone() {
        match tree {
            TokenTree::Ident(ident) => {
                into.push(Piece::Word(ident.unraw().to_string(), ident.span()));
            },
            TokenTree::Punct(punct) => into.push(Piece::Mark(punct.as_char())),
            TokenTree::Literal(_) => into.push(Piece::Literal),
            TokenTree::Group(group) => {
                into.push(Piece::Open(group.delimiter()));
                flatten(&group.stream(), into);
                into.push(Piece::Close);
            },
        }
    }
}

/// The piece before `index`, with its position.
fn previous(pieces: &[Piece], index: usize) -> Option<(usize, &Piece)> {
    let at = index.checked_sub(1)?;
    pieces.get(at).map(|piece| (at, piece))
}

/// The piece `steps` after `index`.
fn ahead(pieces: &[Piece], index: usize, steps: usize) -> Option<&Piece> {
    pieces.get(index.checked_add(steps)?)
}

/// The `type` alias at `index` of `pieces`, read up to its `=`: its name, where the name is written, whether it declares generic parameters, and the position just past the `=`.
fn alias_head(pieces: &[Piece], index: usize) -> Option<(&str, Span, bool, usize)> {
    let mut cursor = index.checked_add(1)?;
    if matches!(pieces.get(cursor), Some(Piece::Mark('$'))) {
        cursor = cursor.checked_add(1)?;
    }
    let Some(Piece::Word(alias, alias_span)) = pieces.get(cursor) else {
        return None;
    };
    let mut generic = false;
    let mut angle = 0_usize;
    loop {
        cursor = cursor.checked_add(1)?;
        match pieces.get(cursor)? {
            Piece::Mark('<') => {
                generic = true;
                angle = angle.checked_add(1)?;
            },
            Piece::Mark('>') => {
                if let Some(outer) = angle.checked_sub(1) {
                    angle = outer;
                }
            },
            Piece::Mark('=') if angle == 0 => break,
            Piece::Mark(';') | Piece::Open(Delimiter::Brace) => return None,
            Piece::Word(..) | Piece::Mark(_) | Piece::Open(_) | Piece::Close | Piece::Literal => {},
        }
    }
    Some((alias.as_str(), *alias_span, generic, cursor.checked_add(1)?))
}

/// The last word of the path the first type argument of the `<` at `index` of `pieces` names, past a lifetime, a comma or a reference.
fn first_argument(pieces: &[Piece], index: usize) -> Option<String> {
    if !matches!(pieces.get(index), Some(Piece::Mark('<'))) {
        return None;
    }
    let mut cursor = index.checked_add(1)?;
    loop {
        match pieces.get(cursor) {
            Some(Piece::Mark('\'')) => cursor = cursor.checked_add(LIFETIME_TOKENS)?,
            Some(Piece::Mark(',' | '&')) => cursor = cursor.checked_add(1)?,
            _ => break,
        }
    }
    path_head(pieces, cursor).map(|(head, _)| head)
}

/// The name of the `type` alias whose `=` is at `index`, with where the name is written.
fn alias_named(pieces: &[Piece], index: usize) -> Option<(String, Span)> {
    let mut cursor = index;
    loop {
        let (at, piece) = previous(pieces, cursor)?;
        match piece {
            Piece::Word(word, _) if word == "type" => {
                let named = match ahead(pieces, at, 1) {
                    Some(Piece::Mark('$')) => ahead(pieces, at, METAVARIABLE_NAME_OFFSET),
                    other => other,
                };
                return match named {
                    Some(Piece::Word(alias, span)) => Some((alias.clone(), *span)),
                    _ => None,
                };
            },
            Piece::Mark(';') | Piece::Open(Delimiter::Brace) | Piece::Close => return None,
            Piece::Word(..) | Piece::Mark(_) | Piece::Open(_) | Piece::Literal => cursor = at,
        }
    }
}

/// The segment a `self` at `index` of `pieces` imports: the last word before the braced group it is in.
fn enclosing_segment(pieces: &[Piece], index: usize) -> String {
    let mut cursor = index;
    let mut depth = 0_usize;
    while let Some((at, piece)) = previous(pieces, cursor) {
        cursor = at;
        match piece {
            Piece::Close => {
                let Some(deeper) = depth.checked_add(1) else {
                    return String::new();
                };
                depth = deeper;
            },
            Piece::Open(_) => match depth.checked_sub(1) {
                Some(outer) => depth = outer,
                None => break,
            },
            Piece::Word(..) | Piece::Mark(_) | Piece::Literal => {},
        }
    }
    while let Some((at, piece)) = previous(pieces, cursor) {
        match piece {
            Piece::Mark(':') => cursor = at,
            Piece::Word(word, _) => return word.clone(),
            Piece::Mark(_) | Piece::Open(_) | Piece::Close | Piece::Literal => break,
        }
    }
    String::new()
}

/// The position of the first piece at or after `index` past a leading reference, lifetime, `mut` or parenthesis.
fn skip_borrow(pieces: &[Piece], index: usize) -> Option<usize> {
    let mut cursor = index;
    loop {
        let step = match pieces.get(cursor) {
            Some(Piece::Mark('&') | Piece::Open(Delimiter::Parenthesis)) => 1,
            Some(Piece::Mark('\'')) => LIFETIME_TOKENS,
            Some(Piece::Word(word, _)) if word == "mut" => 1,
            _ => return Some(cursor),
        };
        cursor = cursor.checked_add(step)?;
    }
}

/// The last word of the path starting at `index`, and the position just after the path.
fn path_head(pieces: &[Piece], index: usize) -> Option<(String, usize)> {
    let mut cursor = index;
    let mut head = None;
    loop {
        match pieces.get(cursor) {
            Some(Piece::Word(word, _)) => {
                head = Some(word.clone());
                cursor = cursor.checked_add(1)?;
            },
            Some(Piece::Mark(':' | '$')) => cursor = cursor.checked_add(1)?,
            _ => return head.map(|head| (head, cursor)),
        }
    }
}

/// What an `impl` in a macro's tokens implements, and for what.
#[derive(Debug)]
struct TokenImpl {
    /// The trait's last word.
    trait_name: String,
    /// Where it is written.
    span: Span,
    /// The trait's first type argument's last word, if it has one.
    argument: Option<String>,
    /// The self type's last word.
    target: String,
}

/// Read the `impl` at `index` of `pieces`, when it implements a trait for a named type.
fn token_impl(pieces: &[Piece], index: usize) -> Option<TokenImpl> {
    let mut cursor = index.checked_add(1)?;
    if matches!(pieces.get(cursor), Some(Piece::Mark('<'))) {
        let mut angle = 0_usize;
        loop {
            match pieces.get(cursor)? {
                Piece::Mark('<') => angle = angle.checked_add(1)?,
                Piece::Mark('>') => angle = angle.checked_sub(1)?,
                Piece::Word(..)
                | Piece::Mark(_)
                | Piece::Open(_)
                | Piece::Close
                | Piece::Literal => {},
            }
            cursor = cursor.checked_add(1)?;
            if angle == 0 {
                break;
            }
        }
    }
    let mut angle = 0_usize;
    let mut trait_word: Option<(String, Span)> = None;
    let mut argument = None;
    loop {
        match pieces.get(cursor)? {
            Piece::Word(word, _) if word == "for" && angle == 0 => break,
            Piece::Word(word, span) if angle == 0 => trait_word = Some((word.clone(), *span)),
            Piece::Word(word, _) if angle == 1 && argument.is_none() => {
                argument = Some(word.clone());
            },
            Piece::Mark('<') => angle = angle.checked_add(1)?,
            Piece::Mark('>') => {
                if let Some(outer) = angle.checked_sub(1) {
                    angle = outer;
                }
            },
            Piece::Mark(';') | Piece::Open(Delimiter::Brace) => return None,
            Piece::Word(..) | Piece::Mark(_) | Piece::Open(_) | Piece::Close | Piece::Literal => {},
        }
        cursor = cursor.checked_add(1)?;
    }
    let (target, _) = path_head(pieces, cursor.checked_add(1)?)?;
    let (trait_name, span) = trait_word?;
    Some(TokenImpl {
        trait_name,
        span,
        argument,
        target,
    })
}

/// Every struct a macro's tokens declare with one unnamed field, by its name, with the last word of the field's type.
fn local_newtypes(pieces: &[Piece]) -> BTreeMap<String, Vec<String>> {
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (index, piece) in pieces.iter().enumerate() {
        if !matches!(piece, Piece::Word(word, _) if word == "struct") {
            continue;
        }
        if let Some((declared, wrapped)) = token_newtype(pieces, index) {
            found.entry(declared).or_default().push(wrapped);
        }
    }
    found
}

/// The struct the `struct` at `index` of `pieces` declares when it has one unnamed field: its name, with the last word of the field's type.
fn token_newtype(pieces: &[Piece], index: usize) -> Option<(String, String)> {
    let mut cursor = index.checked_add(1)?;
    if matches!(pieces.get(cursor), Some(Piece::Mark('$'))) {
        cursor = cursor.checked_add(1)?;
    }
    let Some(Piece::Word(declared, _)) = pieces.get(cursor) else {
        return None;
    };
    cursor = cursor.checked_add(1)?;
    if !matches!(
        pieces.get(cursor),
        Some(Piece::Open(Delimiter::Parenthesis))
    ) {
        return None;
    }
    let mut depth = 0_usize;
    let mut single = true;
    let mut wrapped = None;
    for (at, piece) in pieces.iter().enumerate().skip(cursor).skip(1) {
        match piece {
            Piece::Open(_) => depth = depth.checked_add(1)?,
            Piece::Close => match depth.checked_sub(1) {
                Some(outer) => depth = outer,
                None => break,
            },
            Piece::Mark(',') if depth == 0 => {
                single &= matches!(ahead(pieces, at, 1), Some(Piece::Close));
            },
            Piece::Word(word, _) if depth == 0 => wrapped = Some(word.clone()),
            Piece::Word(..) | Piece::Mark(_) | Piece::Literal => {},
        }
    }
    let wrapped = wrapped?;
    single.then(|| (declared.clone(), wrapped))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Contract, Style, home, measuring, render};
    use crate::lints::{Finding, Source, Tree, scan, scan_source};
    use crate::write::Scratch;

    /// The file a test's source is read as unless it says otherwise: a library of no published crate.
    const LIBRARY: &str = "crates/x/src/lib.rs";

    /// `lines` as one file, each ended by a newline, so that a line's index in the slice is its number less one.
    fn text(lines: &[&str]) -> String {
        let mut joined = lines.join("\n");
        joined.push('\n');
        joined
    }

    /// Every finding of the kind labeled `kind` among `findings`, as its line and message.
    fn of_kind(findings: &[Finding], kind: &str) -> Vec<(usize, String)> {
        findings
            .iter()
            .filter(|finding| finding.kind.label() == kind)
            .map(|finding| (finding.line, finding.message.clone()))
            .collect()
    }

    /// Every finding of the kind labeled `kind` in `source`, read as the file `path` of no repository.
    fn found(path: &str, source: &str, kind: &str) -> Vec<(usize, String)> {
        let scanned = scan_source(Path::new("."), path, source).expect("the source parses");
        assert!(scanned.refusals.is_empty(), "{:#?}", scanned.refusals);
        of_kind(&scanned.findings, kind)
    }

    /// The lines of every finding of the kind labeled `kind` in `source`, read as the file `path`.
    fn lines(path: &str, source: &str, kind: &str) -> Vec<usize> {
        found(path, source, kind)
            .into_iter()
            .map(|(line, _)| line)
            .collect()
    }

    /// Every finding over the tree of `files`, in the repository at `root`.
    fn tree(root: &Path, files: &[(&str, &str)]) -> Vec<Finding> {
        let sources: Vec<Source> = files
            .iter()
            .map(|(path, source)| Source::parse(path, (*source).to_owned()).expect("parses"))
            .collect();
        let scanned = scan(&Tree {
            root,
            sources: &sources,
        })
        .expect("the tree is scanned");
        assert!(scanned.refusals.is_empty(), "{:#?}", scanned.refusals);
        scanned.findings
    }

    /// `(line, message)` pairs, for comparing with what a scan found.
    fn pairs(expected: &[(usize, &str)]) -> Vec<(usize, String)> {
        expected
            .iter()
            .map(|(line, message)| (*line, (*message).to_owned()))
            .collect()
    }

    #[test]
    fn a_trait_object_an_owner_holds_is_refused_wherever_it_is_written() {
        let source = text(&[
            "struct Holder {",
            "    first: Box<dyn Fn(u8) -> u8>,",
            "    shared: std::rc::Rc<dyn Display>,",
            "    many: Vec<Arc<dyn Display + Send + Sync>>,",
            "    tail: dyn Display,",
            "    guarded: Box<Mutex<dyn Any>>,",
            "}",
            "fn made() -> impl Iterator<Item = Box<dyn Any>> { iter() }",
            "fn cast(x: X) { let y = x as Box<dyn Error>; let z = Box::<dyn Error>::from(e); }",
            "fn nested(f: Box<dyn Fn(Box<dyn Any>)>) {}",
        ]);
        assert_eq!(
            found(LIBRARY, &source, "owned-trait-object"),
            pairs(&[
                (2, "`dyn Fn(u8) -> u8` owned by `Box`"),
                (3, "`dyn Display` owned by `Rc`"),
                (4, "`dyn Display + Send + Sync` owned by `Arc`"),
                (5, "`dyn Display` held by value"),
                (6, "`dyn Any` owned by `Mutex`"),
                (8, "`dyn Any` owned by `Box`"),
                (9, "`dyn Error` owned by `Box`"),
                (10, "`dyn Any` owned by `Box`"),
                (10, "`dyn Fn(Box<dyn Any>)` owned by `Box`"),
            ])
        );
    }

    #[test]
    fn a_borrowed_trait_object_an_alias_target_and_an_impl_self_type_are_not_owned() {
        let source = text(&[
            "fn f(a: &dyn Display, b: &mut (dyn Write + Send), c: *const dyn Any) {}",
            "fn g(d: Option<&'static dyn Fn()>, e: &'static (dyn Any + Send)) {}",
            "impl dyn Shape {}",
            "impl Display for dyn Shape {}",
            "fn h() { <dyn Any as Trait>::call(); }",
            "type Handler = dyn Fn(u8);",
            "fn i(handler: &Handler, other: &(Handler)) {}",
        ]);
        let owned = found(LIBRARY, &source, "owned-trait-object");
        assert!(owned.is_empty(), "{owned:#?}");
    }

    #[test]
    fn box_dyn_error_is_excused_only_as_what_a_test_or_a_test_or_example_main_returns() {
        let source = text(&[
            "#[test]",
            "fn case() -> Result<(), Box<dyn Error>> { Ok(()) }",
            "fn main() -> Result<(), Box<dyn std::error::Error>> { Ok(()) }",
            "fn helper() -> Result<(), Box<dyn Error>> { Ok(()) }",
            "#[test]",
            "fn sendable() -> Result<(), Box<dyn Error + Send>> { Ok(()) }",
            "#[test]",
            "fn shown() -> Result<(), Box<dyn Display>> { Ok(()) }",
            "#[test]",
            "fn counted() -> Result<(), Rc<dyn Error>> { Ok(()) }",
            "#[test]",
            "fn inner() { let x: Box<dyn Error> = made(); }",
            "#[test]",
            "fn qualified() -> std::result::Result<(), Box<dyn core::error::Error>> { Ok(()) }",
            "#[test]",
            "fn short() -> Result<(), Box<dyn error::Error>> { Ok(()) }",
            "#[test]",
            "fn foreign() -> Result<(), Box<dyn io::Error>> { Ok(()) }",
            "#[test]",
            "fn alone() -> Result<Box<dyn Error>> { made() }",
            "#[test]",
            "fn plain() -> Box<dyn Error> { made() }",
        ]);
        let refused = [4, 6, 8, 10, 12, 18, 20, 22];
        assert_eq!(
            lines("crates/x/tests/t.rs", &source, "owned-trait-object"),
            refused
        );
        assert_eq!(
            lines("crates/x/examples/e.rs", &source, "owned-trait-object"),
            refused
        );
        assert_eq!(
            lines("crates/x/src/main.rs", &source, "owned-trait-object"),
            [3, 4, 6, 8, 10, 12, 18, 20, 22]
        );
    }

    #[test]
    fn an_alias_of_a_trait_object_is_owned_where_an_owner_holds_it() {
        let source = text(&[
            "type Handler = dyn Fn(u8);",
            "type Again = Handler;",
            "struct S { owned: Box<Handler>, borrowed: &'static Handler, again: Rc<Again> }",
        ]);
        assert_eq!(
            found(LIBRARY, &source, "owned-trait-object"),
            pairs(&[
                (3, "`Again`, an alias of a trait object, owned by `Rc`"),
                (3, "`Handler`, an alias of a trait object, owned by `Box`"),
            ])
        );
        assert_eq!(
            found(LIBRARY, &source, "trait-object-alias"),
            pairs(&[
                (1, "`type Handler` names the trait object `dyn Fn(u8)`"),
                (2, "`type Again` names the trait object `Handler`"),
            ])
        );
    }

    #[test]
    fn a_trait_object_in_a_macro_is_read_as_code_or_as_tokens() {
        let source = text(&[
            "fn f() {",
            "    let v = vec![Box::new(1) as Box<dyn Display>];",
            "}",
            "macro_rules! m {",
            "    ($t:ty) => {",
            "        fn g(a: &dyn A, b: &mut dyn B, c: &'a dyn C, d: &(dyn D), e: *const dyn E) {}",
            "        fn h(f: &'a mut dyn F) -> Box<dyn G> { todo() }",
            "        fn i() { j::<dyn H>() }",
            "        impl dyn I {}",
            "        impl X for dyn J {}",
            "        type K = dyn L;",
            "        type $name<T> = dyn N<T>;",
            "        fn o() where T: P<Out = dyn Q> {}",
            "    };",
            "}",
        ]);
        let token = "`dyn` in a macro's tokens, and no reference holds it";
        assert_eq!(
            found(LIBRARY, &source, "owned-trait-object"),
            pairs(&[
                (2, "`dyn Display` owned by `Box`"),
                (7, token),
                (8, token),
                (13, token),
            ])
        );
        assert_eq!(lines(LIBRARY, &source, "trait-object-alias"), [11, 12]);
    }

    #[test]
    fn an_alias_is_refused_for_what_it_hides() {
        let source = text(&[
            "type Handler = dyn Fn(u8);",
            "type Shared<T> = Rc<RefCell<T>>;",
            "type Name = String;",
            "type Label<'a> = &'a str;",
            "type Frozen = Box<str>;",
            "type Text<'a> = Cow<'a, str>;",
            "type Fallible<T> = Result<T, ParseError>;",
            "type Lines<E> = Vec<Result<u8, E>>;",
            "type Parsed = Vec<Result<u8, ParseError>>;",
            "type Owned = Box<Thing>;",
            "type Pair = (u8, u8);",
            "type Maybe<T> = Option<T>;",
            "type Both<T> = Result<Box<T>, Failure>;",
            "type Result<T> = std::result::Result<T, Failure>;",
            "type Named<'a, T, const N: usize> = Result<&'a T, [u8; N]>;",
            "type Fixed = Option<u8>;",
            "type Held = Box<u8>;",
        ]);
        assert_eq!(
            found(LIBRARY, &source, "trait-object-alias"),
            pairs(&[(1, "`type Handler` names the trait object `dyn Fn(u8)`")])
        );
        assert_eq!(
            found(LIBRARY, &source, "owned-pointer-alias"),
            pairs(&[
                (2, "`type Shared<T>` hands its type parameter to `Rc`"),
                (13, "`type Both<T>` hands its type parameter to `Box`"),
            ])
        );
        assert_eq!(
            found(LIBRARY, &source, "string-alias"),
            pairs(&[
                (3, "`type Name` is `String`"),
                (4, "`type Label<'a>` is `&str`"),
                (5, "`type Frozen` is `Box<str>`"),
                (6, "`type Text<'a>` is `Cow<'a, str>`"),
            ])
        );
        assert_eq!(
            found(LIBRARY, &source, "result-alias"),
            pairs(&[
                (7, "`type Fallible<T>` is `Result<T, ParseError>`"),
                (8, "`type Lines<E>` is `Vec<Result<u8, E>>`"),
                (13, "`type Both<T>` is `Result<Box<T>, Failure>`"),
                (14, "`type Result<T>` is `std::result::Result<T, Failure>`"),
                (15, "`type Named<'a, T, N>` is `Result<&T, [u8; _]>`"),
            ])
        );
    }

    #[test]
    fn a_renamed_import_is_refused_when_it_renames_a_refused_shape() {
        let source = text(&[
            "use std::rc::Rc as Shared;",
            "use std::string::{String as Text, ToString as _};",
            "use std::fmt::Result as FmtResult;",
            "use std::collections::BTreeMap as Map;",
            "use crate::shapes::Handler as Callback;",
            "use std::boxed::Box::{self as Owned};",
            "use std::sync::Arc as _;",
            "type Handler = dyn Fn();",
        ]);
        assert_eq!(
            found(LIBRARY, &source, "owned-pointer-alias"),
            pairs(&[
                (1, "`use std::rc::Rc as Shared` renames `Rc`"),
                (6, "`use std::boxed::Box::self as Owned` renames `Box`"),
            ])
        );
        assert_eq!(
            found(LIBRARY, &source, "string-alias"),
            pairs(&[(2, "`use std::string::String as Text` renames `String`")])
        );
        assert_eq!(
            found(LIBRARY, &source, "result-alias"),
            pairs(&[(3, "`use std::fmt::Result as FmtResult` renames `Result`")])
        );
        assert_eq!(lines(LIBRARY, &source, "trait-object-alias"), [5, 8]);
    }

    #[test]
    fn an_alias_is_followed_across_files_and_a_name_with_two_meanings_means_nothing() {
        let findings = tree(
            Path::new("."),
            &[
                (
                    "crates/x/src/a.rs",
                    "pub type Text = String;\npub type Thing = String;\npub type Maybe<T> = Option<T>;\npub type Flag = bool;\n",
                ),
                (
                    "crates/x/src/b.rs",
                    "pub struct Text;\npub type Thing = Result<u8, Failure>;\npub type Other = Text;\npub type Again = Thing;\nfn f(x: Maybe<Flag>) {}\n",
                ),
            ],
        );
        assert_eq!(
            of_kind(&findings, "string-alias"),
            pairs(&[
                (1, "`type Text` is `String`"),
                (2, "`type Thing` is `String`")
            ])
        );
        assert_eq!(
            of_kind(&findings, "result-alias"),
            pairs(&[(2, "`type Thing` is `Result<u8, Failure>`")])
        );
        assert_eq!(
            of_kind(&findings, "tri-state-bool"),
            pairs(&[(5, "`Maybe<Flag>`, which is `Option<bool>`")])
        );
    }

    #[test]
    fn an_alias_or_a_rename_in_a_macro_s_tokens_is_read_from_its_tokens() {
        let source = text(&[
            "macro_rules! m {",
            "    ($t:ty) => {",
            "        type A = String;",
            "        type B<T> = Box<T>;",
            "        type C = Box<str>;",
            "        type D = std::result::Result<u8, E>;",
            "        type E = &'static str;",
            "        type F = Cow<'static, str>;",
            "        type G = Box<Thing>;",
            "        type $name = Handler;",
            "        use std::rc::Rc as Shared;",
            "        use a::{Handler as Callback, Other as _};",
            "        use std::string::String::{self as Text};",
            "        let x: Option<bool> = None;",
            "        type H = $t;",
            "        type I = Box<&str>;",
            "        type J = Cow<Thing>;",
            "    };",
            "}",
            "type Handler = dyn Fn();",
        ]);
        assert_eq!(
            lines(LIBRARY, &source, "string-alias"),
            [3, 5, 7, 8, 13, 16]
        );
        assert_eq!(lines(LIBRARY, &source, "owned-pointer-alias"), [4, 11]);
        assert_eq!(lines(LIBRARY, &source, "result-alias"), [6]);
        assert_eq!(lines(LIBRARY, &source, "trait-object-alias"), [10, 12, 20]);
        assert_eq!(
            found(LIBRARY, &source, "tri-state-bool"),
            pairs(&[(14, "`Option<bool>`, in a macro's tokens")])
        );
    }

    #[test]
    fn a_list_of_every_variant_is_refused_unless_a_match_beside_it_names_them_all() {
        let source = text(&[
            "enum Mode { A, B, C }",
            "enum Shape { Circle(u8), Square { side: u8 } }",
            "fn all() -> [Mode; 3] { [Mode::A, Mode::B, Mode::C] }",
            "fn some() -> [Mode; 2] { [Mode::A, Mode::B] }",
            "fn twice() -> [Mode; 4] { [Mode::A, Mode::B, Mode::C, Mode::A] }",
            "fn guarded() -> [Mode; 3] { match m { Mode::A | Mode::B => {}, Mode::C => {} } [Mode::C, Mode::B, Mode::A] }",
            "fn caught() -> [Mode; 3] { match m { Mode::A => {}, _ => {} } [Mode::A, Mode::B, Mode::C] }",
            "fn bound() -> [Mode; 3] { match m { Mode::A => {}, other => {} } [Mode::A, Mode::B, Mode::C] }",
            "fn conditional() -> [Mode; 3] { match m { Mode::A if x => {}, Mode::B | Mode::C => {} } [Mode::A, Mode::B, Mode::C] }",
            "fn vector() -> Vec<Mode> { vec![Mode::A, Mode::B, Mode::C] }",
            "fn shapes() { let s = [Shape::Circle(1), Shape::Square { side: 2 }]; }",
            "fn referenced() { let r = [&Mode::A, &(Mode::B), &Mode::C]; }",
            "fn mixed() { let x = [Mode::A, Shape::Circle(1)]; }",
            "fn unknown() { let x = [Other::A, Other::B]; }",
            "fn called() { let x = [Mode::new(), Mode::A]; }",
            "impl Mode {",
            "    fn every() -> [Self; 3] { [Self::A, Self::B, Self::C] }",
            "    fn matched(self) -> [Self; 3] { match self { Self::A | Self::B | Self::C => {} } [Self::A, Self::B, Self::C] }",
            "    fn bindings(self) -> [Self; 3] { match self { ref x @ Self::A => {}, (Self::B) => {}, &Self::C => {} } [Self::A, Self::B, Self::C] }",
            "}",
            "trait Listed { fn listed() -> [Self; 2] { [Self::A, Self::B] } }",
            "fn nested() { let m = [[Mode::A, Mode::B, Mode::C]]; }",
            "fn arms() -> [Shape; 2] { match s { Shape::Circle(_) => {}, Shape::Square { .. } => {} } [Shape::Circle(1), Shape::Square { side: 2 }] }",
            "fn one() { let x = [Mode::A]; let y = [Single::Only]; }",
            "enum Single { Only }",
        ]);
        assert_eq!(
            lines(LIBRARY, &source, "variant-list-complete"),
            [3, 7, 8, 9, 10, 11, 12, 17, 22]
        );
        assert_eq!(
            found(LIBRARY, &source, "variant-list-complete").first(),
            Some(&(
                3,
                "a hand-written list of all 3 variants of `Mode`, and no exhaustive `match` over \
                 `Mode` beside it"
                    .to_owned()
            ))
        );
    }

    #[test]
    fn an_all_constant_that_misses_or_repeats_a_variant_is_refused() {
        let source = text(&[
            "enum Mode { A, B, C }",
            "impl Mode {",
            "    const ALL: [Self; 2] = [Self::A, Self::B];",
            "}",
            "enum Tone { Light, Dark }",
            "impl Tone {",
            "    const ALL: &'static [Tone] = &[Tone::Light, Tone::Dark, Tone::Light];",
            "}",
            "enum Size { S, M }",
            "impl Size {",
            "    const ALL: [Self; 2] = [Self::S, Self::M];",
            "    const OTHER: [Self; 1] = [Self::S];",
            "}",
            "enum Shade { P, D, X }",
            "impl Shade {",
            "    const ALL: [Self; 3] = { match Self::P { Self::P | Self::D | Self::X => {} } [Self::P, Self::D, Self::X] };",
            "}",
            "impl Unknown { const ALL: [Self; 1] = [Self::A]; }",
            "enum Gap { A, B, C, D }",
            "impl Gap { const ALL: [Self; 4] = [Self::A, Self::A, Self::B, Self::B]; }",
            "impl Tone { const ALL: [Mode; 1] = [Mode::A]; }",
            "impl Gap { const ALL: [Self; 1] = [make()]; }",
            "impl Gap { const ALL: Self = Self::A; }",
            "trait Whole { const ALL: [Self; 1] = [Self::A]; }",
        ]);
        assert_eq!(
            found(LIBRARY, &source, "variant-list-complete"),
            pairs(&[
                (
                    3,
                    "`Mode::ALL` claims every variant of `Mode` and misses `C`"
                ),
                (
                    7,
                    "`Tone::ALL` claims every variant of `Tone` and repeats `Light`"
                ),
                (
                    11,
                    "a hand-written list of all 2 variants of `Size`, and no exhaustive `match` \
                     over `Size` beside it"
                ),
                (
                    20,
                    "`Gap::ALL` claims every variant of `Gap` and misses `C`, `D` and repeats `A`, \
                     `B`"
                ),
            ])
        );
    }

    #[test]
    fn a_list_over_an_open_enum_of_another_crate_is_not_refused() {
        let findings = tree(
            Path::new("."),
            &[
                (
                    "crates/a/src/lib.rs",
                    "#[non_exhaustive]\npub enum Mode { A, B }\npub enum Plain { X, Y }\n",
                ),
                (
                    "crates/a/src/other.rs",
                    "fn f() { let m = [Mode::A, Mode::B]; }\n",
                ),
                (
                    "crates/a/tests/t.rs",
                    "fn f() {\n    let m = [Mode::A, Mode::B];\n    let p = [Plain::X, Plain::Y];\n}\n",
                ),
            ],
        );
        let lists: Vec<(String, usize)> = findings
            .iter()
            .filter(|finding| finding.kind.label() == "variant-list-complete")
            .map(|finding| (finding.file.clone(), finding.line))
            .collect();
        assert_eq!(
            lists,
            [
                (String::from("crates/a/src/other.rs"), 1),
                (String::from("crates/a/tests/t.rs"), 3),
            ]
        );
    }

    #[test]
    fn a_name_means_its_own_crate_s_declaration_when_the_crate_has_one() {
        let findings = tree(
            Path::new("."),
            &[
                (
                    "crates/a/src/lib.rs",
                    "enum Mode { A, B, C }\nstruct Wrapper(u8);\n",
                ),
                (
                    "crates/a/src/other.rs",
                    "fn f() { let x = [Mode::A, Mode::B]; }\n",
                ),
                (
                    "crates/b/src/lib.rs",
                    "enum Mode { A, B }\nfn f() { let x = [Mode::A, Mode::B]; }\nstruct Wrapper { a: u8, b: u8 }\nimpl Deref for Wrapper {}\n",
                ),
                (
                    "crates/c/src/lib.rs",
                    "impl Deref for Wrapper {}\nfn f() { let x = [Mode::A, Mode::B]; }\n",
                ),
            ],
        );
        let at = |kind: &str| -> Vec<(String, usize)> {
            findings
                .iter()
                .filter(|finding| finding.kind.label() == kind)
                .map(|finding| (finding.file.clone(), finding.line))
                .collect()
        };
        assert_eq!(
            at("variant-list-complete"),
            [
                (String::from("crates/b/src/lib.rs"), 2),
                (String::from("crates/c/src/lib.rs"), 2),
            ]
        );
        assert_eq!(
            at("implicit-scalar-erasure"),
            [(String::from("crates/c/src/lib.rs"), 1)]
        );
    }

    /// A published library's source exercising every reading of `semver-openness` but the closed list.
    fn published() -> String {
        text(&[
            "pub enum Open { A }",
            "#[non_exhaustive]",
            "pub enum Marked { A }",
            "pub struct Fields { pub a: u8 }",
            "pub struct Unit;",
            "pub struct Sealed { a: u8 }",
            "#[non_exhaustive]",
            "pub struct Redundant(u8);",
            "#[non_exhaustive]",
            "pub(crate) enum Private { A }",
            "enum Inner { #[non_exhaustive] A, B }",
            "#[cfg_attr(feature = \"x\", non_exhaustive)]",
            "pub enum Conditional { A }",
            "fn f() { pub struct Local; }",
            "#[cfg(test)]",
            "mod tests { pub struct Helper; }",
            "pub(crate) struct Crate { pub a: u8 }",
            "pub struct Mixed { pub a: u8, b: u8 }",
            "#[non_exhaustive]",
            "pub enum Shade { P, D }",
            "impl Shade {",
            "    pub const ALL: [Self; 2] = [Self::P, Self::D];",
            "    pub const SOME: [Self; 1] = [Self::P];",
            "    pub fn faults(&self) -> &[Shade] { &[] }",
            "}",
            "pub const SHADES: &[Shade] = &[Shade::D, Shade::P];",
            "pub static EVERY: [Shade; 2] = [Shade::P, Shade::D];",
            "const HIDDEN: [Shade; 2] = [Shade::P, Shade::D];",
            "pub const BOXED: Box<[Shade]> = made();",
            "pub const LISTED: Vec<Shade> = Vec::new();",
            "#[r#non_exhaustive]",
            "struct RawPrivate;",
            "#[cfg(feature = \"x\")]",
            "mod gated { pub enum Gated { A } }",
            "pub const ELSEWHERE: [Open; 1] = [Open::A];",
            "pub const TUPLE: (Shade, Shade) = (Shade::P, Shade::D);",
        ])
    }

    #[test]
    fn a_published_type_is_marked_open_or_closed_and_the_mark_is_refused_where_it_says_nothing() {
        let source = published();
        assert_eq!(
            lines("crates/jlreq-core/src/x.rs", &source, "semver-openness"),
            [1, 4, 5, 7, 9, 11, 18, 22, 26, 27, 31, 34]
        );
        assert_eq!(
            lines("crates/other/src/x.rs", &source, "semver-openness"),
            [7, 9, 11, 31]
        );
        let messages = found("crates/jlreq/src/x.rs", &source, "semver-openness");
        let said = |line: usize| {
            messages
                .iter()
                .find(|(at, _)| *at == line)
                .map(|(_, message)| message.clone())
                .unwrap_or_default()
        };
        assert_eq!(
            said(1),
            "`pub enum Open` is neither `#[non_exhaustive]` nor listed in `closed` in \
             docs/public-api.toml"
        );
        assert_eq!(
            said(7),
            "`#[non_exhaustive]` on `Redundant`, whose fields are all private: no other crate can \
             build it or name every field already"
        );
        assert_eq!(
            said(9),
            "`#[non_exhaustive]` on `Private`, which is not `pub`: no other crate sees it, so there \
             is nothing for the mark to keep open"
        );
        assert_eq!(
            said(11),
            "`#[non_exhaustive]` on `Inner::A`, a variant of an enum that is not `pub`: no other \
             crate sees it"
        );
        assert_eq!(
            said(22),
            "`ALL` publishes every variant of `jlreq::Shade`, which is `#[non_exhaustive]`: a list \
             of every variant is the promise the mark withdraws"
        );
    }

    #[test]
    fn the_closed_list_closes_a_type_and_is_held_to_the_libraries_the_tree_holds() {
        let contract = text(&[
            "baseline_version = \"0.1.0\"",
            "closed = [",
            "  \"jlreq_core::Open\",",
            "  \"jlreq_core::Marked\",",
            "  \"jlreq_core::Sealed\",",
            "  \"jlreq_core::Gone\",",
            "  \"jlreq::Elsewhere\",",
            "]",
            "",
            "[[module]]",
            "closed = [\"ignored::Thing\"]",
        ]);
        let scratch = Scratch::new("types-closed", &[("docs/public-api.toml", &contract)])
            .expect("a scratch directory");
        let library = "pub enum Open { A }\n#[non_exhaustive]\npub enum Marked { A }\npub struct Sealed { a: u8 }\n";
        let whole = tree(scratch.path(), &[("crates/jlreq-core/src/lib.rs", library)]);
        let refused: Vec<(String, usize)> = whole
            .iter()
            .filter(|finding| finding.kind.label() == "semver-openness")
            .map(|finding| (finding.file.clone(), finding.line))
            .collect();
        assert_eq!(
            refused,
            [
                (String::from("crates/jlreq-core/src/lib.rs"), 2),
                (String::from("crates/jlreq-core/src/lib.rs"), 4),
                (String::from("docs/public-api.toml"), 6),
            ]
        );
        let messages = of_kind(&whole, "semver-openness");
        assert!(
            messages.iter().any(|(_, message)| {
                message
                == "`jlreq_core::Marked` is listed in `closed` in docs/public-api.toml and carries \
                    `#[non_exhaustive]`; a type is one or the other"
            }),
            "{messages:#?}"
        );
        assert!(
            messages.iter().any(|(_, message)| message
                == "lists `jlreq_core::Gone`, and jlreq_core declares no `pub` struct or enum of \
                    that name"),
            "{messages:#?}"
        );
        let part = tree(scratch.path(), &[("crates/jlreq-core/src/x.rs", library)]);
        assert_eq!(
            of_kind(&part, "semver-openness").len(),
            2,
            "without the library's root the list is not held to it"
        );
    }

    #[test]
    fn a_tree_holding_a_library_and_no_closed_list_is_refused() {
        let scratch = Scratch::new(
            "types-unlisted",
            &[("docs/public-api.toml", "[[module]]\n")],
        )
        .expect("a scratch directory");
        let findings = tree(
            scratch.path(),
            &[(
                "crates/jlreq/src/lib.rs",
                "#[non_exhaustive]\npub enum Open { A }\n",
            )],
        );
        assert_eq!(
            of_kind(&findings, "semver-openness"),
            pairs(&[(
                1,
                "has no `closed = [ … ]` list before its first table, so no reader can tell which \
                 published types are closed"
            )])
        );
        let missing = Scratch::new("types-no-contract", &[]).expect("a scratch directory");
        let without = tree(
            missing.path(),
            &[(
                "crates/jlreq/src/lib.rs",
                "#[non_exhaustive]\npub enum Open { A }\n",
            )],
        );
        assert_eq!(of_kind(&without, "semver-openness").len(), 1);
    }

    #[test]
    fn the_closed_list_is_read_and_every_line_it_cannot_read_is_a_problem() {
        let read = Contract::parse("closed = [\"jlreq::A\", \"jlreq_core::B\"]\n");
        assert!(read.listed);
        assert!(read.problems.is_empty(), "{:#?}", read.problems);
        assert!(read.closes("jlreq", "A") && read.closes("jlreq_core", "B"));
        assert!(!read.closes("jlreq", "B"));

        let problems = |source: &str| -> Vec<usize> {
            Contract::parse(source)
                .problems
                .iter()
                .map(|(line, _)| *line)
                .collect()
        };
        assert_eq!(problems("closed = \"jlreq::A\"\n"), [1]);
        let malformed = text(&[
            "closed = [",
            "  \"jlreq::A\",",
            "  \"jlreq::A\",",
            "  \"other::B\",",
            "  bare,",
            "  \"jlreq::\",",
            "  \"jlreq::A::B\",",
            "] trailing",
            "closed = []",
        ]);
        assert_eq!(problems(&malformed), [3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(problems("closed = [\n  \"jlreq::A\",\n"), [2]);
        let late = Contract::parse("# closed = [\"jlreq::X\"]\n[table]\nclosed = [\"jlreq::A\"]\n");
        assert!(!late.listed && late.closed.is_empty());
    }

    #[test]
    fn the_closed_list_of_a_repository_is_read_from_its_file() {
        let absent = Scratch::new("types-contract-absent", &[]).expect("a scratch directory");
        let read = Contract::read(absent.path()).expect("an absent file closes nothing");
        assert!(!read.listed && read.closed.is_empty());
        let present = Scratch::new(
            "types-contract-present",
            &[("docs/public-api.toml", "closed = [\"jlreq::A\"]\n")],
        )
        .expect("a scratch directory");
        let listed = Contract::read(present.path()).expect("the file is read");
        assert!(listed.closes("jlreq", "A"));
        let directory = Scratch::new(
            "types-contract-directory",
            &[("docs/public-api.toml/inside", "")],
        )
        .expect("a scratch directory");
        Contract::read(directory.path()).expect_err("a directory is not a file to read");
    }

    #[test]
    fn a_newtype_that_hands_out_what_it_wraps_is_refused() {
        let source = text(&[
            "use std::ops::Deref as Look;",
            "struct Name(String);",
            "struct Id { value: u32 }",
            "struct Pair(u8, u8);",
            "impl Deref for Name { type Target = String; }",
            "impl AsRef<str> for Name {}",
            "impl From<Name> for String {}",
            "impl From<Name> for u64 {}",
            "impl From<Name> for Label {}",
            "impl From<String> for Name {}",
            "impl Into<String> for Name {}",
            "impl Deref for Pair {}",
            "impl Look for Name {}",
            "impl std::borrow::Borrow<u32> for Id {}",
            "impl Display for Name {}",
            "impl From for Name {}",
            "impl Deref for [u8] {}",
            "use crate::Look as Again;",
            "impl Again for Id {}",
            "impl Name {}",
        ]);
        assert_eq!(
            lines(LIBRARY, &source, "implicit-scalar-erasure"),
            [5, 6, 7, 8, 11, 13, 14, 19]
        );
        let messages = found(LIBRARY, &source, "implicit-scalar-erasure");
        assert_eq!(
            messages.first(),
            Some(&(
                5,
                "`impl Deref for Name` hands out what the newtype `Name` wraps, `String`"
                    .to_owned()
            ))
        );
        assert!(messages.contains(&(
            7,
            "`impl From<Name> for String` turns the newtype `Name` back into `String`".to_owned()
        )));
    }

    #[test]
    fn a_newtype_erased_in_a_macro_s_tokens_is_refused() {
        let source = text(&[
            "struct Known(u8);",
            "macro_rules! newtype {",
            "    ($name:ident, $inner:ty) => {",
            "        struct $name($inner);",
            "        struct Pair(u8, u8);",
            "        impl Deref for $name { type Target = $inner; }",
            "        impl From<$name> for $inner {}",
            "        impl From<$name> for Label {}",
            "        impl<T> AsRef<T> for Known {}",
            "        impl Display for $name {}",
            "        impl Deref for Pair {}",
            "        impl From<Known> for u8 {}",
            "        struct Trailing(Vec<(u8, u8)>,);",
            "        impl Borrow<u8> for Trailing {}",
            "        struct Named { a: u8 }",
            "        impl Deref for Named {}",
            "        impl Inherent {}",
            "        impl From for Known {}",
            "    };",
            "}",
            "macro_rules! tail { () => { struct } }",
            "macro_rules! open { () => { impl Deref for",
            "} }",
        ]);
        assert_eq!(
            lines(LIBRARY, &source, "implicit-scalar-erasure"),
            [6, 7, 9, 12, 14]
        );
    }

    #[test]
    fn option_of_bool_is_refused_however_either_half_is_named() {
        let source = text(&[
            "struct S { flag: Option<bool>, other: Option<u8> }",
            "struct T { full: std::option::Option<std::primitive::bool> }",
            "fn f() -> Option<bool> { None }",
            "fn g() { let x = Option::<bool>::None; }",
            "type Flag = bool;",
            "use std::option::Option as Maybe;",
            "fn h(x: Maybe<Flag>, y: Maybe<u8>) {}",
            "thread_local! { static X: RefCell<Option<bool>> = RefCell::new(None); }",
            "fn i() { assert_eq!(value, Option::<bool>::Some(true)); }",
            "fn j() -> Option<Vec<bool>> { None }",
            "fn k() -> Option { None }",
        ]);
        assert_eq!(
            found(LIBRARY, &source, "tri-state-bool"),
            pairs(&[
                (1, "`Option<bool>`"),
                (2, "`Option<std::primitive::bool>`, which is `Option<bool>`"),
                (3, "`Option<bool>`"),
                (4, "`Option<bool>`"),
                (7, "`Maybe<Flag>`, which is `Option<bool>`"),
                (8, "`Option<bool>`"),
                (9, "`Option<bool>`"),
            ])
        );
    }

    #[test]
    fn a_type_is_written_out_as_its_source_spells_it() {
        let written = |source: &str, style: Style| {
            let held: syn::Type = syn::parse_str(source).expect("a type");
            render(&held, style)
        };
        assert_eq!(
            written("std::collections::BTreeMap<String, Vec<u8>>", Style::Full),
            "std::collections::BTreeMap<String, Vec<u8>>"
        );
        assert_eq!(
            written("std::collections::BTreeMap<String, Vec<u8>>", Style::Last),
            "BTreeMap<String, Vec<u8>>"
        );
        assert_eq!(
            written("::core::fmt::Result", Style::Full),
            "::core::fmt::Result"
        );
        assert_eq!(written("&'a mut [u8; 4]", Style::Full), "&mut [u8; _]");
        assert_eq!(written("(u8, &str)", Style::Full), "(u8, &str)");
        assert_eq!(
            written("(dyn Any + 'static)", Style::Full),
            "(dyn Any + 'static)"
        );
        assert_eq!(
            written("impl Iterator<Item = u8>", Style::Full),
            "impl Iterator<Item = u8>"
        );
        assert_eq!(written("*const u8", Style::Full), "*u8");
        assert_eq!(written("!", Style::Full), "!");
        assert_eq!(written("_", Style::Full), "_");
        assert_eq!(written("fn(u8) -> u8", Style::Full), "…");
        assert_eq!(written("Box<dyn Fn()>", Style::Full), "Box<dyn Fn()>");
        assert_eq!(written("Wrapper<{ 3 }>", Style::Full), "Wrapper<…>");
        assert_eq!(
            written("impl Sized + use<'a>", Style::Full),
            "impl Sized + …"
        );
    }

    #[test]
    fn a_file_belongs_to_its_package_s_library_or_is_a_crate_of_its_own() {
        assert_eq!(home("crates/jlreq/src/a/b.rs"), "crates/jlreq/src");
        assert_eq!(home("xtask/src/lib.rs"), "xtask/src");
        assert_eq!(home("crates/jlreq/tests/t.rs"), "crates/jlreq/tests/t.rs");
        assert_eq!(home("fuzz/fuzz_targets/x.rs"), "fuzz/fuzz_targets/x.rs");
        assert_eq!(home("build.rs"), "build.rs");
        assert!(measuring("crates/jlreq/tests/behavior_support/facade.rs"));
        assert!(measuring("crates/jlreq/examples/quick_start.rs"));
        assert!(measuring("xtask/tests/lints.rs"));
        assert!(!measuring("crates/jlreq-core/src/pipeline/tests/search.rs"));
        assert!(!measuring("fuzz/fuzz_targets/composition.rs"));
    }
}
