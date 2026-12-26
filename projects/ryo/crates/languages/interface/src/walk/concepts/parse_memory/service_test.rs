//! Unit tests exercising every passing and failing branch of `check_parse_memory_multiplier`,
//! `check_scratch_high_water_shrink`, and `check_naming_routing`.
use super::constants::MIN_PARSE_MEMORY_SAMPLE_BYTES;
use super::errors::{
    NamingContractError, ParseMemoryError, ProjectContractError, RenderContractError,
    ScratchShrinkError,
};
use super::factory;
use super::interface::ParseMemoryServicePort;
use super::service;
use super::types::{
    BrokenManifestProbe, HeapBytes, HeapReading, ParseMemoryMultiplier, ParseMemorySample,
    ScratchShrinkSample,
};
use crate::author::types::SyntaxCompleteness;
use crate::author::types::{ByteSlice, FixedNames, ManifestName, PrimaryFileRole, SourcePath};
use crate::author::types::{EntryObservation, ObservedEntries};
use crate::author::types_test::author_fixture;
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::fillers::interface::{FileNotes, NamedFills};
use crate::connection::concepts::fillers::types::NoSyntaxRenderer;
use crate::connection::concepts::manifest::interface::{ManifestReader, ManifestServicePort};
use crate::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Resolved, Support,
};
use crate::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use crate::connection::concepts::parsed_file_visit::types::ParsedFile;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::types::LanguageConnection;
use crate::connection::types::{
    Coverage, FileCompleteness, FileRelation, FillCompleteness, ProjectUse, Recognition,
    RenderSupport, WalkRequest,
};
use crate::project::concepts::linked::interface::LinkedServicePort;
use crate::project::concepts::project_entry::interface::ProjectEntrySource;
use crate::project::concepts::provider::interface::{
    PerFileHandle, ProviderServicePort as ProjectUseCase,
};
use crate::project::concepts::provider::types::NoPerFileReader;
use crate::walk::concepts::walk_provider::types::EmptyScratchReader;

use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use crate::walk::concepts::walk_provider::interface::WalkServicePort;
use crate::walk::constants::NO_CONFIGURATION;
use crate::walk::service_test::WalkLeafLog;
use instrumentation::{Instruments, Off, PointName};
use ryo_relations::rows::types::TextCarriage;
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_table::table::types::{Count, NameText, Offset};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::FieldCode;
use ryo_tree::tree_read::types::KindBits;
use std::path::Path;

/// Configurable stub walk for exercising every contract branch in `check_parse_memory_multiplier`.
#[derive(Clone, Copy)]
struct FakeWalk<I> {
    instruments: I,
    /// Syntax completeness reported to the consumer.
    syntax: SyntaxCompleteness,
    /// Fill completeness reported to the consumer.
    fills: FillCompleteness,
    /// Whether to emit a syntax tree root element.
    emit_element: bool,
    /// Whether to return `Err(WalkError::Library)` before visiting.
    fail_walk: bool,
}

/// Per-file state carrying the configured completeness flags.
struct FakeFile {
    /// Syntax completeness to return.
    syntax: SyntaxCompleteness,
    /// Fill completeness to return.
    fills: FillCompleteness,
}

impl<I: Instruments> Fillers for FakeWalk<I> {
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.instruments
    }
    type File<'f> = FakeFile;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(crate::no_fillers);

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: file.syntax,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness {
        file.fills
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::Absent
    }

    fn spells(&self, _: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 0_usize.into(),
            kinds: WalkKinds(vec![NameText::from("root")]),
            fields: FieldNames(vec![NameText::from("")]),
            fixed: FixedNames(Vec::new()),
        }
    }
}

/// Scoped fixture binding for one provider, writer, scratch buffer and visitor.
pub(crate) struct WalkUseCaseImpl<T>(
    /// Dependencies borrowed for this operation.
    T,
);

impl<T> From<T> for WalkUseCaseImpl<T> {
    fn from(parts: T) -> Self {
        Self(parts)
    }
}

impl<I: Instruments> WalkProviderServicePort for FakeWalk<I> {
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    const KIND_COUNT: Count = Count(1_usize);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        NO_CONFIGURATION
    }

    fn includes_expansions(&self, _: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if Path::new(<&str>::from(path))
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("fake"))
        {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<Tree: TreeRead, I: Instruments, V: ParsedVisitServicePort<FakeWalk<I>>> WalkServicePort
    for WalkUseCaseImpl<(&FakeWalk<I>, &mut Tree, &mut EmptyScratchReader, &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, _, visit) = &mut self.0;
        if provider.fail_walk {
            return Err(WalkError::Library);
        }
        if <&str>::from(request.path) == "fail_named_only.fake"
            && request.file == FileId::from(1_u32)
        {
            return Err(WalkError::Library);
        }
        if <&str>::from(request.path) == "fail_unrecognized.unknown" {
            return Err(WalkError::Library);
        }
        if provider.emit_element {
            let end = u32::try_from(<&[u8]>::from(request.source).len()).unwrap_or(u32::MAX);
            tree.enter_node(
                KindBits::from(0_u16),
                FieldCode::NO_FIELD,
                Offset::from(0_u32),
            );
            if <&str>::from(request.path) == "diverge.fake" && request.file == FileId::from(1_u32) {
                tree.enter_node(
                    KindBits::from(0_u16),
                    FieldCode::NO_FIELD,
                    Offset::from(0_u32),
                );
                tree.leave_node(Offset::from(end));
            }
            tree.leave_node(Offset::from(end));
        }
        let finished_tree = tree.finished().as_ref();
        let mut state = FakeFile {
            syntax: provider.syntax,
            fills: provider.fills,
        };
        visit.visit(ParsedFile {
            tree: finished_tree,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// Minimal no-manifest `ProjectUseCase` stub for linking `FakeWalk`.
struct NoProject;

/// Generates absent manifest reader methods for `NoProject`.
macro_rules! absent_manifests {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        $(
            fn $module<Worker>(
                &self,
            ) -> Support<ManifestReader<::ryo_relations::catalog::schema::$variant, Self::Derived, Worker>> where Worker: ManifestServicePort {
                Support::from(AbsenceCause::NoSuchConstruct)
            }
        )*
    };
}

impl ProjectUseCase for NoProject {
    type Derived = ();
    type PerFile = NoPerFileReader;

    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        observed.as_ref()
    }

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn entry_source(&self) -> ProjectEntrySource<'_, Self> {
        ProjectEntrySource::Absent
    }

    fn resolve(&self, _: &ProjectRequest<'_>) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved::default())
    }

    ryo_relations::each_relation!(absent_manifests);
}

/// Links `walk` into a `LanguageConnection` for testing.
fn link_fake<I>(
    walk: FakeWalk<I>,
) -> LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>
where
    I: Instruments,
{
    let instruments = walk.instruments.clone();
    crate::link!(
        "fake",
        walk: move || walk.clone(),
        project: NoProject,
        dictionaries: crate::author::types_test::fixture_symbols::new(instruments.clone()),
        cells:ryo_relations::cells::factory::new(instruments.clone()),catalog:crate::author::types_test::fixture_terms::catalog(instruments.clone()),description:ryo_relations::description::factory::new(instruments.clone()),instruments: instruments.clone(),
        register: &mut crate::walk::concepts::registrar::factory::new(crate::author::concepts::token_words::factory::new(author_fixture::table(),instruments.clone()),crate::author::types_test::fixture_trees::new(instruments.clone()),instruments.clone()),
    )
    .expect("fake walk must link cleanly")
}

#[test]
fn rejects_samples_smaller_than_minimum_size() {
    let linked = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: false,
    });
    check(&mut factory::new(Off, &linked, |_| {
        HeapBytes::from(0_usize)
    }));
}
fn check(service: &mut impl ParseMemoryServicePort) {
    let tiny = vec![b'a'; 128_usize];
    let err = service
        .check_multiplier(ParseMemorySample {
            path: SourcePath::from("tiny.fake"),
            source: ByteSlice::from(tiny.as_slice()),
            max_multiplier: ParseMemoryMultiplier::from(25_u32),
        })
        .expect_err("tiny sample must be rejected");
    assert_eq!(
        err,
        ParseMemoryError::SampleTooSmall {
            source_bytes: Count::from(128_usize),
            min_bytes: Count::from(MIN_PARSE_MEMORY_SAMPLE_BYTES),
        }
    );
}

#[test]
fn worker_checks_the_larger_probe_at_the_inclusive_ceiling() {
    let kit = WalkLeafLog::default();
    let linked = link_fake(FakeWalk {
        instruments: kit.clone(),
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: false,
    });
    let buf = vec![b'x'; 150_000_usize];
    for peaks in [
        [450_000_usize, 334_000_usize],
        [334_000_usize, 450_000_usize],
    ] {
        let mut probes = peaks.into_iter();
        let report = factory::new(kit.clone(), &linked, |reading| {
            assert_eq!(reading, HeapReading::Peak);
            HeapBytes::from(probes.next().expect("at most two readings"))
        })
        .check_multiplier(ParseMemorySample {
            path: SourcePath::from("ok.fake"),
            source: ByteSlice::from(buf.as_slice()),
            max_multiplier: ParseMemoryMultiplier::from(3_u32),
        })
        .expect("the larger reading equals the ceiling");
        assert_eq!(probes.next(), None);
        assert_eq!(report.peak_heap_bytes, HeapBytes::from(450_000_usize));
        assert_eq!(HeapBytes::from(&report), report.peak_heap_bytes);
    }
    let point = PointName::from(
        "ryo_language::walk::concepts::parse_memory::service::ParseMemoryService.check_multiplier",
    );
    assert_eq!(
        *kit.0
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        [
            PointName::from(
                "ryo_language::walk::concepts::registrar::service::RegistrarService.symbol_table"
            ),
            point,
            point
        ]
    );
}

#[test]
fn passes_when_peak_heap_is_within_multiplier_ceiling() {
    let linked = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: false,
    });
    let buf = vec![b'x'; 200_000_usize];
    let report = factory::new(Off, &linked, |_| HeapBytes::from(3_000_000_usize))
        .check_multiplier(ParseMemorySample {
            path: SourcePath::from("ok.fake"),
            source: ByteSlice::from(buf.as_slice()),
            max_multiplier: ParseMemoryMultiplier::from(25_u32),
        })
        .expect("15x peak heap must pass 25x ceiling");
    assert_eq!(report.source_bytes, Count::from(200_000_usize));
    assert_eq!(report.peak_heap_bytes, HeapBytes::from(3_000_000_usize));
    assert_eq!(report.element_count, Count::from(1_usize));
    assert_eq!(Count::from(&report), Count::from(1500_usize));
}

#[test]
fn refuses_when_peak_heap_exceeds_multiplier_ceiling() {
    let linked = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: false,
    });
    let buf = vec![b'x'; 200_000_usize];
    let err = factory::new(Off, &linked, |_| HeapBytes::from(5_000_001_usize))
        .check_multiplier(ParseMemorySample {
            path: SourcePath::from("bloated.fake"),
            source: ByteSlice::from(buf.as_slice()),
            max_multiplier: ParseMemoryMultiplier::from(25_u32),
        })
        .expect_err("peak above 25x ceiling must fail");
    assert_eq!(
        err,
        ParseMemoryError::MultiplierExceeded {
            source_bytes: Count::from(200_000_usize),
            peak_heap_bytes: HeapBytes::from(5_000_001_usize),
            max_multiplier: ParseMemoryMultiplier::from(25_u32),
            budget_bytes: HeapBytes::from(5_000_000_usize),
        }
    );
}

#[test]
fn rejects_walk_failure_incomplete_syntax_incomplete_fills_and_empty_tree() {
    let buf = vec![b'x'; MIN_PARSE_MEMORY_SAMPLE_BYTES];
    let sample = ParseMemorySample {
        path: SourcePath::from("case.fake"),
        source: ByteSlice::from(buf.as_slice()),
        max_multiplier: ParseMemoryMultiplier::from(25_u32),
    };

    let walk_err = factory::new(
        Off,
        &link_fake(FakeWalk {
            instruments: Off,
            syntax: SyntaxCompleteness::Complete,
            fills: FillCompleteness::Complete,
            emit_element: true,
            fail_walk: true,
        }),
        |_| HeapBytes::from(100_usize),
    )
    .check_multiplier(sample)
    .expect_err("walk failure must propagate");
    assert!(matches!(walk_err, ParseMemoryError::WalkFailed(_)));

    let syntax_err = factory::new(
        Off,
        &link_fake(FakeWalk {
            instruments: Off,
            syntax: SyntaxCompleteness::Incomplete,
            fills: FillCompleteness::Complete,
            emit_element: true,
            fail_walk: false,
        }),
        |_| HeapBytes::from(100_usize),
    )
    .check_multiplier(sample)
    .expect_err("incomplete syntax must fail");
    assert_eq!(
        syntax_err,
        ParseMemoryError::IncompleteSyntax(SyntaxCompleteness::Incomplete)
    );

    let fills_err = factory::new(
        Off,
        &link_fake(FakeWalk {
            instruments: Off,
            syntax: SyntaxCompleteness::Complete,
            fills: FillCompleteness::Incomplete,
            emit_element: true,
            fail_walk: false,
        }),
        |_| HeapBytes::from(100_usize),
    )
    .check_multiplier(sample)
    .expect_err("incomplete fills must fail");
    assert_eq!(
        fills_err,
        ParseMemoryError::IncompleteFills(FillCompleteness::Incomplete)
    );

    let empty_err = factory::new(
        Off,
        &link_fake(FakeWalk {
            instruments: Off,
            syntax: SyntaxCompleteness::Complete,
            fills: FillCompleteness::Complete,
            emit_element: false,
            fail_walk: false,
        }),
        |_| HeapBytes::from(100_usize),
    )
    .check_multiplier(sample)
    .expect_err("empty tree must fail");
    assert_eq!(empty_err, ParseMemoryError::EmptyTree);
}

fn shrink_sample<'a>(large: &'a [u8], tiny: &'a [u8]) -> ScratchShrinkSample<'a> {
    ScratchShrinkSample {
        path: SourcePath::from("ok.fake"),
        large_source: ByteSlice::from(large),
        tiny_source: ByteSlice::from(tiny),
        max_retained_bytes: HeapBytes::from(65_536_usize),
    }
}

#[test]
fn scratch_shrink_contract_checks_passing_and_failing_cases() {
    let linked = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: false,
    });
    let large = vec![b'x'; MIN_PARSE_MEMORY_SAMPLE_BYTES];
    let tiny = b"x";
    let full_sample = shrink_sample(large.as_slice(), &tiny[..]);

    let report = factory::new(Off, &linked, |_| HeapBytes::from(1024_usize))
        .check_scratch_high_water_shrink(full_sample)
        .expect("bounded retained heap passes");
    assert_eq!(
        report.large_source_bytes,
        Count::from(MIN_PARSE_MEMORY_SAMPLE_BYTES)
    );
    assert_eq!(report.large_elements, Count::from(1_usize));
    assert_eq!(report.retained_after_large, HeapBytes::from(0_usize));

    let mut samples = [1_000_usize, 200_000_usize, 180_000_usize].into_iter();
    let mut sample_calls = 0_usize;
    let exceeded = factory::new(Off, &linked, |reading| {
        assert_eq!(reading, HeapReading::Live);
        sample_calls += 1_usize;
        HeapBytes::from(samples.next().expect("exactly three heap samples"))
    })
    .check_scratch_high_water_shrink(full_sample)
    .expect_err("excess retained heap fails");
    assert_eq!(sample_calls, 3_usize);
    assert_eq!(
        exceeded,
        ScratchShrinkError::RetainedExceeded {
            large_source_bytes: Count::from(MIN_PARSE_MEMORY_SAMPLE_BYTES),
            retained_after_large: HeapBytes::from(199_000_usize),
            retained_after_tiny: HeapBytes::from(179_000_usize),
            max_retained_bytes: HeapBytes::from(65_536_usize),
            retained_bytes: HeapBytes::from(199_000_usize),
        }
    );

    let too_small = factory::new(Off, &linked, |_| HeapBytes::from(0_usize))
        .check_scratch_high_water_shrink(shrink_sample(&tiny[..], &tiny[..]))
        .expect_err("small sample must fail");
    assert!(matches!(
        too_small,
        ScratchShrinkError::SampleTooSmall { .. }
    ));

    let empty_tiny = factory::new(Off, &linked, |_| HeapBytes::from(0_usize))
        .check_scratch_high_water_shrink(shrink_sample(large.as_slice(), &b""[..]))
        .expect_err("empty tiny sample must fail");
    assert_eq!(empty_tiny, ScratchShrinkError::EmptyTinySample);

    let failing_linked = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: true,
    });
    let walk_failed = factory::new(Off, &failing_linked, |_| HeapBytes::from(0_usize))
        .check_scratch_high_water_shrink(full_sample)
        .expect_err("walk error must propagate");
    assert_eq!(
        walk_failed,
        ScratchShrinkError::WalkFailed(WalkError::Library)
    );

    let empty_linked = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: false,
        fail_walk: false,
    });
    let empty_tree = factory::new(Off, &empty_linked, |_| HeapBytes::from(0_usize))
        .check_scratch_high_water_shrink(full_sample)
        .expect_err("empty tree must fail");
    assert_eq!(empty_tree, ScratchShrinkError::EmptyTree);
}

#[test]
fn naming_routing_contract_checks_passing_and_failing_cases() {
    let linked = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: false,
    });
    let tiny = ByteSlice::from(&b"x"[..]);
    let check = |conn, good: &str, bad: &str| {
        factory::new(Off, conn, |_| HeapBytes::from(0_usize)).check_naming_routing(
            SourcePath::from(good),
            SourcePath::from(bad),
            tiny,
        )
    };

    check(&linked, "ok.fake", "other.unknown").expect("naming routing passes for valid adapter");
    assert_eq!(
        check(&linked, "other.unknown", "other2.unknown").expect_err("declined must fail"),
        NamingContractError::RecognizedPathDeclined
    );
    assert_eq!(
        check(&linked, "ok.fake", "also.fake").expect_err("accepted unrecognized must fail"),
        NamingContractError::UnrecognizedPathAccepted
    );

    let failing_linked = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: true,
    });
    assert_eq!(
        check(&failing_linked, "ok.fake", "other.unknown").expect_err("failing detected must fail"),
        NamingContractError::DetectedRecognizedFailed(WalkError::Library)
    );

    let empty_linked = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: false,
        fail_walk: false,
    });
    assert_eq!(
        check(&empty_linked, "ok.fake", "other.unknown").expect_err("empty tree must fail"),
        NamingContractError::EmptyTree
    );

    assert_eq!(
        check(&linked, "fail_named_only.fake", "other.unknown")
            .expect_err("Named failure on recognized path must fail"),
        NamingContractError::NamedRecognizedFailed(WalkError::Library)
    );
    assert_eq!(
        check(&linked, "diverge.fake", "other.unknown")
            .expect_err("Detected vs Named element divergence must fail"),
        NamingContractError::DetectedVsNamedDiverged {
            detected_elements: Count::from(1_usize),
            named_elements: Count::from(2_usize),
        }
    );
    assert_eq!(
        check(&linked, "ok.fake", "fail_unrecognized.unknown")
            .expect_err("Named failure on unrecognized path must fail"),
        NamingContractError::NamedUnrecognizedFailed(WalkError::Library)
    );
    assert_eq!(
        service::refusal(Ok(())),
        Err(NamingContractError::DetectedUnrecognizedNotRefused),
    );
    assert_eq!(
        service::refusal(Err(WalkError::WorkerMismatch)),
        Err(NamingContractError::DetectedUnrecognizedFailed(
            WalkError::WorkerMismatch
        )),
    );
}

#[test]
fn project_wanted_gate_and_render_capability_contracts_check_passing_and_failing_cases() {
    let linked = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: false,
    });
    factory::new(Off, &linked, |_| HeapBytes::from(0_usize))
        .check_project_wanted_gate(
            BrokenManifestProbe::Broken {
                path: SourcePath::from("bad.toml"),
                text: ByteSlice::from(&b"{{{"[..]),
            },
            PerFileSupport::Unsupported,
        )
        .expect("project wanted gate passes on unsupported per-file adapter");
    assert!(matches!(
        factory::new(Off, &linked, |_| HeapBytes::from(0_usize))
            .check_project_wanted_gate(BrokenManifestProbe::None, PerFileSupport::Supported,),
        Err(ProjectContractError::PerFileSupportMismatch { .. })
    ));

    factory::new(Off, &linked, |_| HeapBytes::from(0_usize))
        .check_render_capability(
            SourcePath::from("ok.fake"),
            ByteSlice::from(&b"hello"[..]),
            RenderSupport::Unsupported,
        )
        .expect("render capability passes for non-rendering adapter");
    assert!(matches!(
        factory::new(Off, &linked, |_| HeapBytes::from(0_usize)).check_render_capability(
            SourcePath::from("ok.fake"),
            ByteSlice::from(&b"hello"[..]),
            RenderSupport::Supported,
        ),
        Err(RenderContractError::RenderSupportMismatch { .. })
    ));

    let failing_walk = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: true,
    });
    assert!(matches!(
        factory::new(Off, &failing_walk, |_| HeapBytes::from(0_usize)).check_render_capability(
            SourcePath::from("ok.fake"),
            ByteSlice::from(&b"hello"[..]),
            RenderSupport::Unsupported,
        ),
        Err(RenderContractError::WalkFailed(WalkError::Library))
    ));

    // Match every remaining contract error variant and confirm Display formatting.
    let project_errors = [
        ProjectContractError::UnsupportedFileRowsDidNotRefuse,
        ProjectContractError::UnrelatedProjectFailed(ProjectError::Unsupported),
        ProjectContractError::UnrelatedProjectParsedManifest {
            refused_count: Count::from(1_usize),
        },
        ProjectContractError::UnrelatedProjectEmittedOutput,
    ];
    for err in project_errors {
        assert_ne!(err.to_string(), "");
        assert!(matches!(
            err,
            ProjectContractError::UnsupportedFileRowsDidNotRefuse
                | ProjectContractError::UnrelatedProjectFailed(_)
                | ProjectContractError::UnrelatedProjectParsedManifest { .. }
                | ProjectContractError::UnrelatedProjectEmittedOutput
        ));
    }

    let render_errors = [
        RenderContractError::NonCanonicalUnsupportedOutcome,
        RenderContractError::RenderProbeFailed(WalkError::Library),
        RenderContractError::NoVisit,
    ];
    for err in render_errors {
        assert_ne!(err.to_string(), "");
        assert!(matches!(
            err,
            RenderContractError::NonCanonicalUnsupportedOutcome
                | RenderContractError::RenderProbeFailed(_)
                | RenderContractError::NoVisit
        ));
    }
}
