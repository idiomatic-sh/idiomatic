//! Worker-bound walk requests with separately decoded answers.
use crate::language_capture;
use crate::language_capture::{FixtureEvent, FixtureFile};
use crate::numbered_fake::BatchWalkFactory;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;

use ryo_language::connection::types::LanguageConnection;
use ryo_language::walk::concepts::parse_memory::errors::{ParseMemoryError, ScratchShrinkError};
use ryo_language::walk::concepts::parse_memory::types::{
    HeapBytes, ParseMemoryMultiplier, ParseMemoryReport, ScratchShrinkReport,
};

use ryo_relations::catalog::schema::TokenLinkColumn;
use ryo_relations::catalog::types::Column;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_table::table::types::Count;
use std::collections::HashMap;

/// Select one typed arm in the supplied declaration order without invoking a provider.
pub(crate) struct KeyReplay;
impl ReplayCase<RecordingKit> for KeyReplay {
    const OPERATION: OperationId = OperationId::new("language.walk.match_key");
    type Prepared = ([Column; 2], Column, ComponentKit);
    type Expected = usize;
    type Output<'a> = Count;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
        let column = |name: &str| match name {
            "source" => Ok(Column::TokenLink(TokenLinkColumn::Source)),
            "target" => Ok(Column::TokenLink(TokenLinkColumn::Target)),
            _ => Err(ReplayError::new(format!("unknown token-link key {name}"))),
        };
        let request = str::from_utf8(capture.file("columns.txt")?)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let [first, second, requested]: [&str; 3] = request
            .split_whitespace()
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|tokens: Vec<_>| {
                ReplayError::new(format!("expected two arms and a request, got {tokens:?}"))
            })?;
        let expected = str::from_utf8(capture.file("expected.txt")?)
            .map_err(|err| ReplayError::new(err.to_string()))?
            .trim()
            .parse::<usize>()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(Preparation {
            prepared: (
                [column(first)?, column(second)?],
                column(requested)?,
                kit.at_point("ryo_language::walk::service::WalkService.key_ordinal"),
            ),
            expected,
        })
    }

    fn run((declared, requested, kit): &mut Self::Prepared) -> Self::Output<'_> {
        Self::measure_key(kit, declared, *requested)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "key-ordinal",
            (usize::from(actual) == *expected)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!("expected arm {expected}, observed {actual:?}"))
                }),
        );
    }
}

/// Builds a synthetic `FixtureFile` for Divan growth batch visits.
pub(crate) fn synthetic_walk_file(idx: u32) -> FixtureFile {
    let source = b"fn alpha(beta, gamma) { return delta }".to_vec();
    let events = vec![
        FixtureEvent::EnterNode {
            kind: 0_u16,
            start: 0_u32,
        },
        FixtureEvent::EnterNode {
            kind: 1_u16,
            start: 0_u32,
        },
        FixtureEvent::Token {
            kind: 2_u16,
            start: 3_u32,
            end: 8_u32,
        },
        FixtureEvent::Token {
            kind: 2_u16,
            start: 9_u32,
            end: 13_u32,
        },
        FixtureEvent::Token {
            kind: 2_u16,
            start: 15_u32,
            end: 20_u32,
        },
        FixtureEvent::Token {
            kind: 2_u16,
            start: 31_u32,
            end: 36_u32,
        },
        FixtureEvent::LeaveNode { end: 38_u32 },
        FixtureEvent::LeaveNode { end: 38_u32 },
    ];
    FixtureFile {
        path: format!("src/mod_{idx:04}.py"),
        source,
        events,
        targets: Vec::new(),
        floats: Vec::new(),
        links: vec![(2_u32, 3_u32), (3_u32, 4_u32), (4_u32, 5_u32)],
    }
}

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

impl<
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
    F: Fn(
        ComponentKit,
        BatchWalkFactory<ComponentKit>,
    ) -> Result<LanguageConnection<W, P>, FixedNamesError>,
> ReplayCase<RecordingKit, (RecordingKit, F)> for ParseMemoryReplay
{
    const OPERATION: OperationId = OperationId::new("language.walk.parse_memory");
    type Prepared = (
        LanguageConnection<W, P>,
        Vec<u8>,
        ParseMemoryMultiplier,
        [usize; 2],
        ComponentKit,
    );
    type Expected = String;
    type Output<'a> = (Result<ParseMemoryReport, ParseMemoryError>, usize);

    fn prepare(
        capture: &Capture,
        (kit, bind): (RecordingKit, F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, F)>>::OPERATION,
            1,
        )?;
        let [repeat, ceiling, during, after]: [usize; 4] =
            std::str::from_utf8(capture.file("request.txt.capture")?)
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
        {
            let control = RecordingKit::default().component();
            let walk =
                BatchWalkFactory::new(control.clone(), HashMap::from([(0_u32, file.clone())]));
            let isolated = bind(control, walk).map_err(|err| ReplayError::new(err.to_string()))?;
            Self::check_contracts(&isolated, &source)?;
        }
        let walk = BatchWalkFactory::new(kit.clone(), HashMap::from([(0_u32, file)]));
        let linked = bind(kit.clone(), walk).map_err(|err| ReplayError::new(err.to_string()))?;
        let expected = std::str::from_utf8(capture.file("report.txt.capture")?)
            .map_err(|err| ReplayError::new(err.to_string()))?
            .to_owned();

        Ok(Preparation {
            prepared: (linked, source, ceiling, [during, after], kit),
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        Self::measure(state)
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
                        usize::from(HeapBytes::from(&report)),
                        usize::from(Count::from(&report))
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

impl<
    W: WalkEngineServicePort + 'static,
    P: LinkedServicePort + 'static,
    F: FnOnce(
        ComponentKit,
        BatchWalkFactory<ComponentKit>,
    ) -> Result<LanguageConnection<W, P>, FixedNamesError>,
> ReplayCase<RecordingKit, (RecordingKit, F)> for ScratchReplay
{
    const OPERATION: OperationId = OperationId::new("language.walk.scratch_shrink");
    type Prepared = ScratchInput<W, P>;
    type Expected = String;
    type Output<'a> = (Result<ScratchShrinkReport, ScratchShrinkError>, usize);

    fn prepare(
        capture: &Capture,
        (kit, bind): (RecordingKit, F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, F)>>::OPERATION,
            1,
        )?;
        let [repeat, limit, baseline, after_large, after_tiny]: [usize; 5] =
            std::str::from_utf8(capture.file("request.txt.capture")?)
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
        let walk = BatchWalkFactory::new(
            kit.clone(),
            HashMap::from([
                (0_u32, fixture_file(&tiny)?),
                (1_u32, fixture_file(&large)?),
                (2_u32, fixture_file(&tiny)?),
            ]),
        );
        let linked = bind(kit.clone(), walk).map_err(|err| ReplayError::new(err.to_string()))?;
        let expected = std::str::from_utf8(capture.file("report.txt.capture")?)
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

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        Self::measure(state)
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

/// One linked worker, the two file samples, retained budget, heap trace and recorder.
pub(crate) type ScratchInput<W, P> = (
    LanguageConnection<W, P>,
    Vec<u8>,
    Vec<u8>,
    HeapBytes,
    [usize; 3],
    ComponentKit,
);
