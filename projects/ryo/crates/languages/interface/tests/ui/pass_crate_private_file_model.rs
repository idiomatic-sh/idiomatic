//! crate_private_file_model: the compiler accepts this.

mod private_language {
    use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;
use instrumentation::Off;
    use ryo_language::author::concepts::decoded::constants::FLOAT_TEXT_BYTES;
    use ryo_language::author::types::{EntryObservation, ObservedEntries};
    use ryo_language::author::types::{
        ManifestName, PrimaryFileRole, SourcePath, SyntaxCompleteness,
    };
    use ryo_language::connection::concepts::file_visit::interface::ParsedVisitServicePort;
    use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
    use ryo_language::connection::concepts::fillers::interface::{FileNotes, NamedFills};
    use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
    use ryo_language::connection::types::LanguageConnection;
    use ryo_language::connection::concepts::manifest::types::{
        ManifestReader, ProjectRequest, Resolved, Support,
    };
    use ryo_language::connection::concepts::source_words::types::SourceWords;
    use ryo_language::connection::concepts::vocabulary::types::{
        ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
    };
    use ryo_language::connection::errors::{ProjectError, WalkError};
    use ryo_language::connection::types::{
        Coverage, FileCompleteness, FileRelation, FillCompleteness, ProjectUse, Recognition,
        WalkRequest,
    };
    use ryo_language::project::interface::ProjectUseCase;
    use ryo_language::project::concepts::provider::types::NoPerFileReader;
use ryo_language::project::concepts::provider::interface::{PerFileHandle, };
use ryo_language::project::concepts::project_entry::interface::ProjectEntrySource;
    use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort;
    use ryo_operators::run::types::TextCarriage;
    use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
    use ryo_relations::terms::types::{AbsenceCause, UnknownName};
    use ryo_table::row_lookup::types::IndexSpare;
    use ryo_table::table::interface::TableServicePort as _;
    use ryo_table::table::types::Count;
    use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
    use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
    use ryo_tree::tree_read::types::FileColumns;
    use ryo_tree::tree_read::types::KindBits;

    macro_rules! no_manifests {
        (
            syntax { $( $syntax:tt )* }
            manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
            engine { $( $engine:tt )* }
        ) => {
            $(
                fn $module<Worker>(&self) -> Support<ManifestReader<ryo_language::$variant, Self::Derived, Worker>> where Worker: instrumentation::Instruments {
                    ryo_language::project::service::absent(AbsenceCause::NoManifests)
                }
            )*
        };
    }

    struct HiddenFileModel<'f> {
        _tree: &'f FileColumns,
    }

    struct HiddenWalk;

    impl Fillers for HiddenWalk {
        type Instruments = Off;
        fn instruments(&self) -> &Self::Instruments {
            &Off
        }
        type File<'f> = HiddenFileModel<'f>;
        type Renderer = NoSyntaxRenderer;

        ryo_relations::each_relation!(ryo_language::no_fillers);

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

    impl WalkProviderServicePort for HiddenWalk {
        type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
            WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

        type Scratch = EmptyScratchReader;

        const KIND_COUNT: Count = FLOAT_TEXT_BYTES;

        fn capabilities(&self) -> &'static [OptionalCapability] {
            &[]
        }

        fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
            ParseConfigurationIdentity::literal(b"hidden-v1")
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

    impl<Tree: TreeRead, V: ParsedVisitServicePort<HiddenWalk>> WalkServicePort
        for WalkUseCaseImpl<(&HiddenWalk, &mut Tree, &mut EmptyScratchReader, &mut V)>
    {
        fn walk(&mut self, _: WalkRequest<'_>) -> Result<(), WalkError> {
            Err(WalkError::Unsupported)
        }
    }

    struct HiddenProject;

    impl ProjectUseCase for HiddenProject {
        type Derived = ();

        type PerFile = NoPerFileReader;

        fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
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

        fn entry_source(&self) -> ProjectEntrySource<'_, Self> {
            ProjectEntrySource::Absent
        }

        fn resolve(&self, _: &ProjectRequest<'_>) -> Result<Resolved<Self::Derived>, ProjectError> {
            Ok(Resolved::default())
        }

        ryo_relations::each_relation!(no_manifests);
    }

    pub fn connection() -> LanguageConnection {
        let tables = ryo_table::factory::new(Off, IndexSpare::default());
        let trees = ryo_tree::factory::new(Off, tables.row_lookup());
        ryo_language::link!(
            "private-model",
            walk: || HiddenWalk,
            project: HiddenProject,
            dictionaries: ryo_symbols::factory::new(Off),
            instruments: Off,
            register: &mut ryo_language::walk::concepts::numbered::types::OrdinaryRegistration(ryo_language::SymbolTableService,trees),
        )
        .expect("private model links")
    }
}

fn main() {
    let connection = private_language::connection();
    assert_eq!(connection.name().as_ref(), "private-model");
}
