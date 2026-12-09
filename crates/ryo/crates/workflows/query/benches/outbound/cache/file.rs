//! Replay the `cache/file` outbound adapter across all four corpora.

use crate::outbound::corpus::memory::{CorpusFixture, expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_query::outbound::cache::factory::file as file_cache;
use ryo_query::outbound::cache::interface::CachePort as _;
use ryo_query::outbound::cache::types::{
    BuildIdentity, CacheBuild, CacheDirectory, CacheLocation, Kept, KeptEntry, KeptKey, KeptRecord,
    KeptScope,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::collections::BTreeMap;
use std::marker::PhantomData;
use tempfile::TempDir;

/// Prepared state for [`FileReplay`].
pub(crate) struct FileState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Temporary cache root directory.
    cache_dir: TempDir,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `cache::factory::file` (`CachePort::{keep, read}`).
pub(crate) struct FileReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for FileReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.cache.file");
    type Prepared = FileState<I>;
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
        let expected = expected_lines(capture, "query.cache.file\t")?;
        let cache_dir = TempDir::new().map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(Preparation {
            prepared: FileState {
                fixture,
                cache_dir,
                kit,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let adapter = file_cache(
            CacheLocation {
                directory: CacheDirectory::from(state.cache_dir.path().to_path_buf()),
                build: CacheBuild::Explicit(BuildIdentity::from("replay-file-cache")),
            },
            state.kit.clone(),
        );
        let mut files = BTreeMap::new();
        for (ix, file) in state.fixture.files.iter().enumerate() {
            let mut key = [0_u8; 16];
            key[0] = u8::try_from(ix).unwrap_or(u8::MAX);
            let _prev = files.insert(KeptKey::from(key), KeptRecord::from(file.bytes()));
        }
        let kept = Kept {
            scopes: vec![KeptEntry {
                key: KeptKey::from([2_u8; 16]),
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
            "query.cache.file\tscopes={}\tfiles={file_count}",
            read_back.scopes.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.cache.file summary", expected, &rows),
            Err(err) => checks.check("query.cache.file summary", Err(err)),
        }
    }
}
