//! Replay the `cache/memory` outbound adapter across all four corpora.
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::CorpusFixture;
use instrumentation::Instruments;
use ryo_query::outbound::cache::factory as cache_factory;
use ryo_query::outbound::cache::interface::CacheOutboundPort as _;
use ryo_query::outbound::cache::types::{Kept, KeptEntry, KeptKey, KeptRecord, KeptScope};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;

/// Prepared state for [`MemoryCacheReplay`].
pub(crate) struct MemoryCacheState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `cache::factory::memory` (`CacheOutboundPort::{keep, read}`).
pub(crate) struct MemoryCacheReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for MemoryCacheReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.cache.memory");
    type Prepared = MemoryCacheState<I>;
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
        let expected = memory::expected_lines(capture, "query.cache.memory\t")?;
        Ok(Preparation {
            prepared: MemoryCacheState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = cache_factory::memory(state.kit.clone());
        let scopes: Vec<KeptEntry> = state
            .fixture
            .files
            .iter()
            .enumerate()
            .map(|(ix, file)| {
                let mut key = [0_u8; 16];
                key[0] = u8::try_from(ix).unwrap_or(u8::MAX);
                key[1] = 3_u8;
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
        let total_bytes: usize = read_back
            .scopes
            .iter()
            .map(|entry| entry.scope.whole.0.len())
            .sum();
        let exact_match = read_back == kept;
        Ok(vec![format!(
            "query.cache.memory\tscopes={}\tbytes={total_bytes}\tmatch={exact_match}",
            read_back.scopes.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.cache.memory summary", expected, &rows),
            Err(err) => checks.check("query.cache.memory summary", Err(err)),
        }
    }
}
