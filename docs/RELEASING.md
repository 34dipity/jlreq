# Release procedure

A published version on crates.io is permanent.
Yanking it only prevents new resolutions.
The checks below leave the choice of date, tagging, and publication to a separate approval.

## Prepared state

Use `mise x -- just release-check` on a clean candidate.
The command runs `just local-check`, checks the packages with `just publish-dry-run`, and verifies the release state.
Full verification includes the [merge checks](adr/verify-reference-engines-by-stage.md), independent engine gates, proofs, coverage, Miri, fuzzing, cross-compilation, compatibility checks, and mutations for all three Rust products.
The census must pass for every engine pair before acceptance.

Cargo supplies the version of all three crates and `xtask` from `[workspace.package]`.
Both consumers of `jlreq-core` must declare the same version and the local path.
`just semver` checks the public API and the release series in [the API contract](public-api.toml).
After the baseline release, it also compares both libraries with their published APIs.

`just package` builds the archives and fetches locked dependencies into an isolated Cargo home.
It tests the extracted crates offline and installs the command line programs into a temporary directory.
The [release state check](../scripts/verify-release-state.sh) requires one checksum per crate and rejects an existing local tag.
For version `VERSION`, check `jlreq-core-VERSION.crate`, `jlreq-VERSION.crate`, and `jlreq-conformance-VERSION.crate` in `target/dist`.
The file `jlreq-VERSION-crates.sha256` lists the three archive checksums.

## Candidate verification

Run the manual **Release check** workflow on `main` with `recipes` empty.
Selecting individual recipes skips packaging.
The full workflow runs the release gates on Linux and `just test-ci` on Windows and macOS.
If a mutation shard fails, start a fresh run to give the reports a separate run ID.
After every gate passes, the workflow adds one CycloneDX SBOM and provenance attestation per crate.
The Linux jobs cover `x86_64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, and `aarch64-unknown-linux-gnu`.
The other targets are `x86_64-pc-windows-msvc`, `x86_64-apple-darwin`, and `aarch64-apple-darwin`.
Each target archive contains both `jlreq-conformance` and `jlreq-sample-engine`, licenses, and README, with a target checksum, SBOM, and attestations.

**Release** requires the candidate commit to belong to the history of `main`.
It checks the workflow, repository, branch, commit, and result of the supplied run.
The run must have exactly one successful `release candidate` job.
Download the artifacts into `target/release-artifacts` and inspect the package contents.
To repeat the [archive checks](../scripts/verify-release-artifacts.sh) on Linux, export `GITHUB_REPOSITORY`, `CANDIDATE_COMMIT`, and `VERSION` to the repository name with its namespace, full commit SHA, and Cargo version.

```sh
bash scripts/verify-release-artifacts.sh
```

The script recalculates every checksum and rejects unexpected files.
It runs `gh attestation verify` for the provenance and CycloneDX SBOM of each archive.
Both attestations must identify the repository, the **Release check** workflow, the commit, and the branch.
The publication workflow rejects attestations from self-hosted runners.
The attested SBOM must match the downloaded JSON document.
**Release** also compares the three crate archives with local builds before requesting a publication token.

## Repository settings before publication

The versioned policy is [`.github/REPOSITORY-SETTINGS.md`](../.github/REPOSITORY-SETTINGS.md).
A repository administrator must confirm that GitHub Actions requires full commit hashes.
The `release` environment must restrict deployment to `main`, require at least one reviewer, and disallow self-review.
Verify the `required` merge status, CodeQL, the dependency policy in `just deny`, `just reuse`, API checks, all mutation shards, and **Release check** for the candidate.
Resolve all high and critical security alerts and open dependency updates before publication.

Create the environment without a crate token.
Record the reviewer and organization settings in the handoff outside the repository.

## Candidate date

After approval of the publication date, run the following command with the approved date.

```sh
just finalize-release YYYY-MM-DD
```

The command checks the calendar date and adds `## [VERSION] - YYYY-MM-DD` below a fresh `[Unreleased]` heading.
It updates the comparison links and rejects a second entry for the same version.
Review and commit the change, then run **Release check** on the exact commit after it reaches `main`.
Record the successful run ID.
Confirm that each crate version and the tag `vVERSION` are still available.

## First publication

The first release uses the manual **Release** workflow in `initial-token` mode, protected by the `release` environment and its exact confirmation phrase.
Immediately before the approved run, add a narrowly scoped crates.io token as environment secret `CRATES_IO_TOKEN`.
Keep the token out of repository secrets.

The workflow publishes `jlreq-core` and waits for the index to list the exact version.
It then publishes `jlreq` and `jlreq-conformance` in order.
Only after all three uploads succeed does the workflow create and push the annotated version tag.
It creates the GitHub Release from the attested artifacts.

Offline verification uses the extracted core as a local dependency.
The published manifests resolve `jlreq-core` through the registry.

If an upload or polling step times out, inspect crates.io before retrying.
The upload may already be permanent.

## Trusted Publishing after the first release

After all initial uploads succeed, configure a Trusted Publisher for each of `jlreq-core`, `jlreq`, and `jlreq-conformance`.
Restrict each publisher to the repository, `.github/workflows/release.yml`, and the `release` environment.
Verify a later dry run or release through the OIDC path, then remove `CRATES_IO_TOKEN` and revoke the initial token.

Choose `trusted-publishing` for later releases.
The pinned crates.io authentication action exchanges GitHub OIDC for a short-lived token.
The tag and GitHub Release still occur only after every crate publication succeeds.
