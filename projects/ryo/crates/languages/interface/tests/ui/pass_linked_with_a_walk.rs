//! linked_with_a_walk: the compiler accepts this.

use instrumentation::Off;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::{WalkScratch as _, WalkUseCase};
use ryo_language::{
    AbsenceCause, Count, Coverage, Expansions, FLOAT_TEXT_BYTES, FileCompleteness, FileRelation,
    FileTreeWriter, ParsedVisit, FillCompleteness, Fillers, KindBits, ManifestName, ManifestReader,
    OptionalCapability, ParseConfigurationIdentity, PrimaryFileRole,  ProjectError,
    ProjectRequest, ProjectUse, Recognition, Relation, Resolved, SkippedDirectory, SourcePath,
    SourceWords, Support, SyntaxCompleteness, TextCarriage, UnknownName, WalkError, WalkRequest,
    WalkVocabulary,
};

macro_rules! no_manifests {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        $(
            fn $module<Worker>(&self) -> Support<ManifestReader<ryo_language::$variant, Self::Derived, Self::Worker<Worker>>> where Worker: ryo_language::Instruments {
                Support::absent(AbsenceCause::NoManifests)
            }
        )*
    };
}

struct WordsWalk;

impl Fillers for WordsWalk {
    type Instruments = Off;
    type File<'f> = ();
    type Renderer = ryo_language::NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer { &ryo_language::NoSyntaxRenderer }

    ryo_language::each_relation!(ryo_language::no_fillers);

    fn completeness(&self, _: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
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

impl WalkUseCase for WordsWalk {
    type Scratch = ();
    fn reset_after_file(&self, scratch: &mut Self::Scratch) {
        scratch.reset_after_file();
    }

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

    fn walk(
        &self,
        _: WalkRequest<'_>,
        _: &mut FileTreeWriter<'_, Off>,
        _: &mut Self::Scratch,
        _: &mut impl ParsedVisit<Self>,
    ) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

struct WordsProject;

struct WordReaders;
trait WordPolicy: Send + Sync {}
impl WordPolicy for WordReaders {}
struct WordMembers<R>(core::marker::PhantomData<fn() -> R>);

ryo_language::reads! {
    WordMembers<R: WordPolicy> => ryo_language::WorkspaceMember, manifests(()) |input, _symbols|
    model _words: () = (Some(*input.derived)) {}
}

impl ProjectUseCase for WordsProject {
    type Worker<Kit: ryo_language::Instruments> = WordReaders;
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
    use ryo_language::Connected as _;
    let linked = ryo_language::link!(
        "words",
        walk: WordsWalk,
        project: WordsProject,
        manifests: ryo_language::RegisteredManifest,
        readers: WordReaders,
        dictionaries: ryo_language::DictionaryFactory::new(Off),
        instruments: Off,
    )
    .expect("words links");
    assert_eq!(linked.name().as_ref(), "words");
}
