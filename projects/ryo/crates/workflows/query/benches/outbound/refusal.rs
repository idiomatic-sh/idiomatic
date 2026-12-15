//! Replay the `refusal` outbound port adapter across all four corpora.
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::CorpusFixture;
use instrumentation::Instruments;
use ryo_query::outbound::refusal::factory as refusal_factory;
use ryo_query::outbound::refusal::interface::RefusalOutboundPort as _;
use ryo_query::outbound::refusal::types::Refusal;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Prepared state for [`RefusalReplay`].
pub(crate) struct RefusalState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `RefusalOutboundPort::refusal`.
pub(crate) struct RefusalReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for RefusalReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.refusal");
    type Prepared = RefusalState<I>;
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
        let expected = memory::expected_lines(capture, "query.refusal\t")?;
        Ok(Preparation {
            prepared: RefusalState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = refusal_factory::unspanned(state.kit.clone());
        let first_text = state
            .fixture
            .rules
            .last()
            .map_or("???", |rule| rule.query.as_str());
        let refusal = adapter.refusal(&memory::make_query(first_text), &[]);
        Ok(vec![format!(
            "query.refusal\tunspanned={}",
            matches!(refusal, Refusal::Unspanned)
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.refusal summary", expected, &rows),
            Err(err) => checks.check("query.refusal summary", Err(err)),
        }
    }
}
