//! every_filled_relation_answered: the compiler accepts this.

use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::{WalkScratch as _, WalkUseCase};
use ryo_language::{
    AbsenceCause, FillDispatch as _, Count, Coverage, Demand, Dictionary,
    Expansions, FLOAT_TEXT_BYTES, FileCompleteness, FileRelation, FileTreeWriter, ParsedVisit, Fill,
    FillCompleteness, Fillers, Function, FunctionRow, KindBits, ManifestName, ManifestReader,
    OptionalCapability, ParseConfigurationIdentity, PrimaryFileRole,  ProjectError,
    ProjectRequest, ProjectUse, Recognition, Relation, Resolved, Rows, SkippedDirectory,
    SourcePath, SourceWords, Support, SyntaxCompleteness, TextCarriage, UnknownName, WalkError,
    WalkRequest, WalkVocabulary,
};

macro_rules! all_but_function_entry {
    (function $row:ident) => {};
    ($module:ident $row:ident) => {
        ryo_language::no_fillers!(@entry $module $row);
    };
}

macro_rules! all_but_function {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( all_but_function_entry!($module $row); )* )*
    };
}

macro_rules! no_manifests {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        $(
            fn $module<Worker>(&self) -> Support<ManifestReader<ryo_language::$variant, Self::Derived, Worker>> where Worker: ryo_language::Instruments {
                Support::absent(AbsenceCause::NoManifests)
            }
        )*
    };
}

struct CompleteLanguage {
    /// Relation dispatcher bound to this worker.
    fills: ryo_language::FillService<instrumentation::Off, ryo_language::CatalogService>,
}

struct FunctionItem;

ryo_language::fills! {
    FunctionItem => Function, walk(CompleteLanguage) |_file, _words, _rows| {}
}

impl Fillers for CompleteLanguage {
    type Instruments = instrumentation::Off;
    type File<'f> = ();
    type Renderer = ryo_language::NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer { &ryo_language::NoSyntaxRenderer }

    ryo_language::each_relation!(all_but_function);

    fn function(
        &self, file: &mut Self::File<'_>,
        words: &mut Dictionary<instrumentation::Off>,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        self.fills.filled::<FunctionItem>(file, words, demand, rows)
    }

    fn completeness(&self, _: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::Function {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(&self, _: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>(&self) -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes(&self) -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
    }

    fn spells(&self, _: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

impl WalkUseCase for CompleteLanguage {
    type Scratch = ();
    fn reset_after_file(&self, scratch: &mut Self::Scratch) {
        scratch.reset_after_file();
    }

    const KIND_COUNT: Count = FLOAT_TEXT_BYTES;

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(b"complete-v1")
    }

    fn includes_expansions(&self, _: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, _: SourcePath<'_>) -> Recognition {
        Recognition::Declines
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
        _: WalkRequest<'_>,
        _: &mut FileTreeWriter<'_, instrumentation::Off>,
        _: &mut Self::Scratch,
        _: &mut impl ParsedVisit<Self>,
    ) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

impl ProjectUseCase for CompleteLanguage {
    type Worker<Kit: ryo_language::Instruments> = Kit;
    type Derived = ();

    type PerFile = ryo_language::NoPerFileProject;

    fn per_file(&self) -> ryo_language::PerFileHandle<'_, Self::PerFile> {
        ryo_language::PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn entry_source(&self) -> ryo_language::ProjectEntrySource<'_, Self> { ryo_language::ProjectEntrySource::Absent }

    fn resolve(&self, _: &ProjectRequest<'_>) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved::default())
    }

    ryo_language::each_relation!(no_manifests);
}

fn main() {
    let _language = CompleteLanguage {
        fills: ryo_language::FillService::new(ryo_language::CatalogService, instrumentation::Off),
    };
}
