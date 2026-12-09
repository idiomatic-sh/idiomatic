//! Replay the `cache/memory` outbound adapter across all four corpora.

use crate::outbound::corpus::memory::{CorpusFixture, expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_query::outbound::cache::factory::memory as memory_cache;
use ryo_query::outbound::cache::interface::CachePort as _;
use ryo_query::outbound::cache::types::{Kept, KeptEntry, KeptKey, KeptRecord, KeptScope};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::collections::BTreeMap;
use std::marker::PhantomData;

/// Prepared state for [`MemoryCacheReplay`].
pub(crate) struct MemoryCacheState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `cache::factory::memory` (`CachePort::{keep, read}`).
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
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.cache.memory\t")?;
        Ok(Preparation {
            prepared: MemoryCacheState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = memory_cache(state.kit.clone());
        let mut files = BTreeMap::new();
        for (ix, file) in state.fixture.files.iter().enumerate() {
            let mut key = [0_u8; 16];
            key[0] = u8::try_from(ix).unwrap_or(u8::MAX);
            let _prev = files.insert(KeptKey::from(key), KeptRecord::from(file.bytes()));
        }
        let kept = Kept {
            scopes: vec![KeptEntry {
                key: KeptKey::from([3_u8; 16]),
                scope: KeptScope {
                    whole: KeptRecord::from(b"whole".to_vec()),
                    files,
                },
            }],
        };
        adapter
            .keep(&kept)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let read_back = adapter
            .read()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let file_count: usize = read_back
            .scopes
            .iter()
            .map(|entry| entry.scope.files.len())
            .sum();
        Ok(vec![format!(
            "query.cache.memory\tscopes={}\tfiles={file_count}",
            read_back.scopes.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.cache.memory summary", expected, &rows),
            Err(err) => checks.check("query.cache.memory summary", Err(err)),
        }
    }
}
