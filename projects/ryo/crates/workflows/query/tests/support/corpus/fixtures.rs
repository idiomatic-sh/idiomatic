//! Shared observations and post-timing checks for both corpus adapter replays.

use ryo_language::{FilePath, ObservedEntryState, RootPath};
use ryo_query::outbound::corpus::interface::CorpusOutboundPort;
use ryo_query::outbound::corpus::types::{
    CorpusEntry, CorpusInput, CorpusInventory, CorpusListing, FileExecutable, FileOrigin, FileStat,
    FileVersion, OriginatingRoot, OwnedCorpusEntry, RootState, StampedEntry,
};
use ryo_replay::{OracleChecks, ReplayError};
use std::path::{Path, PathBuf};

/// Original file before any observed adapter calls.
#[derive(Eq, PartialEq)]
pub(crate) struct ExpectedFile {
    /// Path within this fixture.
    pub(crate) path: String,
    /// Untouched fixture bytes.
    pub(crate) bytes: Vec<u8>,
}

/// Independent answers derived from the pinned input before running the adapter.
#[derive(Eq, PartialEq)]
pub(crate) struct ExpectedWalk {
    /// Paths in walk order and their original contents.
    pub(crate) files: Vec<ExpectedFile>,
    /// Captured aggregate answer.
    pub(crate) summary: Vec<String>,
    /// Expected diagnosis when the missing path is opened.
    pub(crate) missing: String,
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for ExpectedWalk {
    fn change(&mut self) -> Result<(), ReplayError> {
        ryo_replay::Counterexample::<Owner>::change(&mut self.summary)
    }
}

/// All results associated with the same discovered file.
struct ReadFile {
    /// Discovery path and initial stamp.
    entry: StampedEntry,
    /// Shared bytes and stamp from the read.
    version: FileVersion,
    /// Independent metadata lookup.
    stat: FileStat,
    /// Permission lookup.
    executable: FileExecutable,
    /// Project lookup result.
    state: ObservedEntryState,
}

/// Observations retained until the end of the timed call.
pub(crate) struct Walk {
    /// Availability of the requested corpus.
    root: RootState,
    /// Results in inventory order.
    files: Vec<ReadFile>,
    /// Entries visited by the observation callback.
    observed: Vec<(PathBuf, ObservedEntryState)>,
    /// Refusal returned for the absent path.
    missing: String,
}

/// Exercise all eight port methods, retaining errors and original file buffers.
pub(crate) fn walk(adapter: &impl CorpusOutboundPort, root: RootPath) -> Result<Walk, ReplayError> {
    let usable = adapter.root();
    let CorpusInventory::Walked(inputs) = adapter
        .inventory(CorpusListing::Walked)
        .map_err(|err| ReplayError::new(err.to_string()))?
    else {
        return Err(ReplayError::new("walk returned a listed inventory"));
    };
    let mut files = Vec::with_capacity(inputs.len());
    for input in inputs {
        let CorpusInput::Available(OwnedCorpusEntry::Stamped(entry)) = input else {
            return Err(ReplayError::new(format!(
                "unexpected walked input {input:?}"
            )));
        };
        let path = &entry.path;
        let version = adapter
            .read(CorpusEntry::Listed(path))
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let stat = adapter
            .stat(path)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let executable = adapter
            .executable(path)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let state = adapter.observe_entry(Path::new(path.as_ref()));
        files.push(ReadFile {
            entry,
            version,
            stat,
            executable,
            state,
        });
    }
    let missing = adapter.missing_contribution(
        &OriginatingRoot::from(root),
        &FilePath::from("missing.absent".to_owned()),
    );
    let mut observed = Vec::new();
    adapter.observed(|path, state| observed.push((path.to_path_buf(), state)));
    Ok(Walk {
        root: usable,
        files,
        observed,
        missing: missing.0,
    })
}

/// Origin determines inventory ordering, executable semantics and retained observations.
#[derive(Clone, Copy)]
pub(crate) enum Source<'a> {
    /// Walk a materialized repository.
    Disk(&'a [std::fs::Metadata]),
    /// Read the supplied files in their original order.
    Memory,
}

/// Verify the native stat values independently of the adapter's shared stamp builder.
#[cfg(unix)]
fn matches_native(origin: FileOrigin, metadata: &std::fs::Metadata) -> bool {
    use ryo_query::outbound::corpus::types::DiskMode;
    use std::os::unix::fs::MetadataExt as _;
    let FileOrigin::Disk {
        identity,
        modified,
        changed,
        mode: DiskMode::Posix(bits),
    } = origin
    else {
        return false;
    };
    let nanos =
        |seconds: i64, part: i64| i128::from(seconds) * 1_000_000_000_i128 + i128::from(part);
    identity.device.0 == metadata.dev()
        && identity.inode.0 == metadata.ino()
        && bits.0 == metadata.mode()
        && i128::from(modified.0) == nanos(metadata.mtime(), metadata.mtime_nsec())
        && i128::from(changed.0) == nanos(metadata.ctime(), metadata.ctime_nsec())
}

/// Hosts without POSIX identity expose the modification time and an unsupported mode.
#[cfg(not(unix))]
fn matches_native(origin: FileOrigin, metadata: &std::fs::Metadata) -> bool {
    use ryo_query::outbound::corpus::types::DiskMode;
    let FileOrigin::Disk {
        identity,
        modified,
        changed,
        mode: DiskMode::Unsupported,
    } = origin
    else {
        return false;
    };
    identity == Default::default()
        && changed.0 == 0_u64
        && metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .is_some_and(|time| time.as_nanos() == u128::from(modified.0))
}

/// Require one coherent snapshot for the original bytes at this exact path.
fn valid_file(file: &ReadFile, expected: &ExpectedFile, index: usize, source: Source<'_>) -> bool {
    let stamp = file.entry.stamp;
    let executable = match source {
        Source::Disk(_) if !cfg!(unix) => FileExecutable::Unsupported,
        Source::Disk(_) | Source::Memory => FileExecutable::PosixNotExecutable,
    };
    let correct_origin = match source {
        Source::Disk(stamps) => stamps
            .get(index)
            .is_some_and(|metadata| matches_native(stamp.origin, metadata)),
        Source::Memory => stamp.origin == FileOrigin::Given,
    };
    correct_origin
        && file.entry.path.as_ref() == expected.path
        && file.version.bytes.as_ref() == expected.bytes
        && matches!(&file.stat, FileStat::Found(entry) if entry == &file.entry)
        && file.version.stamp == stamp
        && usize::try_from(stamp.size.0) == Ok(expected.bytes.len())
        && stamp.executable == executable
        && file.executable == executable
        && file.state == ObservedEntryState::File
}

impl Walk {
    /// Reproduce the historical summary in addition to checking per-file answers.
    fn summary(&self, source: Source<'_>, count: usize) -> String {
        let (prefix, suffix) = match source {
            Source::Disk(_) => (
                "query.corpus.ignore\troot_ok",
                format!("\texpected_files={count}"),
            ),
            Source::Memory => ("query.corpus.memory\troot_usable", String::new()),
        };
        let files = self.files.len();
        let usable = self.root == RootState::Usable;
        let bytes: usize = self
            .files
            .iter()
            .map(|file| file.version.bytes.as_ref().len())
            .sum();
        let stats = self
            .files
            .iter()
            .filter(|file| matches!(file.stat, FileStat::Found(_)))
            .count();
        let exec = self
            .files
            .iter()
            .filter(|file| file.executable == FileExecutable::PosixExecutable)
            .count();
        let present = self
            .files
            .iter()
            .filter(|file| file.state == ObservedEntryState::File)
            .count();
        let observed = self.observed.len();
        let missing = !self.missing.is_empty();
        format!(
            "{prefix}={usable}\tfiles={files}\tbytes={bytes}\tstats={stats}\texec={exec}\tpresent={present}\tobserved={observed}\tmissing_nonempty={missing}{suffix}"
        )
    }
}

/// Verify all outputs after the measurement interval, including sorted disk observations.
pub(crate) fn verify_walk(
    expected: &ExpectedWalk,
    actual: Result<Walk, ReplayError>,
    source: Source<'_>,
    checks: &mut OracleChecks,
) {
    let walk = match actual {
        Ok(walk) => walk,
        Err(error) => {
            checks.check("walked inventory", Err(error));
            return;
        }
    };
    let summary = walk.summary(source, expected.files.len());
    checks.check(
        "walked inventory",
        if expected.summary.as_slice() == [summary.as_str()]
            && walk.files.len() == expected.files.len()
        {
            Ok(())
        } else {
            Err(ReplayError::new(format!(
                "unexpected corpus summary {summary}"
            )))
        },
    );
    checks.check(
        "missing contribution",
        if walk.missing == expected.missing {
            Ok(())
        } else {
            Err(ReplayError::new(format!(
                "wrong missing contribution reason {:?}",
                walk.missing
            )))
        },
    );
    for (index, reference) in expected.files.iter().enumerate() {
        let path = &reference.path;
        checks.check(
            &format!("file {index}"),
            if walk
                .files
                .get(index)
                .is_some_and(|file| valid_file(file, reference, index, source))
            {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "wrong corpus file, bytes or metadata at {path}"
                )))
            },
        );
    }
    let mut observed = Vec::new();
    if matches!(source, Source::Disk(_)) {
        observed.extend(
            expected
                .files
                .iter()
                .map(|file| (PathBuf::from(&file.path), ObservedEntryState::File)),
        );
        observed.sort_by(|left, right| left.0.cmp(&right.0));
    }
    checks.check(
        "observed entries",
        if walk.observed == observed {
            Ok(())
        } else {
            Err(ReplayError::new(format!(
                "unexpected corpus observations {:?}",
                walk.observed
            )))
        },
    );
}
