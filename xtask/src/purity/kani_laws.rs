// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the actual scope decision for every dependency kind and membership flag.
//! Cargo meaning, string membership and complete manifest traversal remain external boundaries.

use super::{DependencyKind, DependencyMembership};

#[kani::proof]
fn development_only_dependencies_keep_their_scope() {
    const NORMAL_KIND: u8 = 0;
    const DEVELOPMENT_KIND: u8 = 1;
    let ordinary = kani::any::<bool>();
    let development_only = kani::any::<bool>();
    let kind = match kani::any::<u8>() {
        NORMAL_KIND => DependencyKind::Normal,
        DEVELOPMENT_KIND => DependencyKind::Development,
        _ => DependencyKind::Build,
    };
    let admitted = kind.permits(DependencyMembership {
        ordinary,
        development_only,
    });
    kani::assert(
        !ordinary || admitted,
        "jlreq-law-assertion:ordinary-dependencies-keep-all-scopes",
    );
    kani::assert(
        ordinary || development_only || !admitted,
        "jlreq-law-assertion:unnamed-dependencies-are-refused",
    );
    kani::assert(
        ordinary || !admitted || kind == DependencyKind::Development,
        "jlreq-law-assertion:development-only-membership-keeps-scope",
    );
    kani::assert(
        kind != DependencyKind::Development || !development_only || admitted,
        "jlreq-law-assertion:development-only-membership-is-admitted-in-tests",
    );
    kani::cover!(ordinary, "jlreq-law-branch:ordinary-dependency-admitted");
    kani::cover!(
        !ordinary && !development_only,
        "jlreq-law-branch:unnamed-dependency-refused"
    );
    kani::cover!(
        !ordinary && development_only && kind == DependencyKind::Development,
        "jlreq-law-branch:development-only-dependency-admitted"
    );
    kani::cover!(
        !ordinary && development_only && kind == DependencyKind::Normal,
        "jlreq-law-branch:development-only-normal-dependency-refused"
    );
    kani::cover!(
        !ordinary && development_only && kind == DependencyKind::Build,
        "jlreq-law-branch:development-only-build-dependency-refused"
    );
    kani::cover!(true, "jlreq-law-reached");
}
