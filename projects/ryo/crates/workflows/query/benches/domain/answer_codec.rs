//! Replay the `answer_codec` domain service and its `key_inputs` concept across all four corpora.
use crate::application::pipeline;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::CorpusFixture;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::fmt::Write as _;
use std::path::Path;
use tempfile::TempDir;

/// Leading blake3 checksum (32 bytes) plus `RYCF\x01` header (5 bytes).
const FINDINGS_PREFIX_LEN: usize = 37;
/// Byte width of an encoded little-endian `u64` length or count prefix.
const U64_BYTES: usize = 8;
/// Byte width of a persisted `KeptKey`.
const KEY_BYTES: usize = 16;

/// Reads the single persisted 16-byte scope key directly from `cache_dir/findings.bin`.
fn read_persisted_scope_key(cache_dir: &Path) -> Result<String, ReplayError> {
    let raw = std::fs::read(cache_dir.join("findings.bin"))
        .map_err(|err| ReplayError::new(format!("read findings.bin: {err}")))?;
    let tail = raw
        .get(FINDINGS_PREFIX_LEN..)
        .ok_or_else(|| ReplayError::new("findings.bin shorter than header"))?;
    let (build_len_bytes, after_build_len) = tail
        .split_at_checked(U64_BYTES)
        .ok_or_else(|| ReplayError::new("findings.bin missing build length"))?;
    let build_len_arr: [u8; U64_BYTES] = build_len_bytes
        .try_into()
        .map_err(|err| ReplayError::new(format!("invalid build length: {err}")))?;
    let build_len = usize::try_from(u64::from_le_bytes(build_len_arr))
        .map_err(|err| ReplayError::new(err.to_string()))?;
    let after_build = after_build_len
        .get(build_len..)
        .ok_or_else(|| ReplayError::new("findings.bin truncated in build identity"))?;
    let (scope_count_bytes, after_count) = after_build
        .split_at_checked(U64_BYTES)
        .ok_or_else(|| ReplayError::new("findings.bin missing scope count"))?;
    let scope_count_arr: [u8; U64_BYTES] = scope_count_bytes
        .try_into()
        .map_err(|err| ReplayError::new(format!("invalid scope count: {err}")))?;
    let scope_count = u64::from_le_bytes(scope_count_arr);
    if scope_count != 1_u64 {
        return Err(ReplayError::new(format!(
            "expected exactly one persisted query scope, found {scope_count}"
        )));
    }
    let key_bytes = after_count
        .get(..KEY_BYTES)
        .ok_or_else(|| ReplayError::new("findings.bin truncated in scope key"))?;
    let mut key = String::with_capacity(KEY_BYTES * 2_usize);
    for byte in key_bytes {
        write!(key, "{byte:02x}").map_err(|err| ReplayError::new(err.to_string()))?;
    }
    Ok(key)
}

/// Price one scope-key or project-digest operation and observe the complete persisted key from
/// `findings.bin`.
pub(crate) struct ScopeReplay<const PROJECT: bool>;

impl<U, Bind, const PROJECT: bool> ReplayCase<RecordingKit, (RecordingKit, Bind)>
    for ScopeReplay<PROJECT>
where
    U: QueryUseCase + 'static,
    Bind: FnOnce(&CorpusFixture, &Path, ComponentKit) -> U,
{
    const OPERATION: OperationId = OperationId::new(if PROJECT {
        "query.project_digest"
    } else {
        "query.scope_key"
    });
    type Prepared = (CorpusFixture, TempDir, U);
    type Expected = (Vec<String>, String);
    type Output<'a> = Result<(Vec<String>, String), ReplayError>;

    fn prepare(
        capture: &Capture,
        (kit, bind): (RecordingKit, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = memory::load_corpus(capture)?;
        let report = memory::expected_lines(capture, "query.pipeline\t")?;
        let key = memory::text(capture, "scope-key.capture")?
            .trim_end()
            .to_owned();
        let cache_dir = TempDir::new().map_err(|err| ReplayError::new(err.to_string()))?;
        let service = bind(
            &fixture,
            cache_dir.path(),
            kit.at_point(
                <Self as ReplayCase<RecordingKit, (RecordingKit, Bind)>>::OPERATION.into(),
            ),
        );
        Ok(Preparation {
            prepared: (fixture, cache_dir, service),
            expected: (report, key),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let report = pipeline::execute_pipeline(&state.2, &state.0, Path::new("corpus"))?;
        let key = read_persisted_scope_key(state.1.path())?;
        Ok((report, key))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok((rows, key)) => {
                memory::matches_rows(checks, "query.pipeline summary", &expected.0, &rows);
                checks.check(
                    "query.persisted scope key",
                    if key == expected.1 {
                        Ok(())
                    } else {
                        Err(ReplayError::new(format!(
                            "expected {}, observed {key}",
                            expected.1
                        )))
                    },
                );
            }
            Err(err) => {
                checks.check(
                    "query.pipeline summary",
                    Err(ReplayError::new(err.to_string())),
                );
                checks.check("query.persisted scope key", Err(err));
            }
        }
    }
}
