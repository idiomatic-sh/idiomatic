//! Replay the `scheduler/rayon_over` outbound adapter across all four corpora.
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::CorpusFixture;
use instrumentation::Instruments;
use ryo_query::outbound::scheduler::factory as scheduler_factory;
use ryo_query::outbound::scheduler::factory::SharedPoolConnection;
use ryo_query::outbound::scheduler::interface::SchedulerOutboundPort as _;
use ryo_query::outbound::scheduler::types::WorkersAsked;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Prepared state for [`RayonOverReplay`].
pub(crate) struct RayonOverState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Shared Rayon thread pool handle.
    pool: SharedPoolConnection,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `scheduler::factory::rayon_over` (`SchedulerOutboundPort::{on_owner, spread}`).
pub(crate) struct RayonOverReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for RayonOverReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.scheduler.rayon_over");
    type Prepared = RayonOverState<I>;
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
        let expected = memory::expected_lines(capture, "query.scheduler.rayon_over\t")?;
        let pool = SharedPoolConnection::new(WorkersAsked::from(2_u32));
        Ok(Preparation {
            prepared: RayonOverState { fixture, pool, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = scheduler_factory::rayon_over(state.pool.clone(), state.kit.clone());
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
        let ordered: Vec<String> = spread.values.iter().map(ToString::to_string).collect();
        Ok(vec![format!(
            "query.scheduler.rayon_over\towner_jobs={owner_count}\toutputs={}\tvalues={}",
            spread.values.len(),
            ordered.join(",")
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(
                checks,
                "query.scheduler.rayon_over summary",
                expected,
                &rows,
            ),
            Err(err) => checks.check("query.scheduler.rayon_over summary", Err(err)),
        }
    }
}
