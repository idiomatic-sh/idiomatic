//! Worker-bound walk requests with separately decoded answers.
use crate::connection_fake::ConnProject;
use crate::language_capture::{FixtureEvent, FixtureFile, check_operation_count, decode_capture};
use crate::numbered_fake::BatchWalk;
use ryo_language::{
    Column, Count, HeapBytes, LanguageConnection, ParseMemoryError, ParseMemoryMultiplier,
    ParseMemoryReport, ScratchShrinkError, ScratchShrinkReport, TokenLinkColumn,
};
use ryo_language::{
    DictionaryFactory, FactSource, FileCompleteness, FileTree, FileTreeFactory, FileTrees as _,
    FillService, NumberedConsumer, NumberedFile, NumberedWalk, Symbol, Symbols,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::collections::HashMap;

/// Select one typed arm in the supplied declaration order without invoking a provider.
pub(crate) struct KeyReplay;
impl ReplayCase<RecordingKit> for KeyReplay {
    const OPERATION: OperationId = OperationId::new("language.walk.match_key");
    type Prepared = (
        Column,
        FillService<ComponentKit, ryo_language::CatalogService, [Column; 2]>,
    );
    type Expected = usize;
    type Output<'a> = Count;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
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
                column(requested)?,
                FillService::with_readers(
                    ryo_language::CatalogService,
                    kit.at_point("ryo_language::walk::service::FillKeyService.key_ordinal"),
                    [column(first)?, column(second)?],
                ),
            ),
            expected,
        })
    }

    fn run((requested, selector): &mut Self::Prepared) -> Self::Output<'_> {
        Self::select(selector, *requested)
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
        Self::validate_provider(&file)?;
        let kit = kit.at_point(
            "ryo_language::walk::concepts::parse_memory::service::ParseMemoryService.check_multiplier",
        );
        let walk = BatchWalk {
            files: HashMap::from([(0_u32, file)]),
            fills: FillService::new(ryo_language::CatalogService, kit.clone()),
        };
        let linked = ryo_language::link!(
            "bench-lang",
            walk: walk,
            project: ConnProject,
            dictionaries: DictionaryFactory::new(kit.clone()),
            instruments: kit.clone(),
        )
        .map_err(|err| ReplayError::new(err.to_string()))?;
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
                    let result = Self::format_report(&report, calls);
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
        let walk = BatchWalk {
            files: HashMap::from([
                (0_u32, fixture_file(&tiny)?),
                (1_u32, fixture_file(&large)?),
                (2_u32, fixture_file(&tiny)?),
            ]),
            fills: FillService::new(ryo_language::CatalogService, kit.clone()),
        };
        let linked = ryo_language::link!(
            "bench-lang",
            walk: walk,
            project: ConnProject,
            dictionaries: DictionaryFactory::new(kit.clone()),
            instruments: kit.clone(),
        )
        .map_err(|err| ReplayError::new(err.to_string()))?;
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

/// Owned observation buffers reserved before the numbered reader runs.
#[derive(Default)]
pub(crate) struct NumberedObservation {
    /// One entry per tree element, including the no-symbol slots.
    pub(crate) words: Vec<Symbol>,
    /// The requested per-file project notes.
    pub(crate) notes: Vec<u8>,
    /// Completion status for each consumer visit.
    pub(crate) visits: Vec<FileCompleteness>,
}

impl NumberedConsumer for NumberedObservation {
    type Instruments = ComponentKit;
    fn consume<F>(&mut self, file: NumberedFile<'_, ComponentKit, F>, _symbols: &mut Symbols)
    where
        F: FactSource<Instruments = ComponentKit>,
    {
        self.words.extend_from_slice(file.words);
        self.notes
            .extend_from_slice(<&[u8]>::from(file.notes.as_slice()));
        self.visits.push(file.completeness);
    }
}

/// Own the source and the reader's output so all spelling lookups happen after timing.
pub(crate) struct SingleVisit {
    /// Worker-bound numbered walker.
    pub(crate) walk:
        NumberedWalk<BatchWalk<ComponentKit>, ComponentKit, DictionaryFactory<ComponentKit>>,
    /// Path supplied to the walk.
    pub(crate) path: String,
    /// File bytes that token extents address.
    pub(crate) source: Vec<u8>,
    /// Tree receiving the captured event stream.
    pub(crate) tree: FileTree<ComponentKit>,
    /// File-local symbol table for resolving observed spellings.
    pub(crate) symbols: Symbols,
    /// Outputs captured by the consumer.
    pub(crate) observed: NumberedObservation,
}

impl SingleVisit {
    /// Prepare the first file with a selected worker clock.
    pub(crate) fn prepare(
        operation: OperationId,
        capture: &Capture,
        kit: &RecordingKit,
    ) -> Result<Preparation<Self, (String, Vec<String>)>, ReplayError> {
        check_operation_count(capture, operation, 1)?;
        let record = decode_capture(capture)?
            .files
            .into_iter()
            .next()
            .ok_or_else(|| ReplayError::new("missing first file"))?;
        let path = record.path.clone();
        let source = record.source.clone();
        let mut reference = str::from_utf8(capture.file("first-walk.capture")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .lines();
        let notes = reference
            .next()
            .ok_or_else(|| ReplayError::new("missing expected notes"))?
            .to_owned();
        let elements = reference.map(str::to_owned).collect::<Vec<_>>();
        if elements.is_empty() {
            return Err(ReplayError::new("missing first file elements"));
        }
        let kit = kit.at_point(operation.into());
        let walk = NumberedWalk::from_walk(
            BatchWalk {
                files: HashMap::from([(0_u32, record)]),
                fills: FillService::new(ryo_language::CatalogService, kit.clone()),
            },
            DictionaryFactory::new(kit.clone()),
            kit.clone(),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        let observed = NumberedObservation {
            words: Vec::with_capacity(elements.len()),
            notes: Vec::with_capacity(notes.len()),
            visits: Vec::with_capacity(1),
        };
        Ok(Preparation {
            prepared: SingleVisit {
                walk,
                path,
                source,
                tree: FileTreeFactory::new(kit.clone()).empty(),
                symbols: Symbols::default(),
                observed,
            },
            expected: (notes, elements),
        })
    }
}
