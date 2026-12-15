//! Replay the `query_headings` outbound port adapter across all four corpora.

use crate::outbound::corpus::memory::{
    CorpusFixture, expected_lines, load_corpus, make_query, matches_rows,
};
use instrumentation::Instruments;
use ryo_query::outbound::query_headings::factory::empty as empty_headings;
use ryo_query::outbound::query_headings::interface::QueryHeadingsOutboundPort as _;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Prepared state for [`QueryHeadingsReplay`].
pub(crate) struct QueryHeadingsState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `QueryHeadingsOutboundPort::headings`.
pub(crate) struct QueryHeadingsReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for QueryHeadingsReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.query_headings");
    type Prepared = QueryHeadingsState<I>;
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
        let expected = expected_lines(capture, "query.query_headings\t")?;
        Ok(Preparation {
            prepared: QueryHeadingsState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = empty_headings(state.kit.clone());
        let mut total_headings = 0_usize;
        for rule in &state.fixture.rules {
            let headings = adapter
                .headings(&make_query(&rule.query))
                .map_err(|err| ReplayError::new(err.to_string()))?;
            total_headings += headings.len();
        }
        Ok(vec![format!(
            "query.query_headings\tqueries={}\theadings={total_headings}",
            state.fixture.rules.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.query_headings summary", expected, &rows),
            Err(err) => checks.check("query.query_headings summary", Err(err)),
        }
    }
}
