// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::conform::Json;
use crate::kani::{self, ContainerProofContext, SelectedHarness};
use crate::process::{self, Finished, kani_docker::Job};
use crate::shared::{self, Gate};
use crate::write::{self, SourceSnapshot};

pub(crate) mod policy;

pub(crate) const GATE: Gate = Gate {
    name: "kani-container",
    purpose: "only the explicitly selected current core or tooling harnesses hold under the pinned verifier and bounded cached Linux container",
    reference: "xtask/src/kani_container.rs",
    run,
};

const IMAGE_HEX_DIGITS: usize = 64;
const PLATFORM: &str = "linux/amd64";
const MEMORY: &str = "4g";
const CPUS: &str = "2";
const PIDS: &str = "64";
const PID1_SECONDS: &str = "180";
const HARNESS_TIMEOUT: &str = "30s";
const STABLE_TOOLCHAIN: &str = "1.99.0";
const IMAGE_FORMAT: &str =
    "{\"id\":{{json .Id}},\"os\":{{json .Os}},\"architecture\":{{json .Architecture}}}";
const CGROUP_VALUES: &[u8] = b"4294967296\n0\n200000 100000\n64\n";
const WORK_PARENT: &str = "/tmp";
const REGISTRY: &str = "/usr/local/cargo/registry";
const CACHE: &str = "/cache";
const TEMPORARY: &str = "/tmp";
const SLEEP: &str = "/usr/bin/sleep";
const ENVIRONMENT: &str = "/usr/bin/env";
const CONTAINER_PATH: &str =
    "/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
const CARGO_HOME: &str = "/usr/local/cargo";
const RUSTUP_HOME: &str = "/usr/local/rustup";
const HOME: &str = "/root";
const GLOBAL_CARGO_CONFIGS: &[&str] = &[
    "/usr/local/cargo/config",
    "/usr/local/cargo/config.toml",
    "/tmp/.cargo/config",
    "/tmp/.cargo/config.toml",
    "/.cargo/config",
    "/.cargo/config.toml",
];
const MAX_EXPORT_BYTES: u64 = 16 * 1024 * 1024;
const MEMORY_LIMIT: &str = "/sys/fs/cgroup/memory.max";
const SWAP_LIMIT: &str = "/sys/fs/cgroup/memory.swap.max";
const CPU_LIMIT: &str = "/sys/fs/cgroup/cpu.max";
const PID_LIMIT: &str = "/sys/fs/cgroup/pids.max";

struct ImageId(String);

impl ImageId {
    fn parse(value: &str) -> io::Result<Self> {
        let valid = value.strip_prefix("sha256:").is_some_and(|hex| {
            hex.len() == IMAGE_HEX_DIGITS
                && hex
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
        });
        if valid {
            Ok(Self(value.to_owned()))
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "image must be an exact cached sha256 ID with 64 lowercase hex digits",
            ))
        }
    }

    fn validate(&self, inspected: &str) -> io::Result<()> {
        let facts = Json::parse(inspected)
            .map_err(|error| invalid(format!("invalid image inspection: {error:?}")))?;
        if facts.get("id").and_then(Json::as_text) == Some(self.0.as_str())
            && facts.get("os").and_then(Json::as_text) == Some("linux")
            && facts.get("architecture").and_then(Json::as_text) == Some("amd64")
        {
            Ok(())
        } else {
            Err(invalid("cached image identity or platform differs"))
        }
    }
}

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let Some((image, names)) = arguments.split_first() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "kani-container takes an image ID and one to four exact core or tooling harness names",
        ));
    };
    let image = ImageId::parse(image)?;
    let started = process::clock();
    let root = shared::workspace_root()?;
    let harnesses = kani::select_container_harnesses(&root, names)?;
    let scope = SelectedScope {
        root,
        harnesses,
        names,
    };
    let mut job = Job::new(&scope.root, started)?;
    let result = run_selected(&mut job, &image, &scope);
    let completed = job.finish(result)?;
    println!(
        "kani-container selected scope: {} current source harnesses audited; source sha256 {}; Linux/amd64, CPU2, memory4GiB, no swap, pids64; full Kani gate was not run",
        completed.count, completed.source
    );
    Ok(Vec::new())
}

struct CompletedSelection {
    count: usize,
    source: String,
}

struct SelectedScope<'a> {
    root: PathBuf,
    harnesses: Vec<SelectedHarness>,
    names: &'a [String],
}

fn run_selected(
    job: &mut Job,
    image: &ImageId,
    scope: &SelectedScope<'_>,
) -> io::Result<CompletedSelection> {
    let root = &scope.root;
    let selected = &scope.harnesses;
    job.check()?;
    let snapshot =
        SourceSnapshot::capture(root, &process::tracked_paths(root, &[])?, || job.check())?;
    snapshot.verify_live(&process::tracked_paths(root, &[])?)?;
    if &kani::select_container_harnesses(root, scope.names)? != selected {
        return Err(invalid(
            "selected source declarations changed during snapshot capture",
        ));
    }
    let evidence = job.evidence().to_path_buf();
    job.pin_local_endpoint()?;
    let inspected = require(job.run(&strings(&[
        "image",
        "inspect",
        "--format",
        IMAGE_FORMAT,
        &image.0,
    ]))?)?;
    image.validate(inspected.stdout_text()?)?;
    let image_digest = image
        .0
        .strip_prefix("sha256:")
        .ok_or_else(|| invalid("image identity lost its prefix"))?;
    let cache = root
        .join("target/kani-container-cache/linux-amd64")
        .join(image_digest);
    write::directory(&cache)?;
    let registry = process::kani_docker::registry()?;
    let create = create_arguments(&ContainerInputs {
        image,
        name: job.name(),
        cache: &cache,
        registry: registry.as_deref(),
    })?;
    let created = require(job.create(&create)?)?;
    write::file(&evidence.join("image.json"), &inspected.stdout)?;
    write::file(&evidence.join("container.id"), &created.stdout)?;
    write::file(
        &evidence.join("source.sha256"),
        snapshot.identity().as_bytes(),
    )?;
    write::file(
        &evidence.join("source-manifest.sha256"),
        &snapshot.manifest(),
    )?;
    copy_source(job, &snapshot)?;
    require(job.run(&strings(&["start", job.name()]))?)?;
    check_runtime(job, &evidence, selected)?;
    verify_container_inventory(job, &snapshot)?;
    let before = verify_container_source(job, &snapshot)?;
    write::file(&evidence.join("container-source-before.sha256"), &before)?;
    for (ordinal, harness) in selected.iter().enumerate() {
        check_proof_inputs(job, &snapshot, &evidence, &format!("{ordinal}-before"))?;
        prove_selected(job, harness, ordinal, &evidence)?;
        check_proof_inputs(job, &snapshot, &evidence, &format!("{ordinal}-after"))?;
    }
    verify_container_inventory(job, &snapshot)?;
    let after = verify_container_source(job, &snapshot)?;
    write::file(&evidence.join("container-source-after.sha256"), &after)?;
    snapshot.verify_live(&process::tracked_paths(root, &[])?)?;
    write::file(&evidence.join("source-after.sha256"), &snapshot.manifest())?;
    job.check()?;
    Ok(CompletedSelection {
        count: selected.len(),
        source: snapshot.identity(),
    })
}

struct ContainerInputs<'a> {
    image: &'a ImageId,
    name: &'a str,
    cache: &'a Path,
    registry: Option<&'a Path>,
}

fn create_arguments(input: &ContainerInputs<'_>) -> io::Result<Vec<OsString>> {
    let mut arguments = strings(&[
        "create",
        "--pull=never",
        "--platform",
        PLATFORM,
        "--name",
        input.name,
        "--label",
        &format!("jlreq.kani-owner={}", input.name),
        "--cpus",
        CPUS,
        "--memory",
        MEMORY,
        "--memory-swap",
        MEMORY,
        "--pids-limit",
        PIDS,
        "--network",
        "none",
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges",
        "--workdir",
        &workspace(input.name),
        "--entrypoint",
        SLEEP,
        "--env",
        "RUSTUP_TOOLCHAIN=1.99.0",
        "--env",
        "RUSTUP_AUTO_INSTALL=0",
        "--env",
        "CARGO_NET_OFFLINE=true",
        "--env",
        "CARGO_BUILD_JOBS=2",
        "--env",
        "CARGO_INCREMENTAL=0",
        "--env",
        &format!("CARGO_TARGET_DIR={CACHE}/jobs/{}/target", input.name),
        "--mount",
        &mount(input.cache, CACHE, false)?,
    ]);
    if let Some(registry) = input.registry {
        arguments.extend(strings(&["--mount", &mount(registry, REGISTRY, true)?]));
    }
    arguments.extend(strings(&[&input.image.0, PID1_SECONDS]));
    Ok(arguments)
}

fn mount(source: &Path, target: &str, readonly: bool) -> io::Result<String> {
    let source = source
        .to_str()
        .ok_or_else(|| invalid("Docker bind source is not UTF-8"))?
        .replace('"', "\"\"");
    Ok(format!(
        "type=bind,\"source={source}\",target={target}{}",
        if readonly { ",readonly" } else { "" }
    ))
}

fn copy_source(job: &Job, snapshot: &SourceSnapshot) -> io::Result<()> {
    let arguments = vec![
        OsString::from("cp"),
        snapshot.path().join(".").into_os_string(),
        OsString::from(format!("{}:{}", job.name(), workspace(job.name()))),
    ];
    require(job.run(&arguments)?).map(|_| ())
}

fn exec_arguments(job: &Job, command: &[&str]) -> Vec<OsString> {
    let mut arguments = strings(&[
        "exec",
        job.name(),
        ENVIRONMENT,
        "-i",
        &format!("PATH={CONTAINER_PATH}"),
        &format!("HOME={HOME}"),
        &format!("CARGO_HOME={CARGO_HOME}"),
        &format!("RUSTUP_HOME={RUSTUP_HOME}"),
        &format!("RUSTUP_TOOLCHAIN={STABLE_TOOLCHAIN}"),
        "RUSTUP_AUTO_INSTALL=0",
        "CARGO_NET_OFFLINE=true",
        "CARGO_BUILD_JOBS=2",
        "CARGO_INCREMENTAL=0",
        &format!("CARGO_TARGET_DIR={}", target_directory(job.name())),
    ]);
    arguments.extend(strings(command));
    arguments
}

fn check_runtime(job: &Job, evidence: &Path, selected: &[SelectedHarness]) -> io::Result<()> {
    for config in GLOBAL_CARGO_CONFIGS {
        require(job.run(&exec_arguments(job, &["test", "!", "-e", config]))?)?;
    }
    let caps = require(job.run(&exec_arguments(
        job,
        &["cat", MEMORY_LIMIT, SWAP_LIMIT, CPU_LIMIT, PID_LIMIT],
    ))?)?;
    write::file(&evidence.join("cgroup.txt"), &caps.stdout)?;
    validate_caps(&caps.stdout)?;
    let stable = require(job.run(&exec_arguments(
        job,
        &["rustup", "show", "active-toolchain"],
    ))?)?;
    if !stable
        .stdout_text()?
        .starts_with(&format!("{STABLE_TOOLCHAIN}-"))
    {
        return Err(invalid("container Cargo bootstrap toolchain differs"));
    }
    let version = require(job.run(&exec_arguments(job, &["cargo", "kani", "--version"]))?)?;
    write::file(&evidence.join("verifier.txt"), &version.stdout)?;
    let findings = kani::version_findings(version.stdout_text()?);
    if !findings.is_empty() {
        return Err(invalid(findings.join("\n")));
    }
    let metadata = require(job.run(&exec_arguments(
        job,
        &[
            "cargo",
            "metadata",
            "--offline",
            "--locked",
            "--no-deps",
            "--format-version",
            "1",
        ],
    ))?)?;
    write::file(&evidence.join("cargo-metadata.json"), &metadata.stdout)?;
    write::file(&evidence.join("cargo-bootstrap.txt"), &stable.stdout)?;
    for harness in selected {
        harness.validate_target(metadata.stdout_text()?, &workspace(job.name()))?;
    }
    Ok(())
}

fn workspace(name: &str) -> String {
    format!("{WORK_PARENT}/{name}")
}

fn target_directory(name: &str) -> String {
    format!("{CACHE}/jobs/{name}/target")
}

fn verify_container_inventory(job: &Job, snapshot: &SourceSnapshot) -> io::Result<()> {
    let arguments = exec_arguments(
        job,
        &["find", ".", "!", "-type", "d", "-printf", "%y %P\\0"],
    );
    let inventory = require(job.run(&arguments)?)?;
    snapshot.verify_inventory(&inventory.stdout)
}

fn validate_caps(actual: &[u8]) -> io::Result<()> {
    if actual == CGROUP_VALUES {
        Ok(())
    } else {
        Err(invalid(
            "actual cgroup limits differ from CPU2/memory4GiB/no-swap/pids64",
        ))
    }
}

fn verify_container_source(job: &Job, snapshot: &SourceSnapshot) -> io::Result<Vec<u8>> {
    let mut arguments = exec_arguments(job, &["sha256sum", "--zero", "--"]);
    arguments.extend(snapshot.paths().map(OsString::from));
    let hashes = require(job.run(&arguments)?)?;
    snapshot.verify_hashes(&hashes.stdout)?;
    Ok(hashes.stdout)
}

fn check_proof_inputs(
    job: &Job,
    snapshot: &SourceSnapshot,
    evidence: &Path,
    stage: &str,
) -> io::Result<()> {
    verify_container_inventory(job, snapshot)?;
    let hashes = verify_container_source(job, snapshot)?;
    write::file(&evidence.join(format!("source-{stage}.sha256")), &hashes)
}

fn proof_arguments<'a>(package: &'a str, id: &'a str, output: &'a str) -> Vec<&'a str> {
    let mut arguments = vec![
        "cargo",
        "kani",
        "-p",
        package,
        "--lib",
        "--exact",
        "--harness",
        id,
        "--harness-timeout",
        HARNESS_TIMEOUT,
        "-Z",
        "unstable-options",
        "--export-json",
        output,
    ];
    if id == "region::grid::illustration::kani_laws::positive_weights_compare_without_narrowing" {
        arguments.extend(["--cbmc-args", "--refine-arithmetic"]);
    }
    arguments
}

fn prove_selected(
    job: &Job,
    harness: &SelectedHarness,
    ordinal: usize,
    evidence: &Path,
) -> io::Result<()> {
    let remote = format!("{TEMPORARY}/{}-{ordinal}.json", job.name());
    require(job.run(&exec_arguments(job, &["test", "!", "-e", &remote]))?)?;
    println!("kani-container selected: {}", harness.id());
    let proof = proof_arguments(harness.package_name(), harness.id(), &remote);
    let finished = job.run(&exec_arguments(job, &proof))?;
    write::file(
        &evidence.join(format!("{ordinal}.stdout")),
        &finished.stdout,
    )?;
    write::file(
        &evidence.join(format!("{ordinal}.stderr")),
        &finished.stderr,
    )?;
    require(finished)?;
    let local = evidence.join(format!("{ordinal}.json"));
    let arguments = vec![
        OsString::from("cp"),
        OsString::from(format!("{}:{remote}", job.name())),
        local.clone().into_os_string(),
    ];
    require(job.run(&arguments)?)?;
    if fs::metadata(&local)?.len() > MAX_EXPORT_BYTES {
        return Err(invalid(
            "Kani export exceeds the bounded audit memory limit",
        ));
    }
    let workspace = workspace(job.name());
    let target_directory = target_directory(job.name());
    harness.audit_export(
        &fs::read_to_string(local)?,
        &ContainerProofContext {
            workspace: &workspace,
            target_directory: &target_directory,
        },
    )
}

fn strings(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

fn require(finished: Finished) -> io::Result<Finished> {
    if finished.succeeded() {
        Ok(finished)
    } else {
        Err(io::Error::other(format!(
            "Docker command failed ({:?}): {}\n{}",
            finished.code,
            finished.stderr_text()?,
            finished.stdout_text()?
        )))
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

#[cfg(test)]
mod tests {
    use super::{CGROUP_VALUES, ContainerInputs, ImageId, create_arguments, validate_caps};
    use std::path::Path;

    const EXPECTED_MOUNTS: usize = 2;

    #[test]
    fn the_weighted_figure_keeps_the_audit_and_timeout_with_arithmetic_refinement()
    -> std::io::Result<()> {
        let name =
            "region::grid::illustration::kani_laws::positive_weights_compare_without_narrowing";
        let ordinary =
            "region::grid::illustration::kani_laws::column_foot_includes_twice_the_overflow";
        for id in [name, ordinary] {
            let mut expected = vec![
                "cargo",
                "kani",
                "-p",
                "jlreq-core",
                "--lib",
                "--exact",
                "--harness",
                id,
                "--harness-timeout",
                "30s",
                "-Z",
                "unstable-options",
                "--export-json",
                "proof.json",
            ];
            if id == name {
                expected.extend(["--cbmc-args", "--refine-arithmetic"]);
            }
            check(
                super::proof_arguments("jlreq-core", id, "proof.json") == expected,
                "refine only the symbolic weighted products without changing the checks or timeout",
            )?;
        }
        Ok(())
    }

    #[test]
    fn mutable_image_tags_and_shell_text_are_not_image_ids() -> std::io::Result<()> {
        for value in [
            "dotfiles-proofs:cached",
            "sha256:short",
            "sha256:$(command)",
        ] {
            refused(ImageId::parse(value), std::io::ErrorKind::InvalidInput)?;
        }
        Ok(())
    }

    #[test]
    fn image_identity_and_platform_must_match_the_exact_cached_input() -> std::io::Result<()> {
        let digest = "a".repeat(super::IMAGE_HEX_DIGITS);
        let image = ImageId::parse(&format!("sha256:{digest}"))?;
        let matching =
            format!("{{\"id\":\"sha256:{digest}\",\"os\":\"linux\",\"architecture\":\"amd64\"}}");
        image.validate(&matching)?;
        for changed in [
            matching.replace(&digest, &"b".repeat(super::IMAGE_HEX_DIGITS)),
            matching.replace("linux", "windows"),
            matching.replace("amd64", "arm64"),
        ] {
            refused(image.validate(&changed), std::io::ErrorKind::InvalidData)?;
        }
        Ok(())
    }

    #[test]
    fn compiler_and_model_targets_are_unique_per_job() -> std::io::Result<()> {
        let image = ImageId::parse(&format!("sha256:{}", "a".repeat(super::IMAGE_HEX_DIGITS)))?;
        let first = create_arguments(&ContainerInputs {
            image: &image,
            name: "first",
            cache: Path::new("cache,with-comma"),
            registry: None,
        })?;
        let second = create_arguments(&ContainerInputs {
            image: &image,
            name: "second",
            cache: Path::new("cache,with-comma"),
            registry: None,
        })?;
        for arguments in [&first, &second] {
            check(
                arguments.windows(EXPECTED_MOUNTS).any(|pair| {
                    pair == [
                        std::ffi::OsString::from("--entrypoint"),
                        std::ffi::OsString::from(super::SLEEP),
                    ]
                }),
                "container entrypoint differs",
            )?;
            check(
                arguments
                    .iter()
                    .any(|value| value == "type=bind,\"source=cache,with-comma\",target=/cache"),
                "CSV bind mount changed",
            )?;
        }
        let first_target = std::ffi::OsString::from(format!(
            "CARGO_TARGET_DIR={}",
            super::target_directory("first")
        ));
        let second_target = std::ffi::OsString::from(format!(
            "CARGO_TARGET_DIR={}",
            super::target_directory("second")
        ));
        check(
            first.contains(&first_target) && !first.contains(&second_target),
            "first model target was reused",
        )?;
        check(
            second.contains(&second_target) && !second.contains(&first_target),
            "second model target was reused",
        )?;
        Ok(())
    }

    #[test]
    fn real_limits_must_match_before_any_harness_can_run() -> std::io::Result<()> {
        validate_caps(CGROUP_VALUES)?;
        for values in [
            b"max\n0\n200000 100000\n64\n".as_slice(),
            b"4294967296\nmax\n200000 100000\n64\n".as_slice(),
            b"4294967296\n0\nmax 100000\n64\n".as_slice(),
        ] {
            refused(validate_caps(values), std::io::ErrorKind::InvalidData)?;
        }
        Ok(())
    }

    #[test]
    fn cached_container_limits_are_mandatory_and_caches_are_the_only_mounts() -> std::io::Result<()>
    {
        let image = ImageId::parse(&format!("sha256:{}", "a".repeat(super::IMAGE_HEX_DIGITS)))?;
        let arguments = create_arguments(&ContainerInputs {
            image: &image,
            name: "owned",
            cache: Path::new("cache"),
            registry: Some(Path::new("registry")),
        })?;
        for pair in [
            ["--cpus", "2"],
            ["--memory", "4g"],
            ["--memory-swap", "4g"],
            ["--pids-limit", "64"],
            ["--network", "none"],
            ["--cap-drop", "ALL"],
        ] {
            check(
                arguments
                    .windows(pair.len())
                    .any(|observed| observed == pair.map(std::ffi::OsString::from)),
                "resource or isolation flag is missing",
            )?;
        }
        check(
            arguments.iter().any(|value| value == "--pull=never"),
            "runner may pull an image",
        )?;
        check(
            !arguments
                .iter()
                .any(|value| value == "seccomp=unconfined" || value == "unconfined"),
            "default seccomp was relaxed",
        )?;
        check(
            arguments
                .iter()
                .filter(|value| value.as_os_str() == "--mount")
                .count()
                == EXPECTED_MOUNTS,
            "runner mounted additional host inputs",
        )
    }

    fn check(condition: bool, message: &str) -> std::io::Result<()> {
        if condition {
            Ok(())
        } else {
            Err(std::io::Error::other(message))
        }
    }

    fn refused<T>(result: std::io::Result<T>, kind: std::io::ErrorKind) -> std::io::Result<()> {
        match result {
            Err(error) if error.kind() == kind => Ok(()),
            Err(error) => Err(error),
            Ok(_) => Err(std::io::Error::other(
                "invalid container fixture was admitted",
            )),
        }
    }
}
