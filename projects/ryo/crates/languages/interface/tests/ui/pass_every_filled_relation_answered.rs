//! every_filled_relation_answered: the compiler accepts this.

use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase};
use ryo_language::{
    AbsenceCause,   Count, Coverage, Demand, Dictionary,
    Expansions, FLOAT_TEXT_BYTES, FileCompleteness, FileRelation, FileTreeWriter, Fill,
    FillCompleteness, Fillers, Function, FunctionRow, KindBits, ManifestName, ManifestReader,
    OptionalCapability, ParseConfigurationIdentity, ParsedVisitServicePort, PrimaryFileRole,
    ProjectError, ProjectRequest, ProjectUse, Recognition, Relation, Resolved, Rows,
    SkippedDirectory, SourcePath, SourceWords, Support, SyntaxCompleteness, TextCarriage,
    UnknownName, WalkError, WalkRequest, WalkVocabulary, absent,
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
                absent(AbsenceCause::NoManifests)
            }
        )*
    };
}

struct CompleteLanguage;

struct FunctionItem<I> { instruments: I }

ryo_language::fills! {
    FunctionItem<I> => Function, file<'f>(<CompleteLanguage as ryo_language::Fillers>::File<'f>) |_file, _words, _rows| {}
}

impl Fillers for CompleteLanguage {
    type Instruments = instrumentation::Off;
    fn instruments(&self) -> &Self::Instruments { &instrumentation::Off }
    type File<'f> = ();
    type Renderer = ryo_language::NoSyntaxRenderer;

    ryo_language::each_relation!(all_but_function);

    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<instrumentation::Off>,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        ryo_language::FillDispatch::filled(&FunctionItem { instruments: self.instruments().clone() }, file, words, demand, rows)
    }

    fn completeness(_: &Self::File<'_>) -> FileCompleteness {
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

    fn fills_are_complete(_: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
    }

    fn spells(&self, _: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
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

impl WalkProviderServicePort for CompleteLanguage {
    type UseCase<'a, 'tree: 'a, V: ParsedVisitServicePort<Self> + 'a> = WalkUseCaseImpl<(
        &'a Self,
        &'a mut FileTreeWriter<'tree, Self::Instruments>,
        &'a mut Self::Scratch,
        &'a mut V,
    )>;

    type Scratch = ();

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
}

impl<V: ParsedVisitServicePort<CompleteLanguage>> WalkUseCase
    for WalkUseCaseImpl<(
        &CompleteLanguage,
        &mut FileTreeWriter<'_, instrumentation::Off>,
        &mut (),
        &mut V,
    )>
{
    fn walk(&mut self, _: WalkRequest<'_>) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

impl ProjectUseCase for CompleteLanguage {
    type Derived = ();

    type PerFile = ryo_language::NoPerFileProject;

    fn receipt<'a>(&'a self, observed: &'a ryo_language::ObservedEntries) -> &'a [ryo_language::EntryObservation] { observed.as_slice() }

    fn per_file(&self) -> ryo_language::PerFileHandle<'_, Self::PerFile> {
        ryo_language::PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn entry_source(&self) -> ryo_language::ProjectEntrySource<'_, Self> {
        ryo_language::ProjectEntrySource::Absent
    }

    fn resolve(&self, _: &ProjectRequest<'_>) -> Result<Resolved<Self::Derived>, ProjectError> {
        Ok(Resolved::default())
    }

    ryo_language::each_relation!(no_manifests);
}

fn main() {}
