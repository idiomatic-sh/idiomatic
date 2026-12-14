//! Unit tests exercising every passing and failing branch of `check_parse_memory_multiplier`,
//! `check_scratch_high_water_shrink`, and `check_naming_routing`.

use super::constants::MIN_PARSE_MEMORY_SAMPLE_BYTES;
use super::errors::{
    NamingContractError, ParseMemoryError, ProjectContractError, RenderContractError,
    ScratchShrinkError,
};
use super::interface::ParseMemory as _;
use super::service::{
    ParseMemoryService, check_naming_routing, check_parse_memory_multiplier,
    check_project_wanted_gate, check_render_capability,
};
use super::types::{
    BrokenManifestProbe, HeapBytes, ParseMemoryMultiplier, ParseMemorySample, ScratchShrinkSample,
};
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::types::{ByteSlice, FixedNames, ManifestName, PrimaryFileRole, SourcePath};
use crate::connection::concepts::file_visit::interface::ParsedVisitServicePort;
use crate::connection::concepts::file_visit::types::ParsedFile;
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::manifest::types::{
    ManifestReader, PerFileSupport, ProjectRequest, Resolved, Support,
};
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary,
};
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::interface::{Fillers, NoSyntaxRenderer};
use crate::connection::types::{
    Coverage, FileCompleteness, FileRelation, FillCompleteness, ProjectUse, Recognition,
    RenderSupport, WalkRequest,
};
use crate::project::interface::{NoPerFileProject, PerFileHandle, ProjectUseCase};
use crate::project::service::absent;
use crate::walk::constants::NO_CONFIGURATION;
use crate::walk::interface::{WalkProviderServicePort, WalkUseCase};
use crate::{FileTreeFactory, FileTrees as _};
use instrumentation::Off;
use ryo_operators::TextCarriage;
use ryo_relations::{
    catalog::types::{Expansions, OptionalCapability, Relation},
    cells::types::FileId,
    terms::types::{AbsenceCause, UnknownName},
};
use ryo_table::{Count, NameText, Offset};
use ryo_tree::{FileTreeWriter, KindBits, NO_FIELD, TreeWrite as _, tree_write};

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

impl<I: instrumentation::Instruments> Fillers for FakeWalk<I> {
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.instruments
    }
    type File<'f> = FakeFile;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(crate::no_fillers);

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: file.syntax,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        file.fills
    }

    fn named<Sink>() -> crate::NamedFills<Self, Sink>
    where
        Sink: crate::TableFill + ?Sized,
    {
        crate::NamedFills::Unsupported
    }

    fn notes() -> crate::FileNotes<Self> {
        crate::FileNotes::Absent
    }

    fn spells(&self, _: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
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

impl<I: instrumentation::Instruments> WalkProviderServicePort for FakeWalk<I> {
    type UseCase<'a, 'tree: 'a, V: ParsedVisitServicePort<Self> + 'a> = WalkUseCaseImpl<(
        &'a Self,
        &'a mut FileTreeWriter<'tree, Self::Instruments>,
        &'a mut Self::Scratch,
        &'a mut V,
    )>;

    type Scratch = ();
    const KIND_COUNT: Count = ryo_table::table::service::count_from_le_bytes(1_usize.to_le_bytes());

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
        if std::path::Path::new(<&str>::from(path))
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

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<I: instrumentation::Instruments, V: ParsedVisitServicePort<FakeWalk<I>>> WalkUseCase
    for WalkUseCaseImpl<(&FakeWalk<I>, &mut FileTreeWriter<'_, I>, &mut (), &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, (), visit) = &mut self.0;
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
            tree.enter_node(KindBits::from(0_u16), NO_FIELD, Offset::from(0_u32));
            if <&str>::from(request.path) == "diverge.fake" && request.file == FileId::from(1_u32) {
                tree.enter_node(KindBits::from(0_u16), NO_FIELD, Offset::from(0_u32));
                tree.leave_node(Offset::from(end));
            }
            tree.leave_node(Offset::from(end));
        }
        let finished_tree = tree_write::service::finished(tree);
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
            ) -> Support<ManifestReader<::ryo_relations::catalog::types::$variant, Self::Derived, Worker>> where Worker: instrumentation::Instruments {
                absent(AbsenceCause::NoSuchConstruct)
            }
        )*
    };
}

impl ProjectUseCase for NoProject {
    type Derived = ();
    type PerFile = NoPerFileProject;

    fn receipt<'a>(
        &'a self,
        observed: &'a crate::ObservedEntries,
    ) -> &'a [crate::EntryObservation] {
        observed.as_slice()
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

    fn entry_source(&self) -> crate::ProjectEntrySource<'_, Self> {
        crate::ProjectEntrySource::Absent
    }

    fn resolve(&self, _: &ProjectRequest<'_>) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved::default())
    }

    ryo_relations::each_relation!(absent_manifests);
}

/// Links `walk` into a `LanguageConnection` for testing.
fn link_fake<I>(walk: FakeWalk<I>) -> LanguageConnection<I>
where
    I: instrumentation::Instruments,
{
    let instruments = walk.instruments.clone();
    crate::link!(
        "fake",
        walk: move || walk.clone(),
        project: NoProject,
        dictionaries: crate::DictionaryFactory::new(instruments.clone()),
        instruments: instruments,
        register: &mut crate::OrdinaryRegistration(crate::SymbolTableService),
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
    let tiny = vec![b'a'; 128_usize];
    let err = check_parse_memory_multiplier(
        &linked,
        FileTreeFactory::new(Off).empty(),
        ParseMemorySample {
            path: SourcePath::from("tiny.fake"),
            source: ByteSlice::from(tiny.as_slice()),
            max_multiplier: ParseMemoryMultiplier::from(25_u32),
        },
        || HeapBytes::from(0_usize),
    )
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
    let kit = crate::walk::service_test::WalkLeafLog::default();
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
        let report = ParseMemoryService::new(FileTreeFactory::new(kit.clone()), &kit)
            .check_multiplier(
                &linked,
                ParseMemorySample {
                    path: SourcePath::from("ok.fake"),
                    source: ByteSlice::from(buf.as_slice()),
                    max_multiplier: ParseMemoryMultiplier::from(3_u32),
                },
                || HeapBytes::from(probes.next().expect("at most two readings")),
            )
            .expect("the larger reading equals the ceiling");
        assert_eq!(probes.next(), None);
        assert_eq!(report.peak_heap_bytes, HeapBytes::from(450_000_usize));
        assert_eq!(report.budget_bytes(), report.peak_heap_bytes);
    }
    let point = instrumentation::PointName::from(
        "ryo_language::walk::concepts::parse_memory::service::ParseMemoryService.check_multiplier",
    );
    assert_eq!(
        *kit.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        [point, point]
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
    let report = check_parse_memory_multiplier(
        &linked,
        FileTreeFactory::new(Off).empty(),
        ParseMemorySample {
            path: SourcePath::from("ok.fake"),
            source: ByteSlice::from(buf.as_slice()),
            max_multiplier: ParseMemoryMultiplier::from(25_u32),
        },
        || HeapBytes::from(3_000_000_usize),
    )
    .expect("15x peak heap must pass 25x ceiling");
    assert_eq!(report.source_bytes, Count::from(200_000_usize));
    assert_eq!(report.peak_heap_bytes, HeapBytes::from(3_000_000_usize));
    assert_eq!(report.element_count, Count::from(1_usize));
    assert_eq!(report.multiplier_hundredths(), Count::from(1500_usize));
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
    let err = check_parse_memory_multiplier(
        &linked,
        FileTreeFactory::new(Off).empty(),
        ParseMemorySample {
            path: SourcePath::from("bloated.fake"),
            source: ByteSlice::from(buf.as_slice()),
            max_multiplier: ParseMemoryMultiplier::from(25_u32),
        },
        || HeapBytes::from(5_000_001_usize),
    )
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

    let walk_err = check_parse_memory_multiplier(
        &link_fake(FakeWalk {
            instruments: Off,
            syntax: SyntaxCompleteness::Complete,
            fills: FillCompleteness::Complete,
            emit_element: true,
            fail_walk: true,
        }),
        FileTreeFactory::new(Off).empty(),
        sample,
        || HeapBytes::from(100_usize),
    )
    .expect_err("walk failure must propagate");
    assert!(matches!(walk_err, ParseMemoryError::WalkFailed(_)));

    let syntax_err = check_parse_memory_multiplier(
        &link_fake(FakeWalk {
            instruments: Off,
            syntax: SyntaxCompleteness::Incomplete,
            fills: FillCompleteness::Complete,
            emit_element: true,
            fail_walk: false,
        }),
        FileTreeFactory::new(Off).empty(),
        sample,
        || HeapBytes::from(100_usize),
    )
    .expect_err("incomplete syntax must fail");
    assert_eq!(
        syntax_err,
        ParseMemoryError::IncompleteSyntax(SyntaxCompleteness::Incomplete)
    );

    let fills_err = check_parse_memory_multiplier(
        &link_fake(FakeWalk {
            instruments: Off,
            syntax: SyntaxCompleteness::Complete,
            fills: FillCompleteness::Incomplete,
            emit_element: true,
            fail_walk: false,
        }),
        FileTreeFactory::new(Off).empty(),
        sample,
        || HeapBytes::from(100_usize),
    )
    .expect_err("incomplete fills must fail");
    assert_eq!(
        fills_err,
        ParseMemoryError::IncompleteFills(FillCompleteness::Incomplete)
    );

    let empty_err = check_parse_memory_multiplier(
        &link_fake(FakeWalk {
            instruments: Off,
            syntax: SyntaxCompleteness::Complete,
            fills: FillCompleteness::Complete,
            emit_element: false,
            fail_walk: false,
        }),
        FileTreeFactory::new(Off).empty(),
        sample,
        || HeapBytes::from(100_usize),
    )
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

    let report = ParseMemoryService::new(FileTreeFactory::new(Off), &Off)
        .check_scratch_high_water_shrink(&linked, full_sample, || HeapBytes::from(1024_usize))
        .expect("bounded retained heap passes");
    assert_eq!(
        report.large_source_bytes,
        Count::from(MIN_PARSE_MEMORY_SAMPLE_BYTES)
    );
    assert_eq!(report.large_elements, Count::from(1_usize));
    assert_eq!(report.retained_after_large, HeapBytes::from(0_usize));

    let mut samples = [1_000_usize, 200_000_usize, 180_000_usize].into_iter();
    let mut sample_calls = 0_usize;
    let exceeded = ParseMemoryService::new(FileTreeFactory::new(Off), &Off)
        .check_scratch_high_water_shrink(&linked, full_sample, || {
            sample_calls += 1_usize;
            HeapBytes::from(samples.next().expect("exactly three heap samples"))
        })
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

    let too_small = ParseMemoryService::new(FileTreeFactory::new(Off), &Off)
        .check_scratch_high_water_shrink(&linked, shrink_sample(&tiny[..], &tiny[..]), || {
            HeapBytes::from(0_usize)
        })
        .expect_err("small sample must fail");
    assert!(matches!(
        too_small,
        ScratchShrinkError::SampleTooSmall { .. }
    ));

    let empty_tiny = ParseMemoryService::new(FileTreeFactory::new(Off), &Off)
        .check_scratch_high_water_shrink(&linked, shrink_sample(large.as_slice(), &b""[..]), || {
            HeapBytes::from(0_usize)
        })
        .expect_err("empty tiny sample must fail");
    assert_eq!(empty_tiny, ScratchShrinkError::EmptyTinySample);

    let failing_linked = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: true,
    });
    let walk_failed = ParseMemoryService::new(FileTreeFactory::new(Off), &Off)
        .check_scratch_high_water_shrink(&failing_linked, full_sample, || HeapBytes::from(0_usize))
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
    let empty_tree = ParseMemoryService::new(FileTreeFactory::new(Off), &Off)
        .check_scratch_high_water_shrink(&empty_linked, full_sample, || HeapBytes::from(0_usize))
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
    let check = |conn: &LanguageConnection<Off>, good: &str, bad: &str| {
        check_naming_routing(
            conn,
            FileTreeFactory::new(Off).empty(),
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
        super::service::require_refusal(None),
        Err(NamingContractError::DetectedUnrecognizedNotRefused),
    );
    assert_eq!(
        super::service::require_refusal(Some(WalkError::WorkerMismatch)),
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
    check_project_wanted_gate(
        &linked,
        BrokenManifestProbe::Broken {
            path: SourcePath::from("bad.toml"),
            text: ByteSlice::from(&b"{{{"[..]),
        },
        PerFileSupport::Unsupported,
    )
    .expect("project wanted gate passes on unsupported per-file adapter");
    assert!(matches!(
        check_project_wanted_gate(
            &linked,
            BrokenManifestProbe::None,
            PerFileSupport::Supported,
        ),
        Err(ProjectContractError::PerFileSupportMismatch { .. })
    ));

    check_render_capability(
        &linked,
        FileTreeFactory::new(Off).empty(),
        SourcePath::from("ok.fake"),
        ByteSlice::from(&b"hello"[..]),
        RenderSupport::Unsupported,
    )
    .expect("render capability passes for non-rendering adapter");
    assert!(matches!(
        check_render_capability(
            &linked,
            FileTreeFactory::new(Off).empty(),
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
        check_render_capability(
            &failing_walk,
            FileTreeFactory::new(Off).empty(),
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
