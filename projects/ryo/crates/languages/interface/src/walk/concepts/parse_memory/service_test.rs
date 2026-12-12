//! Unit tests exercising every passing and failing branch of `check_parse_memory_multiplier`.

use super::constants::MIN_PARSE_MEMORY_SAMPLE_BYTES;
use super::errors::ParseMemoryError;
use super::service::check_parse_memory_multiplier;
use super::types::{HeapBytes, ParseMemoryMultiplier, ParseMemorySample};
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::types::{
    ByteSlice, Bytes, FixedNames, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries,
    SourcePath,
};
use crate::connection::concepts::file_visit::interface::FileVisit;
use crate::connection::concepts::file_visit::types::FileFacts;
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::manifest::types::{
    ManifestReader, ProjectRequest, Resolved, Support,
};
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary,
};
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::interface::{Connection as _, Fillers};
use crate::connection::service::ConnectionService;
use crate::connection::types::{
    Coverage, FileCompleteness, FileRelation, FileRows, FillCompleteness, LanguageNaming,
    NamedRequest, ProjectUse, Recognition, WalkRequest,
};
use crate::project::interface::ProjectUseCase;
use crate::project::service::absent;
use crate::walk::constants::NO_CONFIGURATION;
use crate::walk::interface::WalkUseCase;
use instrumentation::Off;
use ryo_operators::{RenderOutcome, RenderRequest, TextCarriage};
use ryo_relations::{
    AbsenceCause, Expansions, FileId, OptionalCapability, Relation, RowWriter, UnknownName,
};
use ryo_symbols::Dictionary;
use ryo_table::{Count, NameText, Offset, TableFill};
use ryo_tree::{FileTree, FileTreeWriter, KindBits, NO_FIELD, TreeWrite as _, tree_write};

/// Configurable stub walk for exercising every contract branch in `check_parse_memory_multiplier`.
#[derive(Clone, Copy)]
struct FakeWalk {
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

impl Fillers for FakeWalk {
    type File<'f> = FakeFile;
    ryo_relations::each_relation!(crate::no_fillers);

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: file.syntax,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(_: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        file.fills
    }

    fn named(
        _: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }

    fn notes(_: &mut Self::File<'_>, _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}

    fn render(
        _: &mut Self::File<'_>,
        _: RenderRequest<'_>,
        _: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }

    fn spells(_: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary() -> WalkVocabulary {
        WalkVocabulary {
            kinds: WalkKinds(vec![NameText::from("root")]),
            fields: FieldNames(vec![NameText::from("")]),
            fixed: FixedNames(Vec::new()),
        }
    }
}

impl WalkUseCase for FakeWalk {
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

    fn recognizes(&self, _: SourcePath<'_>, _: LanguageNaming) -> Recognition {
        Recognition::Reads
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

    fn walk(
        &self,
        request: WalkRequest<'_>,
        tree: &mut FileTreeWriter<'_>,
        _scratch: &mut Self::Scratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        assert_eq!(
            request.notes,
            crate::NoteRequest::Unwanted,
            "parse-memory contract must request Unwanted notes"
        );
        assert_eq!(
            request.fields,
            crate::FieldRequest::Unwanted,
            "parse-memory contract must request Unwanted fields"
        );
        if self.fail_walk {
            return Err(WalkError::Library);
        }
        if self.emit_element {
            let end = u32::try_from(<&[u8]>::from(request.source).len()).unwrap_or(u32::MAX);
            tree.enter_node(KindBits::from(0_u16), NO_FIELD, Offset::from(0_u32));
            tree.leave_node(Offset::from(end));
        }
        let finished_tree = tree_write::service::finished(tree);
        let mut state = FakeFile {
            syntax: self.syntax,
            fills: self.fills,
        };
        let mut facts = ConnectionService.file_source::<Self, Off>(&mut state, &Off);
        visit.visit(FileFacts {
            tree: finished_tree,
            source: request.source,
            path: request.path,
            file: request.file,
            facts: &mut facts,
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
            fn $module(
                &self,
            ) -> Support<ManifestReader<::ryo_relations::$module::$variant, Self::Derived>> {
                absent(AbsenceCause::NoSuchConstruct)
            }
        )*
    };
}

impl ProjectUseCase for NoProject {
    type Derived = ();

    fn file_entries(&self, _: &ProjectRequest, _: FileId, _: &Bytes, _: &mut ProjectEntries) {}

    fn file_rows(
        &self,
        _: &ProjectRequest,
        _: FileId,
        _: &Bytes,
        _: &ObservedEntries,
        _: &mut crate::author::concepts::symbol_table::types::Symbols,
        _: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }

    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project_entries(&self, _: &ProjectRequest, _: &mut ProjectEntries) {}

    fn resolve(&self, _: &ProjectRequest) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved::default())
    }

    ryo_relations::each_relation!(absent_manifests);
}

/// Links `walk` into a `LanguageConnection` for testing.
fn link_fake(walk: FakeWalk) -> LanguageConnection {
    crate::link!(
        "fake",
        walk: walk,
        project: NoProject,
        instruments: Off,
    )
    .expect("fake walk must link cleanly")
}

#[test]
fn rejects_samples_smaller_than_minimum_size() {
    let linked = link_fake(FakeWalk {
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: false,
    });
    let tiny = vec![b'a'; 128_usize];
    let err = check_parse_memory_multiplier(
        &linked,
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
fn passes_when_peak_heap_is_within_multiplier_ceiling() {
    let linked = link_fake(FakeWalk {
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: false,
    });
    let buf = vec![b'x'; 200_000_usize];
    let report = check_parse_memory_multiplier(
        &linked,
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
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: false,
    });
    let buf = vec![b'x'; 200_000_usize];
    let err = check_parse_memory_multiplier(
        &linked,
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
            syntax: SyntaxCompleteness::Complete,
            fills: FillCompleteness::Complete,
            emit_element: true,
            fail_walk: true,
        }),
        sample,
        || HeapBytes::from(100_usize),
    )
    .expect_err("walk failure must propagate");
    assert!(matches!(walk_err, ParseMemoryError::WalkFailed(_)));

    let syntax_err = check_parse_memory_multiplier(
        &link_fake(FakeWalk {
            syntax: SyntaxCompleteness::Incomplete,
            fills: FillCompleteness::Complete,
            emit_element: true,
            fail_walk: false,
        }),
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
            syntax: SyntaxCompleteness::Complete,
            fills: FillCompleteness::Incomplete,
            emit_element: true,
            fail_walk: false,
        }),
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
            syntax: SyntaxCompleteness::Complete,
            fills: FillCompleteness::Complete,
            emit_element: false,
            fail_walk: false,
        }),
        sample,
        || HeapBytes::from(100_usize),
    )
    .expect_err("empty tree must fail");
    assert_eq!(empty_err, ParseMemoryError::EmptyTree);
}
