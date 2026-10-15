#!/bin/sh
# SPDX-FileCopyrightText: 2026 jlreq contributors
#
# SPDX-License-Identifier: MIT OR Apache-2.0

set -eu

control=docs/public-api.toml

contract_value() {
    key=$1
    values=$(sed -n "s/^${key} = \"\([^\"]*\)\"$/\\1/p" "$control")
    lines=$(printf '%s\n' "$values" | awk 'NF { count += 1 } END { print count + 0 }')
    if [ "$lines" -ne 1 ]; then
        echo "semver: $control must contain exactly one $key string" >&2
        exit 2
    fi
    printf '%s\n' "$values"
}

baseline_version=$(contract_value baseline_version)
compatible_series=$(contract_value compatible_series)

package_version() {
    package_id=$(cargo pkgid -p "$1")
    version=${package_id##*#}
    printf '%s\n' "${version##*@}"
}

current_version=$(package_version jlreq)
for package in jlreq-core jlreq-conformance; do
    version=$(package_version "$package")
    if [ "$version" != "$current_version" ]; then
        echo "semver: $package $version does not match jlreq $current_version" >&2
        exit 2
    fi
done

case "$baseline_version" in
    "$compatible_series".*) ;;
    *)
        echo "semver: baseline $baseline_version is outside compatible series $compatible_series" >&2
        exit 2
        ;;
esac

case "$current_version" in
    "$baseline_version" | "$compatible_series".*) ;;
    *)
        echo "semver: workspace products at $current_version are outside the $compatible_series.x contract in $control" >&2
        echo "semver: review and update the release-line policy before continuing" >&2
        exit 2
        ;;
esac

cargo run --quiet -p xtask -- api

if [ -n "${JLREQ_SEMVER_BASELINE_ROOT:-}" ]; then
    if [ ! -d "$JLREQ_SEMVER_BASELINE_ROOT" ] && [ ! -f "$JLREQ_SEMVER_BASELINE_ROOT" ]; then
        echo "semver: baseline root does not exist: $JLREQ_SEMVER_BASELINE_ROOT" >&2
        exit 2
    fi
    for package in jlreq-core jlreq; do
        RUSTDOCFLAGS='' cargo semver-checks check-release \
            --manifest-path "crates/$package/Cargo.toml" \
            --package "$package" \
            --baseline-root "$JLREQ_SEMVER_BASELINE_ROOT" \
            --release-type patch \
            --all-features
    done
    exit 0
fi

if [ "$current_version" = "$baseline_version" ]; then
    echo "semver: all three products are at the initial $current_version baseline; registry comparison for jlreq-core and jlreq begins with the next $compatible_series.x candidate"
    exit 0
fi

for package in jlreq-core jlreq; do
    RUSTDOCFLAGS='' cargo semver-checks check-release \
        --manifest-path "crates/$package/Cargo.toml" \
        --package "$package" \
        --release-type patch \
        --all-features
done
