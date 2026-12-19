//! linked_with_a_walk: the compiler accepts this.
use instrumentation::Off;
use ryo_language::author::concepts::decoded::constants::FLOAT_TEXT_BYTES;
use ryo_language::author::types::{
    EntryObservation, ManifestName, ObservedEntries, PrimaryFileRole, SourcePath,
    SyntaxCompleteness,
};
use ryo_language::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills,
};
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest::types::{ProjectRequest, Resolved, Support};
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::types::{
    Coverage, FileCompleteness, FileRelation, FillCompleteness, ProjectUse, Recognition,
    WalkRequest,
};
use ryo_language::project::concepts::project_entry::interface::ProjectEntrySource;
use ryo_language::project::concepts::provider::interface::PerFileHandle;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_language::project::concepts::provider::types::NoPerFileReader;
use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;
use ryo_relations::terms::collections::vocabularies;
use ryo_table::row_lookup::types::IndexSpare;

use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort;
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::terms::types::{AbsenceCause, UnknownName};

use ryo_table::table::types::{Count, NameText};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::KindBits;

macro_rules! no_manifests {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        $(
            fn $module<Worker>(&self) -> Support<ManifestReader<ryo_relations::catalog::schema::$variant, Self::Derived, Worker>> where Worker: ryo_language::connection::concepts::manifest::interface::ManifestServicePort {
                Support::from(AbsenceCause::NoManifests)
            }
        )*
    };
}

struct WordsWalk;

impl Fillers for WordsWalk {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = ();
    type Renderer = NoSyntaxRenderer;

    ryo_relations::each_relation!(ryo_language::no_fillers);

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
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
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

impl<Tree: TreeRead, V: ParsedVisitServicePort<WordsWalk>> WalkServicePort
    for WalkUseCaseImpl<(&WordsWalk, &mut Tree, &mut EmptyScratchReader, &mut V)>
{
    fn walk(&mut self, _: WalkRequest<'_>) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

struct WordsProject;

impl ProjectUseCase for WordsProject {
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

    ryo_relations::each_relation!(no_manifests);
}

fn main() {
    let kit = Off;
    let indexes = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    let lookup = ryo_tree::tree_lookup::factory::new(
        kit.clone(),
        indexes,
        ryo_tree::numbering::factory::new(kit.clone()),
        ryo_tree::tree_text::factory::new(kit.clone()),
    );
    let cursor = kit.clone();
    let trees = ryo_tree::factory::new(
        kit.clone(),
        lookup.clone(),
        move || {
            ryo_tree::tree_read::factory::new(
                kit.clone(),
                ryo_tree::numbering::factory::new(kit.clone()),
                lookup.clone(),
                ryo_tree::tree_write::factory::new(kit.clone()),
            )
        },
        move || ryo_tree::locate::factory::new(cursor.clone()),
    );
    let history = ryo_symbols::history::factory::new(Off);
    let lookup = ryo_symbols::lookup::factory::new(Off, history);
    let instruments = Off;
    let terms = ryo_relations::terms::factory::new(
        instruments.clone(),
        vocabularies::declaration_kind::factory::new(instruments.clone()),
        vocabularies::parameter_kind::factory::new(instruments.clone()),
        vocabularies::value_kind::factory::new(instruments.clone()),
        vocabularies::mapping_kind::factory::new(instruments.clone()),
        vocabularies::dependency_kind::factory::new(instruments.clone()),
        vocabularies::dependency_origin::factory::new(instruments),
    );
    let table = ryo_language::author::concepts::symbol_table::factory::new(terms.clone(), Off);
    let cells = ryo_relations::cells::factory::new(kit.clone());
    let writer = ryo_relations::row_writer::factory::new(kit.clone());
    let form = ryo_relations::form::factory::new(cells.clone(), writer.clone(), kit.clone());
    let catalog = ryo_relations::factory::new(
        ryo_relations::description::factory::new(kit.clone()),
        terms,
        cells,
        writer,
        form,
        kit,
    );
    let linked = ryo_language::link!(
        "words",
        walk: || WordsWalk,
        project: WordsProject,
        dictionaries: ryo_symbols::factory::new(Off,lookup),
        cells:ryo_relations::cells::factory::new(Off),
        catalog:catalog,
        description:ryo_relations::description::factory::new(Off),
        instruments: Off,
        register: &mut ryo_language::walk::concepts::registrar::factory::new(ryo_language::author::concepts::token_words::factory::new(table,Off),trees,Off),
    )
    .expect("words links");
    assert_eq!(linked.as_ref().identity.name.as_ref(), "words");
}
