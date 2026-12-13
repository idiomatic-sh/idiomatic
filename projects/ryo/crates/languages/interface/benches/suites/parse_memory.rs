//! Independent peak and retained-heap checks through the real parse memory service.
use crate::connection_fake::ConnProject;
use crate::language_capture::{FixtureEvent, FixtureFile, check_operation_count};
use crate::numbered_fake::BatchWalk;
use ryo_language::{
    ByteSlice, HeapBytes, LanguageConnection, ParseMemory as _, ParseMemoryError,
    ParseMemoryMultiplier, ParseMemoryReport, ParseMemorySample, ParseMemoryService,
    ScratchShrinkError, ScratchShrinkReport, ScratchShrinkSample, SourcePath,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// The parser fixture emits one root and one token spanning the entire sample.
fn fixture_file(source: &[u8]) -> Result<FixtureFile, ReplayError> {
    let end = u32::try_from(source.len()).map_err(|err| ReplayError::new(err.to_string()))?;
    Ok(FixtureFile {
        path: "contract.fixture".to_owned(),
        source: source.to_vec(),
        events: vec![
            FixtureEvent::EnterNode { kind: 0, start: 0 },
            FixtureEvent::Token {
                kind: 1,
                start: 0,
                end,
            },
            FixtureEvent::LeaveNode { end },
        ],
        targets: Vec::new(),
        floats: Vec::new(),
        links: Vec::new(),
    })
}

/// Replay the adapter's budget contract using pinned readings instead of a process allocator.
pub(crate) struct ParseMemoryReplay;

impl ReplayCase<RecordingKit> for ParseMemoryReplay {
    const OPERATION: OperationId = OperationId::new("language.walk.parse_memory");
    type Prepared = (
        LanguageConnection<ComponentKit>,
        Vec<u8>,
        ParseMemoryMultiplier,
        [usize; 2],
        ComponentKit,
    );
    type Expected = String;
    type Output<'a> = (Result<ParseMemoryReport, ParseMemoryError>, usize);

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let [repeat, ceiling, during, after]: [usize; 4] =
            std::str::from_utf8(capture.file("request.txt")?)
                .map_err(|err| ReplayError::new(err.to_string()))?
                .split_whitespace()
                .map(str::parse::<usize>)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|err| ReplayError::new(err.to_string()))?
                .try_into()
                .map_err(|values: Vec<usize>| {
                    ReplayError::new(format!(
                        "expected repeat, multiplier and two readings, got {values:?}"
                    ))
                })?;
        let ceiling = ParseMemoryMultiplier::from(
            u32::try_from(ceiling).map_err(|err| ReplayError::new(err.to_string()))?,
        );
        let source = capture.file("line.txt")?.repeat(repeat);
        let file = fixture_file(&source)?;
        let kit = kit.at_point(
            "ryo_language::walk::concepts::parse_memory::service::ParseMemoryService.check_multiplier",
        );
        let walk = BatchWalk {
            files: std::collections::HashMap::from([(0_u32, file)]),
            instruments: kit.clone(),
        };
        let linked = ryo_language::link!(
            "bench-lang",
            walk: walk,
            project: ConnProject,
            dictionaries: ryo_language::DictionaryFactory::new(kit.clone()),
            instruments: kit.clone(),
        )
        .map_err(|err| ReplayError::new(err.to_string()))?;
        let expected = std::str::from_utf8(capture.file("report.txt")?)
            .map_err(|err| ReplayError::new(err.to_string()))?
            .to_owned();
        Ok(Preparation {
            prepared: (linked, source, ceiling, [during, after], kit),
            expected,
        })
    }

    fn run((linked, source, ceiling, peaks, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let mut calls = 0_usize;
        let result = ParseMemoryService::new(ryo_language::FileTreeFactory::new(kit.clone()), kit)
            .check_multiplier(
                linked,
                ParseMemorySample {
                    path: SourcePath::from("contract.fixture"),
                    source: ByteSlice::from(source.as_slice()),
                    max_multiplier: *ceiling,
                },
                || {
                    let bytes = peaks.get(calls).copied().unwrap_or(usize::MAX);
                    calls += 1;
                    HeapBytes::from(bytes)
                },
            );
        (result, calls)
    }

    fn verify<'a>(
        expected: &Self::Expected,
        (answer, calls): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        checks.check(
            "parse-report",
            answer
                .map_err(|err| ReplayError::new(err.to_string()))
                .and_then(|report| {
                    let result = format!(
                        "{} {} {} {} {} {} {calls}",
                        usize::from(report.source_bytes),
                        usize::from(report.peak_heap_bytes),
                        usize::from(report.element_count),
                        u32::from(report.max_multiplier),
                        usize::from(report.budget_bytes()),
                        usize::from(report.multiplier_hundredths())
                    );
                    (result == *expected).then_some(()).ok_or_else(|| {
                        ReplayError::new(format!("unexpected parse report {result}"))
                    })
                }),
        );
    }
}

/// Warm up, visit the large file and return to a tiny one on the same reader.
pub(crate) struct ScratchReplay;

impl ReplayCase<RecordingKit> for ScratchReplay {
    const OPERATION: OperationId = OperationId::new("language.walk.scratch_shrink");
    type Prepared = (
        LanguageConnection<ComponentKit>,
        Vec<u8>,
        Vec<u8>,
        HeapBytes,
        [usize; 3],
        ComponentKit,
    );
    type Expected = String;
    type Output<'a> = (Result<ScratchShrinkReport, ScratchShrinkError>, usize);

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let [repeat, limit, baseline, after_large, after_tiny]: [usize; 5] =
            std::str::from_utf8(capture.file("request.txt")?)
                .map_err(|err| ReplayError::new(err.to_string()))?
                .split_whitespace()
                .map(str::parse::<usize>)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|err| ReplayError::new(err.to_string()))?
                .try_into()
                .map_err(|values: Vec<usize>| {
                    ReplayError::new(format!(
                        "expected repeat, ceiling and three live readings, got {values:?}"
                    ))
                })?;
        let tiny = capture.file("line.txt")?.to_vec();
        let large = tiny.repeat(repeat);
        let kit = kit.at_point("ryo_language::walk::concepts::parse_memory::service::ParseMemoryService.check_scratch_high_water_shrink");
        let walk = BatchWalk {
            files: std::collections::HashMap::from([
                (0_u32, fixture_file(&tiny)?),
                (1_u32, fixture_file(&large)?),
                (2_u32, fixture_file(&tiny)?),
            ]),
            instruments: kit.clone(),
        };
        let linked = ryo_language::link!(
            "bench-lang",
            walk: walk,
            project: ConnProject,
            dictionaries: ryo_language::DictionaryFactory::new(kit.clone()),
            instruments: kit.clone(),
        )
        .map_err(|err| ReplayError::new(err.to_string()))?;
        let expected = std::str::from_utf8(capture.file("report.txt")?)
            .map_err(|err| ReplayError::new(err.to_string()))?
            .to_owned();
        Ok(Preparation {
            prepared: (
                linked,
                large,
                tiny,
                HeapBytes::from(limit),
                [baseline, after_large, after_tiny],
                kit,
            ),
            expected,
        })
    }

    fn run((linked, large, tiny, limit, live, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let mut calls = 0_usize;
        let result = ParseMemoryService::new(ryo_language::FileTreeFactory::new(kit.clone()), kit)
            .check_scratch_high_water_shrink(
                linked,
                ScratchShrinkSample {
                    path: SourcePath::from("contract.fixture"),
                    large_source: ByteSlice::from(large.as_slice()),
                    tiny_source: ByteSlice::from(tiny.as_slice()),
                    max_retained_bytes: *limit,
                },
                || {
                    let bytes = live.get(calls).copied().unwrap_or(usize::MAX);
                    calls += 1;
                    HeapBytes::from(bytes)
                },
            );
        (result, calls)
    }

    fn verify<'a>(
        expected: &Self::Expected,
        (answer, calls): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        checks.check(
            "scratch-report",
            answer
                .map_err(|err| ReplayError::new(err.to_string()))
                .and_then(|report| {
                    let result = format!(
                        "{} {} {} {} {} {calls}",
                        usize::from(report.large_source_bytes),
                        usize::from(report.large_elements),
                        usize::from(report.retained_after_large),
                        usize::from(report.retained_after_tiny),
                        usize::from(report.max_retained_bytes)
                    );
                    (result == *expected).then_some(()).ok_or_else(|| {
                        ReplayError::new(format!("unexpected scratch report {result}"))
                    })
                }),
        );
    }
}
