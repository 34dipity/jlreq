// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The catalogue: every kind of shape the `lints` gate refuses, declared once.
//!
//! Each kind has a diagnostic label, a family of rules, and a remedy.
//! All of them are declared in one table here, by one macro, so the enum, [`Kind::ALL`] and every answer about a kind are the same list and a kind cannot be added to one of them and forgotten in another.
//! The whole final catalogue is declared from the start, whether or not its rule has been written: a kind's status says which.
//!
//! A kind's status is not declared here but read from its family's file under `rules/`, because enforcing a kind is the change that writes its rule, and that change should touch the family's own file and nothing another family shares.
//! `docs/design/strictness.md` lists every kind with its status and remedy, and the gate holds that document to this table in both directions.

use std::fmt;

use super::rules;

/// Declare the rule families: each one's variant, the file its rules live in, and the title the catalogue document gives its section.
macro_rules! families {
    ($($variant:ident => $file:literal, $title:literal;)+) => {
        /// A family of rules: the kinds one file under `xtask/src/lints/rules/` finds.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Family {
            $(
                #[doc = concat!("The rules of `", $file, "`.")]
                $variant,
            )+
        }

        impl Family {
            /// Every family, in the order the catalogue document gives their sections.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The repository path of the file holding this family's rules.
            #[must_use]
            pub const fn file(self) -> &'static str {
                match self {
                    $(Self::$variant => $file),+
                }
            }

            /// What the catalogue document calls this family.
            #[must_use]
            pub const fn title(self) -> &'static str {
                match self {
                    $(Self::$variant => $title),+
                }
            }
        }
    };
}

families! {
    Attributes => "xtask/src/lints/rules/attributes.rs", "Attributes and redirects";
    Types => "xtask/src/lints/rules/types.rs", "Types and aliases";
    Results => "xtask/src/lints/rules/results.rs", "Results, computations and the runtime";
    Defaults => "xtask/src/lints/rules/defaults.rs", "Defaults and imports";
    Jlreq => "xtask/src/lints/rules/jlreq.rs", "jlreq's own shapes";
}

impl Family {
    /// The kinds of this family its rules find today; every other kind of it is pending.
    #[must_use]
    pub const fn enforced(self) -> &'static [Kind] {
        rules::enforced(self)
    }

    /// Every kind this family owns, in catalogue order.
    pub fn kinds(self) -> impl Iterator<Item = Kind> {
        Kind::ALL
            .iter()
            .copied()
            .filter(move |kind| kind.family() == self)
    }
}

/// Declare the kinds: each one's variant, label, family and remedy.
macro_rules! kinds {
    ($($variant:ident => $label:literal, $family:ident, $remedy:expr;)+) => {
        /// One kind of Rust shape the `lints` gate refuses.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Kind {
            $(
                #[doc = concat!("`", $label, "`.")]
                $variant,
            )+
        }

        impl Kind {
            /// Every kind, in catalogue order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The label in reports and fixture paths.
            #[must_use]
            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => $label),+
                }
            }

            /// The family whose rules find this kind.
            #[must_use]
            pub const fn family(self) -> Family {
                match self {
                    $(Self::$variant => Family::$family),+
                }
            }

            /// What to write instead, and why the shape is refused.
            #[must_use]
            pub const fn remedy(self) -> &'static str {
                match self {
                    $(Self::$variant => $remedy),+
                }
            }
        }
    };
}

kinds! {
    AllowAttribute => "allow-attribute", Attributes, concat!(
        "Write `#[expect(lint, reason = \"…\")]` on the narrowest item that needs it. ",
        "An `allow` stays silent after the code it excused is gone, while an `expect` fails the build once nothing needs it, and wrapping either in `cfg_attr` does not change which of the two it is."
    );
    BroadExpectation => "broad-expectation", Attributes, concat!(
        "Put the `#[expect]` on the item or expression it excuses. ",
        "One on a module or a crate is fulfilled by the first hit and silently permits every later one."
    );
    VacuousCfg => "vacuous-cfg", Attributes, concat!(
        "Name a real target, feature or test condition, or delete the condition. ",
        "`cfg(any())`, `cfg(all())` and their negations are constants that hide code from every build, or pretend an unconditional item is conditional."
    );
    IncludeRedirect => "include-redirect", Attributes, concat!(
        "Declare the file as a module of its crate. ",
        "List unavoidable `#[path]` pairs in `docs/strictness/redirects.toml`."
    );
    OpaqueMacroSyntax => "opaque-macro-syntax", Attributes, concat!(
        "Write attributes, derive lists and `cfg` conditions out in the macro itself, give `include!` and `#[path]` one string literal, and import `include` and `cfg` under their own names. ",
        "What a metavariable, a computed path or a rename supplies is known only once the source is compiled, so no rule reading the source can tell whether it is an `allow`, a derived `Default`, a constant condition or a redirect, and it is refused rather than taken to be harmless."
    );
    OwnedTraitObject => "owned-trait-object", Types, concat!(
        "Use an enum for a closed set of implementations, or a generic parameter for an open one. ",
        "An owned `dyn Trait` erases the set exactly where ownership should make it explicit."
    );
    TraitObjectAlias => "trait-object-alias", Types, concat!(
        "Spell `dyn Trait` where it is used. ",
        "An alias of a trait object lets another file own one without the owned-trait-object rule seeing it."
    );
    OwnedPointerAlias => "owned-pointer-alias", Types, concat!(
        "Spell `Box`, `Rc` or `Arc` where the value is owned. ",
        "An alias of an owning pointer lets another file own a trait object behind a name no rule recognizes."
    );
    DerivedEnumDefault => "derived-enum-default", Defaults, concat!(
        "Construct the value by a named constructor at the call site that means it. ",
        "`#[default]` on a variant lets declaration order choose a domain state, and every struct deriving `Default` around the enum inherits that choice unreviewed."
    );
    DefaultDeriveAlias => "default-derive-alias", Defaults, concat!(
        "Import `Default` by its own name. ",
        "A renamed derive puts an enum default behind a name the derived-enum-default rule cannot recognize."
    );
    UnitDomainConversion => "unit-domain-conversion", Defaults, concat!(
        "Give the state a name and construct it by that name. ",
        "`From<()>` lets the absence of an argument choose a domain value."
    );
    SemanticDefault => "semantic-default", Defaults, concat!(
        "Use a named constructor for layout state, trace facts and protocol values. ",
        "`Default` lets `..Default::default()` invent a domain conclusion nobody named, and a new field or variant does not make a hand-written implementation fail to compile."
    );
    ForeignRemainder => "foreign-remainder", Defaults, concat!(
        "Build the whole value in this crate, naming every field. ",
        "`..Other::default()` takes the remainder from a type another crate owns, so a field it adds next arrives here already answered."
    );
    GlobImport => "glob-import", Defaults, concat!(
        "Name the imported items, and keep the name `prelude` for a module declared as one. ",
        "A glob lets a dependency or a sibling module add a name to this scope without this file changing, and only a module named `prelude` exists to be imported whole."
    );
    StringError => "string-error", Results, concat!(
        "Return a typed error whose variants say what failed. ",
        "A `String` cannot be matched exhaustively, given a stable code, or told apart from another failure with the same words."
    );
    UnitError => "unit-error", Results, concat!(
        "Return a closed error enum that says why the operation failed. ",
        "`Result<T, ()>` proves only that something went wrong."
    );
    StringAlias => "string-alias", Types, concat!(
        "Use a newtype for domain text and a typed enum for errors. ",
        "An alias of `String` or `str` lets another file hide a textual error behind a name the string-error rule cannot resolve."
    );
    ResultAlias => "result-alias", Types, concat!(
        "Spell `Result` with both of its arguments at the signature. ",
        "An alias lets another file hide a textual or unit error from the typed-error rules."
    );
    DiscardedResult => "discarded-result", Results, concat!(
        "Match the error, propagate it with `?`, or state the policy in a `let … else`. ",
        "`Result::ok`, `if let Ok` and `filter_map(Result::ok)` turn a failure into an absence nobody decided on."
    );
    DroppedComputation => "dropped-computation", Results, concat!(
        "Match, propagate, or bind the result to a name that states the policy. ",
        "`drop(fallible())` silences `must_use` exactly where the compiler would otherwise require the failure to be handled."
    );
    IgnoredComputation => "ignored-computation", Results, concat!(
        "Handle the computed value, or bind it to a name that says why it is not needed and consume it. ",
        "`let _ = …` and an underscore-prefixed binding silence the unused-variable and the must-use diagnostics both."
    );
    DirectJsonInput => "direct-json-input", Results, concat!(
        "Decode through the one reader that refuses a duplicated object key. ",
        "serde_json's own readers keep the last of two equal keys, so a case file or a replay bundle can be read as a document other than the bytes it holds."
    );
    WildcardOverOurOwn => "wildcard-over-our-own", Jlreq, concat!(
        "Name the remaining variants. ",
        "A catch-all arm over an enum this repository declares absorbs the next variant silently; over another workspace crate's non-exhaustive enum the compiler requires one, and it stays only beside an arm for every variant that enum has today."
    );
    VariantListComplete => "variant-list-complete", Types, concat!(
        "Derive the list from the enum, or put an exhaustive `match` beside it whose arms do nothing. ",
        "A hand-written array of every variant still compiles when a variant is added."
    );
    SemverOpenness => "semver-openness", Types, concat!(
        "Mark a public type `#[non_exhaustive]`, or list it as closed in `docs/public-api.toml`. ",
        "A public type that is neither has not said whether adding a variant or a field breaks its callers."
    );
    ImplicitScalarErasure => "implicit-scalar-erasure", Types, concat!(
        "Expose an explicit accessor such as `get`, `as_str` or `into_inner`. ",
        "`Deref`, `AsRef`, `Borrow`, `Into` and a representation-side `From` let generic code erase the distinction the newtype exists to keep."
    );
    TriStateBool => "tri-state-bool", Types, concat!(
        "Replace `Option<bool>` with an enum whose variants name all three states. ",
        "`None`, `Some(false)` and `Some(true)` carry meaning the type leaves every caller to rediscover."
    );
    ForgottenValue => "forgotten-value", Results, concat!(
        "Let the value drop, or hand it to an owner whose type makes the transfer explicit. ",
        "`mem::forget`, `ManuallyDrop`, `leak` and `into_raw` leave cleanup unenforced."
    );
    PoisonRecovery => "poison-recovery", Results, concat!(
        "Propagate a typed failure when a lock is poisoned. ",
        "`PoisonError::into_inner` and `clear_poison` turn a state a panic left half-updated back into an apparently valid value."
    );
    UnboundedChannel => "unbounded-channel", Results, concat!(
        "Use a bounded `sync_channel`, and say at its construction what happens when it is full. ",
        "An unbounded channel turns a stalled consumer into unbounded memory."
    );
    UnownedSpawn => "unowned-spawn", Results, concat!(
        "Start threads and processes only inside a named owner that joins, kills or reaps them on every path. ",
        "A bare `thread::spawn` or `Command::spawn` makes cleanup optional."
    );
    LossyText => "lossy-text", Results, concat!(
        "Keep the bytes until they can be decoded exactly or refused with a typed error. ",
        "`from_utf8_lossy` and `to_string_lossy` map distinct inputs to the same replacement character."
    );
    UncheckedCast => "unchecked-cast", Results, concat!(
        "Use `TryFrom`, or a named conversion whose range is stated and tested. ",
        "`as` truncates, wraps or saturates without a failure branch."
    );
    UnstatedSaturation => "unstated-saturation", Results, concat!(
        "Saturate only inside the named operations of the integer contract, whose names and documentation state the clamp. ",
        "Anywhere else use checked arithmetic and a typed refusal, because a saturated identifier or count is a wrong value that looks valid."
    );
    WrappingCounter => "wrapping-counter", Results, concat!(
        "Use checked arithmetic, or `fetch_update` with a typed refusal at exhaustion. ",
        "`wrapping_*` and `fetch_add` turn exhaustion into a plausible earlier value in a release build."
    );
    DirectionSite => "direction-site", Jlreq, concat!(
        "Take the direction from the axis types, or document the branch and its rule in `docs/direction-sites.toml`. ",
        "A bare comparison against a writing mode is one more place deciding what inline means."
    );
    ScalarSite => "scalar-site", Jlreq, concat!(
        "Keep the unit type, or explain the need for a raw number in `docs/scalar-sites.toml`. ",
        "A raw scalar at a module or API boundary has lost its unit and its axis."
    );
    RawGeometryScalar => "raw-geometry-scalar", Jlreq, concat!(
        "Use the axis-typed offset and extent types for positions and lengths. ",
        "A raw `i32` or `i64` position can be added to one on the other axis, and nothing refuses it."
    );
    FloatOutsideUnits => "float-outside-units", Jlreq, concat!(
        "Convert between floating point and the fixed-point units only in `crates/jlreq/src/units.rs`. ",
        "Floating point anywhere else makes a layout depend on rounding nobody can see."
    );
    SpecCitation => "spec-citation", Jlreq, concat!(
        "Cite the specification as a `JLReq: §x.y` line of the item's documentation, naming an address `spec/derived/rules.tsv` or `spec/derived/anchors.tsv` holds. ",
        "A citation that resolves to nothing is a claim nobody can check."
    );
    GlobalState => "global-state", Jlreq, concat!(
        "Pass the state explicitly. ",
        "A `static mut`, a `static` with interior mutability or a `thread_local!` makes a layout depend on what ran before it."
    );
}

impl Kind {
    /// The kind a label names, if any does.
    #[must_use]
    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.label() == label)
    }

    /// Whether the gate enforces this kind today, as its family's file says.
    #[must_use]
    pub fn status(self) -> Status {
        if self.family().enforced().contains(&self) {
            Status::Enforced
        } else {
            Status::Pending
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.label())
    }
}

/// Whether a kind's rule runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Each finding from the rule fails the gate.
    Enforced,
    /// It is part of the catalogue and no rule finds it yet.
    Pending,
}

impl Status {
    /// The word the catalogue document's status column writes.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Enforced => "enforced",
            Self::Pending => "pending",
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{Family, Kind, Status};

    #[test]
    fn every_label_names_one_kind_and_is_how_that_kind_is_found() {
        let mut labels = BTreeSet::new();
        for kind in Kind::ALL {
            assert!(labels.insert(kind.label()), "`{kind}` is declared twice");
            assert_eq!(Kind::from_label(kind.label()), Some(*kind));
            assert_eq!(kind.to_string(), kind.label());
            assert!(
                kind.label()
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'-'),
                "`{kind}` is a lowercase, hyphenated label"
            );
        }
        assert_eq!(Kind::from_label("no-such-kind"), None);
    }

    #[test]
    fn each_inventory_remedy_names_the_register_to_review() {
        for (kind, path) in [
            (Kind::DirectionSite, "docs/direction-sites.toml"),
            (Kind::ScalarSite, "docs/scalar-sites.toml"),
        ] {
            assert!(kind.remedy().contains(path));
        }
    }

    #[test]
    fn every_remedy_says_what_to_write_and_why() {
        for kind in Kind::ALL {
            let remedy = kind.remedy();
            assert!(remedy.ends_with('.'), "`{kind}`: {remedy}");
            assert!(
                remedy.matches(". ").count() >= 1,
                "`{kind}` says what to write and then why: {remedy}"
            );
            assert!(
                !remedy.contains('|'),
                "`{kind}` fits a table cell: {remedy}"
            );
        }
    }

    #[test]
    fn every_family_has_its_own_file_and_owns_a_kind() {
        let mut files = BTreeSet::new();
        for family in Family::ALL {
            assert!(files.insert(family.file()), "{family:?} shares a file");
            assert!(family.file().starts_with("xtask/src/lints/rules/"));
            assert_ne!(family.title(), "");
            assert!(family.kinds().count() > 0, "{family:?} owns no kind");
        }
        for kind in Kind::ALL {
            assert!(Family::ALL.contains(&kind.family()), "`{kind}`");
        }
    }

    #[test]
    fn a_family_enforces_only_kinds_it_owns_and_each_of_them_once() {
        for family in Family::ALL {
            let enforced = family.enforced();
            let distinct: BTreeSet<Kind> = enforced.iter().copied().collect();
            assert_eq!(
                distinct.len(),
                enforced.len(),
                "{family:?} lists a kind twice"
            );
            for kind in enforced {
                assert_eq!(kind.family(), *family, "{family:?} enforces `{kind}`");
                assert_eq!(kind.status(), Status::Enforced);
            }
        }
        for kind in Kind::ALL {
            let listed = kind.family().enforced().contains(kind);
            assert_eq!(kind.status() == Status::Enforced, listed, "`{kind}`");
        }
    }

    #[test]
    fn the_two_rules_this_engine_was_built_with_are_enforced() {
        assert_eq!(Kind::AllowAttribute.status(), Status::Enforced);
        assert_eq!(Kind::GlobImport.status(), Status::Enforced);
        assert_eq!(Status::Enforced.label(), "enforced");
        assert_eq!(Status::Pending.label(), "pending");
    }
}
