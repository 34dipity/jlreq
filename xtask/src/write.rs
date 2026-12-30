// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every file `xtask` writes, creates or removes.
//!
//! Almost every gate only reads.
//! The few that write do so on request — `derive` and `generate` emit what they read and generated, and `panics --bless` rewrites its ledger — or into a scratch directory under `target/`, as `examples` does to build the documentation's examples; the tests write into scratch directories of their own.
//! Every one of those writes goes through a function here, and no other module asks `std::fs` for anything but a read, so what this program can change on disk is read in one file.
//! The other module that acts on the machine rather than reading it is `process`, which owns every process this program starts.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// Create `path` and its missing ancestors.
///
/// # Errors
///
/// Returns the filesystem error.
#[expect(
    clippy::disallowed_methods,
    reason = "The file writer creates missing directories for its output paths."
)]
pub fn directory(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

/// Remove a single file from a generated directory or fixture.
#[expect(
    clippy::disallowed_methods,
    reason = "The file writer removes generated files individually to preserve unrelated directories."
)]
pub(crate) fn remove_file(path: &Path) -> io::Result<()> {
    fs::remove_file(path)
}

/// A marker that gives one command exclusive access to a set of output files.
pub(crate) struct Reservation(PathBuf);

impl Reservation {
    pub(crate) fn acquire(path: PathBuf) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            directory(parent)?;
        }
        let mut marker = fs::File::create_new(&path).map_err(|error| {
            io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        })?;
        let reservation = Self(path);
        writeln!(marker, "{}", std::process::id())?;
        Ok(reservation)
    }

    pub(crate) fn check(&self) -> io::Result<()> {
        let path = self.0.display();
        let marker = fs::read_to_string(&self.0)
            .map_err(|error| io::Error::new(error.kind(), format!("{path}: {error}")))?;
        if marker == format!("{}\n", std::process::id()) {
            Ok(())
        } else {
            Err(io::Error::other(format!("lost the reservation at {path}")))
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if let Err(error) = self.check().and_then(|()| remove_file(&self.0)) {
            eprintln!("could not remove {}: {error}", self.0.display());
        }
    }
}

/// Remove a scratch directory and its contents.
///
/// # Errors
///
/// Returns the filesystem error if any entry cannot be removed.
#[expect(
    clippy::disallowed_methods,
    reason = "Scratch cleanup removes only the directory allocated for the run."
)]
pub fn remove_directory_tree(path: &Path) -> io::Result<()> {
    fs::remove_dir_all(path)
}

/// Write `contents` to the file at `path`, replacing whatever it held, and create the directories above it first.
///
/// # Errors
///
/// Returns the filesystem error.
pub fn file(path: &Path, contents: &[u8]) -> io::Result<()> {
    capture_file(path)?.write_all(contents)
}

#[expect(
    clippy::disallowed_methods,
    reason = "Only the file writer opens an output file for replacement."
)]
pub(crate) fn capture_file(path: &Path) -> io::Result<fs::File> {
    if let Some(parent) = path.parent() {
        directory(parent)?;
    }
    fs::File::create(path)
}

#[cfg(unix)]
fn same_file(first: &Path, second: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt as _;
    let a = fs::metadata(first)?;
    let b = fs::metadata(second)?;
    Ok(a.dev() == b.dev() && a.ino() == b.ino())
}

/// Without a portable file identity, protect even an identical copy of an input.
#[cfg(not(unix))]
fn same_file(first: &Path, second: &Path) -> io::Result<bool> {
    use std::io::Read as _;
    let input = fs::metadata(second)?;
    if !input.is_file() || fs::metadata(first)?.len() != input.len() {
        return Ok(false);
    }
    let bytes = |path: &Path| fs::File::open(path).map(|file| io::BufReader::new(file).bytes());
    for (a, b) in bytes(first)?.zip(bytes(second)?) {
        if a? != b? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn report_permissions(report: &Path, inputs: &[&Path]) -> io::Result<Option<fs::Permissions>> {
    match fs::symlink_metadata(report) {
        Ok(target) if !target.is_file() => Err(io::Error::other(
            "expected a regular report separate from the inputs",
        )),
        Ok(target) => {
            for &input in inputs {
                if same_file(report, input)? {
                    return Err(io::Error::other(format!(
                        "report would replace input {}",
                        input.display()
                    )));
                }
            }
            fs::File::options().write(true).open(report)?;
            Ok(Some(target.permissions()))
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) fn new_file(path: &Path) -> io::Result<fs::File> {
    fs::File::create_new(path)
}

pub(crate) fn comparison(
    report: &Path,
    inputs: [&str; 3],
    compare: impl FnOnce(&Path) -> io::Result<usize>,
) -> io::Result<usize> {
    replace(report, &inputs.map(Path::new), compare)
}

#[expect(
    clippy::disallowed_methods,
    reason = "Only the writer publishes a complete file."
)]
pub(crate) fn replace<T>(
    report: &Path,
    inputs: &[&Path],
    compare: impl FnOnce(&Path) -> io::Result<T>,
) -> io::Result<T> {
    let parent = report
        .parent()
        .ok_or_else(|| io::Error::other("missing output directory"))?;
    directory(parent)?;
    let label = parent.join(
        if report
            .file_name()
            .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."))
        {
            "census-stage"
        } else {
            ".census-report"
        },
    );
    let mut staging = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        staging.mode(0o700);
    }
    let stage = Scratch(numbered_directory(&label, || Ok(()), &mut staging)?);
    let pending = stage.path().join("diff");
    let count = compare(&pending)?;
    if let Some(permissions) = report_permissions(report, inputs)? {
        fs::set_permissions(&pending, permissions)?;
    }
    fs::rename(pending, report)?;
    Ok(count)
}

/// Make `directory` exist and hold no file, creating it and the directories above it when it is missing.
///
/// Only the files directly inside it are removed, and a directory inside it is an error rather than something to recurse into: this empties a directory of generated files, and a subdirectory there is something nobody generated.
pub(crate) fn emptied_directory(directory: &Path) -> io::Result<()> {
    self::directory(directory)?;
    for entry in fs::read_dir(directory)? {
        remove_file(&entry?.path())?;
    }
    Ok(())
}

/// Reset modification times of owned Racket bytecode artifacts to the Unix epoch.
pub(crate) fn age_compiled_files(directory: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        if !matches!(
            entry
                .path()
                .extension()
                .and_then(|extension| extension.to_str()),
            Some("zo" | "dep")
        ) {
            continue;
        }
        if !entry.file_type()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "compiled artifact is not a regular file",
            ));
        }
        fs::File::options()
            .write(true)
            .open(entry.path())?
            .set_times(fs::FileTimes::new().set_modified(std::time::SystemTime::UNIX_EPOCH))?;
    }
    Ok(())
}

/// A fresh directory under the system temporary directory, removed when dropped.
#[derive(Debug)]
pub struct Scratch(PathBuf);

impl Scratch {
    /// Create a new directory without replacing a pre-existing directory.
    pub(crate) fn exclusive(label: &str, check: impl Fn() -> io::Result<()>) -> io::Result<Self> {
        if label.is_empty()
            || !label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a scratch label must contain only ASCII letters, digits and hyphens",
            ));
        }
        exclusive_directory(&Self::location(label)?, check).map(Self)
    }

    /// Create an empty directory owned by this value.
    ///
    /// # Errors
    ///
    /// Returns the filesystem error, or [`io::ErrorKind::InvalidInput`] when `label` could name a path.
    pub fn empty(label: &str) -> io::Result<Self> {
        if label.is_empty()
            || !label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a scratch label must contain only ASCII letters, digits and hyphens",
            ));
        }
        Self::location(label)
            .and_then(|root| Self::recreate(root, remove_directory_tree, directory))
    }

    fn recreate(
        root: PathBuf,
        remove: impl FnOnce(&Path) -> io::Result<()>,
        create: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<Self> {
        match remove(&root) {
            Ok(()) => {},
            Err(error) if error.kind() == io::ErrorKind::NotFound => {},
            Err(error) => return Err(error),
        }
        create(&root)?;
        Ok(Self(root))
    }

    /// A fresh directory named for `label` and this process, holding each of `files` at its relative path.
    #[cfg(test)]
    pub(crate) fn new(label: &str, files: &[(&str, &str)]) -> io::Result<Self> {
        let scratch = Self::empty(label)?;
        for (name, contents) in files {
            file(&scratch.0.join(name), contents.as_bytes())?;
        }
        Ok(scratch)
    }

    /// Where the directory is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Where the directory for `label` is put in this process.
    fn location(label: &str) -> io::Result<PathBuf> {
        Self::location_with(label, |path| fs::canonicalize(path))
    }

    fn location_with(
        label: &str,
        canonicalize: impl FnOnce(&Path) -> io::Result<PathBuf>,
    ) -> io::Result<PathBuf> {
        canonicalize(&std::env::temp_dir()).map(|directory| {
            directory.join(format!(
                "jlreq-xtask-{label}-{process}",
                process = std::process::id()
            ))
        })
    }
}

pub(crate) fn job_directory(
    root: &Path,
    check: impl Fn() -> io::Result<()>,
) -> io::Result<PathBuf> {
    let checkout = fs::canonicalize(root)?;
    let namespace = crate::generate::sha256(checkout.as_os_str().as_encoded_bytes());
    let parent = checkout.join("target/kani-container");
    directory(&parent)?;
    let base = parent.join(format!("jlreq-kani-{namespace}-{}", std::process::id()));
    exclusive_directory(&base, check)
}

/// Create a numbered directory without replacing an existing entry.
pub(crate) fn exclusive_directory(
    base: &Path,
    check: impl Fn() -> io::Result<()>,
) -> io::Result<PathBuf> {
    numbered_directory(base, check, &mut fs::DirBuilder::new())
}

fn numbered_directory(
    base: &Path,
    check: impl Fn() -> io::Result<()>,
    builder: &mut fs::DirBuilder,
) -> io::Result<PathBuf> {
    builder.recursive(false);
    let mut ordinal = 0_usize;
    loop {
        check()?;
        let path = base.with_extension(ordinal.to_string());
        match builder.create(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                ordinal = ordinal
                    .checked_add(1)
                    .ok_or_else(|| io::Error::other("exclusive directory namespace exhausted"))?;
            },
            Err(error) => return Err(error),
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(error) = remove_directory_tree(&self.0) {
            eprintln!(
                "could not remove the scratch directory {}: {error}",
                self.0.display()
            );
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct SourceFile {
    path: String,
    digest: String,
}

pub(crate) struct SourceSnapshot {
    scratch: Scratch,
    source: PathBuf,
    files: Vec<SourceFile>,
}

impl SourceSnapshot {
    pub(crate) fn capture(
        root: &Path,
        paths: &[String],
        check: impl Fn() -> io::Result<()>,
    ) -> io::Result<Self> {
        let source = fs::canonicalize(root)?;
        let scratch = Scratch::exclusive("kani-container-source", &check)?;
        let mut files = Vec::new();
        for path in snapshot_paths(paths)? {
            check()?;
            let bytes = regular_source(&source, &path)?;
            file(&scratch.path().join(&path), &bytes)?;
            files.push(SourceFile {
                path,
                digest: crate::generate::sha256(&bytes),
            });
        }
        if files.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "source snapshot is empty",
            ));
        }
        Ok(Self {
            scratch,
            source,
            files,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        self.scratch.path()
    }

    pub(crate) fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(|file| file.path.as_str())
    }

    pub(crate) fn verify_live(&self, paths: &[String]) -> io::Result<()> {
        let expected: Vec<_> = self.files.iter().map(|file| file.path.clone()).collect();
        if snapshot_paths(paths)? != expected {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "source inventory changed during the selected proof",
            ));
        }
        for file in &self.files {
            if crate::generate::sha256(&regular_source(&self.source, &file.path)?) != file.digest {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("source changed during the selected proof: {}", file.path),
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn verify_hashes(&self, actual: &[u8]) -> io::Result<()> {
        let mut expected = Vec::new();
        for file in &self.files {
            write!(&mut expected, "{}  {}\0", file.digest, file.path)?;
        }
        if actual == expected {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "container source bytes do not match the owned snapshot",
            ))
        }
    }

    pub(crate) fn identity(&self) -> String {
        crate::generate::sha256(&self.manifest())
    }

    pub(crate) fn manifest(&self) -> Vec<u8> {
        self.files
            .iter()
            .flat_map(|file| format!("{}\t{}\n", file.digest, file.path).into_bytes())
            .collect()
    }

    pub(crate) fn verify_inventory(&self, actual: &[u8]) -> io::Result<()> {
        let mut entries: Vec<_> = actual
            .split(|byte| *byte == 0)
            .filter(|entry| !entry.is_empty())
            .collect();
        entries.sort();
        let expected: Vec<_> = self
            .files
            .iter()
            .map(|file| format!("f {}", file.path).into_bytes())
            .collect();
        if entries
            .iter()
            .zip(&expected)
            .all(|(entry, expected)| *entry == expected.as_slice())
            && entries.len() == expected.len()
        {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "container workspace contains missing or additional input files",
            ))
        }
    }
}

fn snapshot_paths(paths: &[String]) -> io::Result<Vec<String>> {
    const CONFIG_PATH_COMPONENTS: usize = 2;
    let mut selected = Vec::new();
    for path in paths {
        let components: Vec<_> = Path::new(path).components().collect();
        if components.is_empty()
            || components
                .iter()
                .any(|component| !matches!(component, std::path::Component::Normal(_)))
            || path
                .bytes()
                .any(|byte| byte.is_ascii_control() || byte == b'\\')
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "snapshot source paths must be relative portable file paths",
            ));
        }
        if components.windows(CONFIG_PATH_COMPONENTS).any(|pair| {
            matches!(pair, [directory, file]
                if directory.as_os_str() == ".cargo"
                    && ["config", "config.toml"].iter().any(|name| file.as_os_str() == *name))
        }) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "kani-container does not yet support repository-local Cargo configuration",
            ));
        }
        let excluded = components.iter().any(|component| {
            let name = component.as_os_str();
            [
                ".git",
                ".aws",
                ".cargo",
                ".agents",
                ".codex",
                "target",
                "node_modules",
            ]
            .iter()
            .any(|excluded| name == *excluded)
                || name.as_encoded_bytes().starts_with(b".env")
        });
        if !excluded {
            selected.push(path.clone());
        }
    }
    selected.sort();
    selected.dedup();
    Ok(selected)
}

fn regular_source(root: &Path, relative: &str) -> io::Result<Vec<u8>> {
    let path = root.join(relative);
    let mut parent = root.to_path_buf();
    for component in Path::new(relative).components() {
        parent.push(component.as_os_str());
        if fs::symlink_metadata(&parent)?.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("snapshot refuses a source symlink: {relative}"),
            ));
        }
    }
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.file_type().is_file() || !fs::canonicalize(&path)?.starts_with(root) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("snapshot refuses a nonregular or escaping source: {relative}"),
        ));
    }
    fs::read(path)
}

#[cfg(all(test, unix))]
const NANOSECONDS_PER_SECOND: i128 = 1_000_000_000;

#[cfg(all(test, unix))]
fn file_timestamp(path: &Path) -> io::Result<i128> {
    use std::os::unix::fs::MetadataExt as _;
    let metadata = fs::metadata(path)?;
    i128::from(metadata.mtime())
        .checked_mul(NANOSECONDS_PER_SECOND)
        .and_then(|seconds| seconds.checked_add(i128::from(metadata.mtime_nsec())))
        .ok_or_else(|| io::Error::other("file timestamp exceeds the test representation"))
}

#[cfg(all(test, unix))]
const FILE_TIMESTAMP_EPOCH: i128 = 0;

#[cfg(all(test, windows))]
fn file_timestamp(path: &Path) -> io::Result<i128> {
    use std::os::windows::fs::MetadataExt as _;
    Ok(i128::from(fs::metadata(path)?.last_write_time()))
}

#[cfg(all(test, windows))]
const FILE_TIMESTAMP_EPOCH: i128 = 116_444_736_000_000_000;

#[cfg(test)]
mod snapshot_tests {
    use super::{
        Scratch, SourceSnapshot, age_compiled_files, file, file_timestamp, snapshot_paths,
    };
    use std::io;

    #[test]
    fn snapshots_refuse_escaping_paths_and_exclude_private_configuration() -> io::Result<()> {
        for path in [
            "../outside",
            "/outside",
            "source\\outside",
            "source\nsecret",
        ] {
            refused(
                snapshot_paths(&[path.to_owned()]),
                io::ErrorKind::InvalidInput,
            )?;
        }
        for path in [
            ".cargo/config",
            ".cargo/config.toml",
            "crates/core/.cargo/config.toml",
        ] {
            refused(
                snapshot_paths(&[path.to_owned()]),
                io::ErrorKind::InvalidInput,
            )?;
        }
        let paths = [
            "Cargo.toml",
            ".cargo/initial-release-patch.toml",
            ".cargo/unused-options.toml",
            ".aws/credentials",
            ".env",
            "target/old.json",
            "node_modules/private",
        ];
        check(
            snapshot_paths(&paths.map(str::to_owned))? == ["Cargo.toml"],
            "private non-proof inputs were copied",
        )
    }

    #[test]
    fn compiled_artifact_aging_preserves_bytes_and_ignores_absent_cache() -> io::Result<()> {
        let root = Scratch::empty("compiled-artifact-aging")?;
        let compiled = root.path().join("compiled");
        let artifact = compiled.join("module.zo");
        file(&artifact, b"compiled bytes")?;
        file(&compiled.join("module.dep"), b"dependency bytes")?;
        let unrelated = compiled.join("unrelated.txt");
        file(&unrelated, b"leave timestamp alone")?;
        let unrelated_timestamp = file_timestamp(&unrelated)?;
        age_compiled_files(&compiled)?;
        check(
            std::fs::read(&artifact)? == b"compiled bytes",
            "compiled bytes changed",
        )?;
        check(
            file_timestamp(&artifact)? == super::FILE_TIMESTAMP_EPOCH,
            "compiled artifact timestamp was not aged",
        )?;
        check(
            file_timestamp(&compiled.join("module.dep"))? == super::FILE_TIMESTAMP_EPOCH,
            "dependency timestamp was not aged",
        )?;
        check(
            file_timestamp(&unrelated)? == unrelated_timestamp,
            "unrelated timestamp changed",
        )?;
        age_compiled_files(&root.path().join("absent"))
    }

    #[test]
    fn snapshots_bind_current_source_and_refuse_a_stale_hash_report() -> io::Result<()> {
        let root = Scratch::empty("snapshot-contract")?;
        file(&root.path().join("src/lib.rs"), b"original")?;
        let paths = vec!["src/lib.rs".to_owned()];
        let snapshot = SourceSnapshot::capture(root.path(), &paths, || Ok(()))?;
        snapshot.verify_live(&paths)?;
        let hashes = format!("{}  src/lib.rs\0", crate::generate::sha256(b"original"));
        snapshot.verify_hashes(hashes.as_bytes())?;
        snapshot.verify_inventory(b"f src/lib.rs\0")?;
        refused(
            snapshot.verify_inventory(b"f src/lib.rs\0f .cargo/config.toml\0"),
            io::ErrorKind::InvalidData,
        )?;
        refused(
            snapshot.verify_inventory(b"l src/lib.rs\0"),
            io::ErrorKind::InvalidData,
        )?;
        refused(
            snapshot.verify_live(&["src/lib.rs".to_owned(), "new.rs".to_owned()]),
            io::ErrorKind::InvalidData,
        )?;
        refused(
            snapshot.verify_hashes(b"stale\0"),
            io::ErrorKind::InvalidData,
        )?;
        file(&root.path().join("src/lib.rs"), b"changed")?;
        refused(snapshot.verify_live(&paths), io::ErrorKind::InvalidData)
    }

    #[test]
    fn simultaneous_snapshots_keep_exclusive_bytes_and_cleanup_ownership() -> io::Result<()> {
        let first_root = Scratch::empty("snapshot-first-root")?;
        let second_root = Scratch::empty("snapshot-second-root")?;
        file(&first_root.path().join("src/lib.rs"), b"first")?;
        file(&second_root.path().join("src/lib.rs"), b"second")?;
        let paths = vec!["src/lib.rs".to_owned()];
        let first = SourceSnapshot::capture(first_root.path(), &paths, || Ok(()))?;
        let second = SourceSnapshot::capture(second_root.path(), &paths, || Ok(()))?;
        check(
            first.path() != second.path(),
            "live source snapshots share cleanup ownership",
        )?;
        check(
            std::fs::read(first.path().join("src/lib.rs"))? == b"first",
            "first snapshot bytes changed",
        )?;
        check(
            std::fs::read(second.path().join("src/lib.rs"))? == b"second",
            "second snapshot bytes changed",
        )?;
        drop(second);
        check(
            std::fs::read(first.path().join("src/lib.rs"))? == b"first",
            "second cleanup deleted first snapshot bytes",
        )
    }

    #[test]
    fn job_directories_reserve_distinct_per_run_names_without_replacing_evidence() -> io::Result<()>
    {
        let root = Scratch::empty("exclusive-job-contract")?;
        let first = super::job_directory(root.path(), || Ok(()))?;
        file(&first.join("receipt"), b"retained first evidence")?;
        let second = super::job_directory(root.path(), || Ok(()))?;
        check(
            first != second,
            "job reused a compiler and evidence namespace",
        )?;
        check(
            std::fs::read(first.join("receipt"))? == b"retained first evidence",
            "new job replaced old evidence",
        )
    }

    #[cfg(unix)]
    #[test]
    fn snapshots_refuse_a_regular_file_through_an_escaping_parent() -> io::Result<()> {
        let root = Scratch::empty("snapshot-root")?;
        let outside = Scratch::empty("snapshot-outside")?;
        file(&outside.path().join("secret"), b"private")?;
        std::os::unix::fs::symlink(outside.path(), root.path().join("escape"))?;
        refused(
            SourceSnapshot::capture(root.path(), &["escape/secret".to_owned()], || Ok(())),
            io::ErrorKind::InvalidInput,
        )
    }

    fn check(condition: bool, message: &str) -> io::Result<()> {
        if condition {
            Ok(())
        } else {
            Err(io::Error::other(message))
        }
    }

    fn refused<T>(result: io::Result<T>, kind: io::ErrorKind) -> io::Result<()> {
        match result {
            Err(error) if error.kind() == kind => Ok(()),
            Err(error) => Err(error),
            Ok(_) => Err(io::Error::other("invalid snapshot fixture was admitted")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, io};

    use super::{Scratch, directory, emptied_directory, file};

    #[cfg(unix)]
    #[test]
    fn a_comparison_restricts_access_before_it_writes_any_answers() {
        use std::os::unix::fs::PermissionsExt as _;

        let scratch = Scratch::new("report-directory-mode", &[]).expect("report folder");
        let report = scratch.path().join("changes");
        let mut access = None;
        super::comparison(&report, ["left", "right", "requests"], |pending| {
            let stage = pending.parent().expect("staging directory");
            access = Some(fs::metadata(stage)?.permissions().mode() & 0o077);
            file(pending, b"difference")?;
            Ok(1)
        })
        .expect("complete comparison");
        assert_eq!(access, Some(0));
        assert_eq!(fs::read(&report).expect("report"), b"difference");
    }

    #[test]
    fn a_report_can_have_the_next_staging_name() {
        let scratch =
            Scratch::new("report-name", &[(".census-report.0", "kept")]).expect("blocked name");
        let root = scratch.path();
        for name in [
            "deep/.cen\u{17f}us-report.0",
            ".census-report.1",
            ".CENSUS-REPORT.2",
            ".census-stage.0",
            "census-stage.0",
        ] {
            let report = root.join(name);
            let count = super::comparison(&report, ["left", "right", "requests"], |pending| {
                file(pending, b"difference")?;
                Ok(1)
            });
            assert!(matches!(count, Ok(1)));
            assert_eq!(fs::read(&report).expect("report"), b"difference");
        }
        assert_eq!(
            fs::read(root.join(".census-report.0")).expect("original"),
            b"kept"
        );
    }

    #[test]
    fn a_file_is_written_below_directories_that_did_not_exist() {
        let scratch = Scratch::new("write-file", &[]).expect("a scratch directory");
        let path = scratch.path().join("a").join("b").join("c.txt");
        file(&path, b"first").expect("written");
        file(&path, b"second").expect("rewritten");
        assert_eq!(fs::read(&path).expect("read back"), b"second");
    }

    #[test]
    fn an_emptied_directory_exists_and_holds_no_file() {
        let scratch = Scratch::new(
            "write-emptied",
            &[("bins/old.rs", "stale"), ("keep.rs", "kept")],
        )
        .expect("a scratch directory");
        let bins = scratch.path().join("bins");
        emptied_directory(&bins).expect("emptied");
        assert_eq!(fs::read_dir(&bins).expect("listed").count(), 0);
        assert!(
            fs::metadata(scratch.path().join("keep.rs")).is_ok_and(|metadata| metadata.is_file()),
            "only the named directory is emptied"
        );

        let fresh = scratch.path().join("fresh").join("bins");
        emptied_directory(&fresh).expect("created");
        assert!(fs::metadata(&fresh).is_ok_and(|metadata| metadata.is_dir()));
    }

    #[test]
    fn a_directory_inside_the_one_being_emptied_is_an_error() {
        let scratch =
            Scratch::new("write-nested", &[("bins/nested/a.rs", "")]).expect("a scratch directory");
        assert!(emptied_directory(&scratch.path().join("bins")).is_err());
    }

    #[test]
    fn a_scratch_directory_holds_its_files_and_is_gone_once_dropped() {
        let path = {
            let scratch =
                Scratch::new("write-scratch", &[("x/y.txt", "y")]).expect("a scratch directory");
            assert_eq!(
                fs::read_to_string(scratch.path().join("x/y.txt")).expect("read back"),
                "y"
            );
            scratch.path().to_path_buf()
        };
        fs::metadata(&path).unwrap_err();
    }

    #[test]
    fn a_scratch_directory_left_behind_is_cleared_before_it_is_reused() {
        let stale = Scratch::location("write-stale").expect("a scratch path");
        directory(&stale).expect("a stale directory");
        file(&stale.join("x").join("y.txt"), b"left behind").expect("a stale file");
        let scratch = Scratch::new("write-stale", &[]).expect("a scratch directory");
        assert_eq!(scratch.path(), stale);
        fs::metadata(scratch.path().join("x")).unwrap_err();
    }

    #[test]
    fn a_scratch_label_cannot_name_a_path() {
        for label in ["", "../outside", "inside/outside"] {
            match Scratch::empty(label) {
                Err(error) => assert_eq!(error.kind(), io::ErrorKind::InvalidInput),
                Ok(scratch) => panic!("created {}", scratch.path().display()),
            }
        }
    }

    #[test]
    fn a_scratch_directory_propagates_removal_and_creation_errors() {
        let root = Scratch::location("write-remove-error").expect("a scratch path");
        let removal = Scratch::recreate(
            root.clone(),
            |_| Err(io::Error::from(io::ErrorKind::PermissionDenied)),
            directory,
        )
        .expect_err("removal should fail");
        assert_eq!(removal.kind(), io::ErrorKind::PermissionDenied);

        let creation = Scratch::recreate(
            root,
            |_| Err(io::Error::from(io::ErrorKind::NotFound)),
            |_| Err(io::Error::from(io::ErrorKind::PermissionDenied)),
        )
        .expect_err("creation should fail");
        assert_eq!(creation.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn a_scratch_directory_propagates_location_errors() {
        let error = Scratch::location_with("write-location-error", |_| {
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        })
        .expect_err("location should fail");
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }
}
