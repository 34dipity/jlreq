#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 jlreq contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

set -euo pipefail
: "${GITHUB_REPOSITORY:?}" "${CANDIDATE_COMMIT:?}" "${VERSION:?}"

cd target/release-artifacts
shopt -s dotglob nullglob
files=(*)
for file in "${files[@]}"; do
	[[ -f ${file} && ! -L ${file} ]]
done

verify_archive() {
	local archive=$1 sbom=$2
	local -a policy=(
		--repo "${GITHUB_REPOSITORY}"
		--signer-workflow "${GITHUB_REPOSITORY}/.github/workflows/release-check.yml"
		--source-ref refs/heads/main --source-digest "${CANDIDATE_COMMIT}"
		--signer-digest "${CANDIDATE_COMMIT}" --deny-self-hosted-runners
	)
	gh attestation verify "${archive}" "${policy[@]}"
	gh attestation verify "${archive}" "${policy[@]}" \
		--predicate-type https://cyclonedx.org/bom --format json |
		jq -e --slurpfile sbom "${sbom}" '
      ($sbom | length) == 1 and $sbom[0].bomFormat == "CycloneDX" and
      any(.[]; .verificationResult.statement.predicate == $sbom[0])
    ' >/dev/null
}

verify_checksums() {
	local manifest=$1 expected
	shift
	expected=$(sha256sum "$@")
	printf '%s\n' "${expected}" | cmp - "${manifest}"
}

archives=()
for package in jlreq-core jlreq jlreq-conformance; do
	stem=${package}-${VERSION}
	verify_archive "${stem}.crate" "${stem}.cdx.json"
	archives+=("${stem}.crate")
done
verify_checksums "jlreq-${VERSION}-crates.sha256" "${archives[@]}"

targets=(
	x86_64-unknown-linux-gnu x86_64-unknown-linux-musl aarch64-unknown-linux-gnu
	x86_64-pc-windows-msvc x86_64-apple-darwin aarch64-apple-darwin
)
for target in "${targets[@]}"; do
	stem=jlreq-${VERSION}-${target}
	archive=${stem}.tar.gz
	if [[ ${target} == *windows* ]]; then
		archive=${stem}.zip
	fi
	verify_checksums "${archive}.sha256" --binary "${archive}"
	verify_archive "${archive}" "${stem}.cdx.json"
done

((${#files[@]} == 2 * ${#archives[@]} + 1 + 3 * ${#targets[@]}))
