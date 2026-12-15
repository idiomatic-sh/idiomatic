//! linked_with_a_walk: the compiler accepts this.
use instrumentation::Off;
use ryo_language::{
    AbsenceCause, Count, Coverage, EntryObservation, Expansions, FLOAT_TEXT_BYTES,
    FileCompleteness, FileNotes, FileRelation, FillCompleteness, Fillers, KindBits, ManifestName,
    ManifestReader, NamedFills, NoPerFileProject, NoSyntaxRenderer, ObservedEntries,
    OptionalCapability, ParseConfigurationIdentity, ParsedVisitServicePort, PerFileHandle,
    PrimaryFileRole, ProjectEntrySource, ProjectError, ProjectRequest, ProjectUse, Recognition,
    Relation, Resolved, SkippedDirectory, SourcePath, SourceWords, Support, SyntaxCompleteness,
    TableFill, TextCarriage, TreeRead, UnknownName, WalkError, WalkRequest, WalkVocabulary, absent,
};
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;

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

struct WordsWalk;

impl Fillers for WordsWalk {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments { &Off }
    type File<'f> = ();
    type Renderer = NoSyntaxRenderer;

    ryo_language::each_relation!(ryo_language::no_fillers);

    fn completeness(_: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn fills_are_complete(_: &Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named<Sink>() -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes() -> FileNotes<Self> {
        FileNotes::Absent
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

impl WalkProviderServicePort for WordsWalk {
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> = WalkUseCaseImpl<(
        &'a Self,
        &'a mut Tree,
        &'a mut Self::Scratch,
        &'a mut V,
    )>;

    type Scratch = ();

    const KIND_COUNT: Count = FLOAT_TEXT_BYTES;

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(b"words-v1")
    }

    fn includes_expansions(&self, _: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, _: SourcePath<'_>) -> Recognition {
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
}

impl<Tree: TreeRead,V: ParsedVisitServicePort<WordsWalk>> WalkUseCase
    for WalkUseCaseImpl<(&WordsWalk, &mut Tree, &mut (), &mut V)>
{
    fn walk(&mut self, _: WalkRequest<'_>) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

struct WordsProject;

impl ProjectUseCase for WordsProject {
    type Derived = ();

    type PerFile = NoPerFileProject;

    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] { observed.as_slice() }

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

    ryo_language::each_relation!(no_manifests);
}

fn main() {

    let tables = ryo_table::factory::new(Off, IndexSpare::default());
    let trees = ryo_tree::factory::new(Off, tables.row_lookup());
    let linked = ryo_language::link!(
        "words",
        walk: || WordsWalk,
        project: WordsProject,
        dictionaries: ryo_symbols::factory::new(Off),
        instruments: Off,
        register: &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService,trees),
    )
    .expect("words links");
    assert_eq!(linked.name().as_ref(), "words");
}
