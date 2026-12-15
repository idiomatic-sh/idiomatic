//! Replay the `path_globs` outbound port adapter across all four corpora.
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::CorpusFixture;
use instrumentation::Instruments;
use ryo_language::FilePath;
use ryo_query::outbound::path_globs::factory as path_globs_factory;
use ryo_query::outbound::path_globs::interface::PathGlobsOutboundPort as _;
use ryo_query::outbound::path_globs::types::SortedPaths;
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

/// Replay case for `PathGlobsOutboundPort::{parse, compile, select}`.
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
        let fixture = memory::load_corpus(capture)?;
        let expected = memory::expected_lines(capture, "query.path_globs\t")?;
        Ok(Preparation {
            prepared: PathGlobsState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = path_globs_factory::globset(state.kit.clone());
        let mut globs = Vec::new();
        for pattern in &state.fixture.globs {
            let glob = Glob::try_from(GlobSchema::from(pattern.clone()))
                .map_err(|err| ReplayError::new(format!("{err:?}")))?;
            adapter
                .parse(&glob)
                .map_err(|err| ReplayError::new(err.to_string()))?;
            globs.push(glob);
        }
        let mut excludes = Vec::new();
        for pattern in &state.fixture.excludes {
            let glob = Glob::try_from(GlobSchema::from(pattern.clone()))
                .map_err(|err| ReplayError::new(format!("{err:?}")))?;
            adapter
                .parse(&glob)
                .map_err(|err| ReplayError::new(err.to_string()))?;
            excludes.push(glob);
        }
        let compiled = adapter
            .compile(&globs)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let compiled_exclude = adapter
            .compile(&excludes)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let paths = SortedPaths::from(
            state
                .fixture
                .files
                .iter()
                .map(|file| FilePath::from(file.path.clone()))
                .collect::<Vec<_>>(),
        );
        let mut selected = Vec::new();
        adapter.select(&paths, &[&compiled], &compiled_exclude, &mut selected);
        let selected_paths: Vec<&str> = selected
            .iter()
            .filter_map(|ord| {
                usize::try_from(ord.0)
                    .ok()
                    .and_then(|idx| paths.as_ref().get(idx))
                    .map(AsRef::as_ref)
            })
            .collect();
        Ok(vec![format!(
            "query.path_globs\tmatched={}\tpaths={}",
            selected.len(),
            selected_paths.join(",")
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.path_globs summary", expected, &rows),
            Err(err) => checks.check("query.path_globs summary", Err(err)),
        }
    }
}
