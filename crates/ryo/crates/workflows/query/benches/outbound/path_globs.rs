//! Replay the `path_globs` outbound port adapter across all four corpora.

use crate::outbound::corpus::memory::{CorpusFixture, expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_language::FilePath;
use ryo_query::outbound::path_globs::factory::globset as globset_globs;
use ryo_query::outbound::path_globs::interface::PathGlobsPort as _;
use ryo_query::{Glob, GlobSchema};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Prepared state for [`PathGlobsReplay`].
pub(crate) struct PathGlobsState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `PathGlobsPort::{parse, compile, select}`.
pub(crate) struct PathGlobsReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for PathGlobsReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.path_globs");
    type Prepared = PathGlobsState<I>;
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
        let expected = expected_lines(capture, "query.path_globs\t")?;
        Ok(Preparation {
            prepared: PathGlobsState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = globset_globs(state.kit.clone());
        let mut globs = Vec::new();
        for pattern in &state.fixture.globs {
            let glob = Glob::try_from(GlobSchema::from(pattern.clone()))
                .map_err(|err| ReplayError::new(format!("{err:?}")))?;
            adapter
                .parse(&glob)
                .map_err(|err| ReplayError::new(err.to_string()))?;
            globs.push(glob);
        }
        let compiled = adapter
            .compile(&globs)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let empty_exclude = adapter
            .compile(&[])
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let paths: Vec<FilePath> = state
            .fixture
            .files
            .iter()
            .map(|file| FilePath::from(file.path.clone()))
            .collect();
        let mut selected = Vec::new();
        adapter.select(&paths, &[&compiled], &empty_exclude, &mut selected);
        let ordinals: Vec<String> = selected.iter().map(|ord| ord.0.to_string()).collect();
        Ok(vec![format!(
            "query.path_globs\tmatched={}\tordinals={}",
            selected.len(),
            ordinals.join(",")
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.path_globs summary", expected, &rows),
            Err(err) => checks.check("query.path_globs summary", Err(err)),
        }
    }
}
