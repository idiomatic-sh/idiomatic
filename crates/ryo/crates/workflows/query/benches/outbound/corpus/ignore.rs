//! Replay the `corpus/ignore` outbound adapter across all four corpora.

use crate::outbound::corpus::memory::{
    CorpusFixture, expected_lines, load_corpus, matches_rows, materialize_corpus,
};
use instrumentation::Instruments;
use ryo_language::{FilePath, RootPath};
use ryo_query::outbound::corpus::factory::ignore as ignore_corpus;
use ryo_query::outbound::corpus::interface::CorpusPort as _;
use ryo_query::outbound::corpus::types::{
    CorpusEntry, CorpusInput, CorpusInventory, CorpusListing, FileExecutable, FileStat,
    OriginatingRoot, OwnedCorpusEntry, RootState, SkippedDirectories,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
use std::path::Path;
use tempfile::TempDir;

/// Prepared state for [`IgnoreReplay`].
pub(crate) struct IgnoreState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Materialized repository directory.
    repo_dir: TempDir,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `corpus::factory::ignore` covering all 8 `CorpusPort` methods.
pub(crate) struct IgnoreReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for IgnoreReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.corpus.ignore");
    type Prepared = IgnoreState<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.corpus.ignore\t")?;
        let repo_dir = materialize_corpus(&fixture)?;
        Ok(Preparation {
            prepared: IgnoreState {
                fixture,
                repo_dir,
                kit,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let root = RootPath::from(state.repo_dir.path().to_string_lossy().into_owned());
        let adapter = ignore_corpus(
            root.clone(),
            Vec::new(),
            SkippedDirectories::default(),
            state.kit.clone(),
        );
        let root_ok = matches!(adapter.root(), RootState::Usable);
        let inv = adapter
            .inventory(CorpusListing::Walked)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let paths: Vec<FilePath> = match inv {
            CorpusInventory::Walked(entries) => entries
                .into_iter()
                .filter_map(|item| match item {
                    CorpusInput::Available(OwnedCorpusEntry::Stamped(entry)) => Some(entry.path),
                    CorpusInput::Available(OwnedCorpusEntry::Listed(path)) => Some(path),
                    CorpusInput::ReadFailed { .. } | CorpusInput::Unreadable { .. } => None,
                })
                .collect(),
            CorpusInventory::Listed { paths, .. } => paths.as_ref().to_vec(),
        };
        let mut total_bytes = 0_usize;
        let mut found_stats = 0_usize;
        let mut exec_true = 0_usize;
        let mut present_obs = 0_usize;
        for path in &paths {
            let version = adapter
                .read(CorpusEntry::Listed(path))
                .map_err(|err| ReplayError::new(err.to_string()))?;
            total_bytes += version.bytes.as_ref().len();
            let st = adapter
                .stat(path)
                .map_err(|err| ReplayError::new(err.to_string()))?;
            if matches!(st, FileStat::Found(_)) {
                found_stats += 1;
            }
            let exec = adapter
                .executable(path)
                .map_err(|err| ReplayError::new(err.to_string()))?;
            if matches!(exec, FileExecutable::PosixExecutable) {
                exec_true += 1;
            }
            if !matches!(
                adapter.observe_entry(Path::new(path.as_ref())),
                ryo_language::ObservedEntryState::Missing
            ) {
                present_obs += 1;
            }
        }
        let missing = adapter.missing_contribution(
            &OriginatingRoot::from(root),
            &FilePath::from("missing.absent".to_owned()),
        );
        let mut observed_count = 0_usize;
        adapter.observed(|_p, _s| observed_count += 1);
        Ok(vec![format!(
            "query.corpus.ignore\troot_ok={root_ok}\tfiles={}\tbytes={total_bytes}\tstats={found_stats}\texec={exec_true}\tpresent={present_obs}\tobserved={observed_count}\tmissing_nonempty={}\texpected_files={}",
            paths.len(),
            !missing.0.is_empty(),
            state.fixture.files.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.corpus.ignore summary", expected, &rows),
            Err(err) => checks.check("query.corpus.ignore summary", Err(err)),
        }
    }
}
