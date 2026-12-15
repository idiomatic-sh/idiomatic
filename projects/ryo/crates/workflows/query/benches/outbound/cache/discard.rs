//! Replay the `cache/discard` outbound adapter across all four corpora.
use crate::outbound::corpus::memory as mem;
use crate::outbound::corpus::memory::CorpusFixture;
use instrumentation::Instruments;
use ryo_query::outbound::cache::factory as cache_factory;
use ryo_query::outbound::cache::interface::CacheOutboundPort as _;
use ryo_query::outbound::cache::types::{Kept, KeptEntry, KeptKey, KeptRecord, KeptScope};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Prepared state for [`DiscardReplay`].
pub(crate) struct DiscardState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `cache::factory::discard` (`CacheOutboundPort::{keep, read}`).
pub(crate) struct DiscardReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for DiscardReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.cache.discard");
    type Prepared = DiscardState<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = mem::load_corpus(capture)?;
        let expected = mem::expected_lines(capture, "query.cache.discard\t")?;
        Ok(Preparation {
            prepared: DiscardState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = cache_factory::discard(state.kit.clone());
        let scopes: Vec<KeptEntry> = state
            .fixture
            .files
            .iter()
            .enumerate()
            .map(|(ix, file)| {
                let mut key = [0_u8; 16];
                key[0] = u8::try_from(ix).unwrap_or(u8::MAX);
                KeptEntry {
                    key: KeptKey::from(key),
                    scope: KeptScope {
                        whole: KeptRecord::from(file.bytes()),
                    },
                }
            })
            .collect();
        let kept = Kept { scopes };
        adapter
            .keep(&kept)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let read_back = adapter
            .read()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(vec![format!(
            "query.cache.discard\tscopes={}",
            read_back.scopes.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => mem::matches_rows(checks, "query.cache.discard summary", expected, &rows),
            Err(err) => checks.check("query.cache.discard summary", Err(err)),
        }
    }
}
