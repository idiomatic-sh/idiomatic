//! Replay the `scheduler/rayon` outbound adapter across all four corpora.

use crate::outbound::corpus::memory::{CorpusFixture, expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_query::outbound::scheduler::factory::rayon as rayon_scheduler;
use ryo_query::outbound::scheduler::interface::SchedulerPort as _;
use ryo_query::outbound::scheduler::types::WorkersAsked;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Prepared state for [`RayonReplay`].
pub(crate) struct RayonState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `scheduler::factory::rayon` (`SchedulerPort::{on_owner, spread}`).
pub(crate) struct RayonReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for RayonReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.scheduler.rayon");
    type Prepared = RayonState<I>;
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
        let expected = expected_lines(capture, "query.scheduler.rayon\t")?;
        Ok(Preparation {
            prepared: RayonState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = rayon_scheduler(WorkersAsked::from(2_u32), state.kit.clone());
        let jobs: Vec<usize> = state
            .fixture
            .files
            .iter()
            .map(|file| file.bytes().len())
            .collect();
        let owner_count = adapter
            .on_owner(|| jobs.len())
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let spread = adapter
            .spread(jobs, |_job, len| len)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let total_bytes: usize = spread.values.iter().sum();
        Ok(vec![format!(
            "query.scheduler.rayon\towner_jobs={owner_count}\toutputs={}\tbytes={total_bytes}",
            spread.values.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.scheduler.rayon summary", expected, &rows),
            Err(err) => checks.check("query.scheduler.rayon summary", Err(err)),
        }
    }
}
