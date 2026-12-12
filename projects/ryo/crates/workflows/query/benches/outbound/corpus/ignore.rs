//! Replay the `corpus/ignore` outbound adapter across all four corpora.

use crate::corpus_walk::{ExpectedFile, ExpectedWalk, Source, Walk, verify_walk, walk};
use crate::outbound::corpus::memory::{expected_lines, load_corpus, materialize_corpus};
use instrumentation::Instruments;
use ryo_language::RootPath;
use ryo_query::outbound::corpus::factory::ignore as ignore_corpus;
use ryo_query::outbound::corpus::types::SkippedDirectories;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
use tempfile::TempDir;

/// Prepared state for [`IgnoreReplay`].
pub(crate) struct IgnoreState<I> {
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
    type Expected = ExpectedWalk;
    type Output<'a>
        = Result<Walk, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.corpus.ignore\t")?;
        let repo_dir = materialize_corpus(&fixture)?;
        let missing = std::fs::File::open(repo_dir.path().join("missing.absent"))
            .expect_err("fixture has no missing.absent")
            .to_string();
        let mut files = Vec::with_capacity(fixture.files.len());
        for file in &fixture.files {
            let metadata = std::fs::metadata(repo_dir.path().join(&file.path))
                .map_err(|error| ReplayError::new(error.to_string()))?;
            files.push(ExpectedFile {
                path: file.path.clone(),
                bytes: file.bytes(),
                metadata: Some(metadata),
            });
        }
        files.sort_by(|left, right| left.path.cmp(&right.path));
        let expected = ExpectedWalk {
            files,
            summary: expected,
            missing,
        };
        Ok(Preparation {
            prepared: IgnoreState { repo_dir, kit },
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
        walk(&adapter, root)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_walk(expected, actual, Source::Disk, checks);
    }
}
