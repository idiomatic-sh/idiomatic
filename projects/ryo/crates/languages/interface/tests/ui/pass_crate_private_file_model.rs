//! crate_private_file_model: the compiler accepts this.

mod private_language {
    use instrumentation::Off;
    use ryo_language::project::interface::ProjectUseCase;
    use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase};
    use ryo_language::{
        AbsenceCause, Count, Coverage, Expansions, FLOAT_TEXT_BYTES, FileCompleteness,
        FileRelation,   FillCompleteness, Fillers, KindBits,
        LanguageConnection, ManifestName, ManifestReader, OptionalCapability,
        ParseConfigurationIdentity, ParsedVisitServicePort, PrimaryFileRole, ProjectError,
        ProjectRequest, ProjectUse, Recognition, Relation, Resolved, SkippedDirectory, SourcePath,
        SourceWords, Support, SyntaxCompleteness, TextCarriage, UnknownName, WalkError,
        WalkRequest, WalkVocabulary, absent,
    };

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

    struct HiddenFileModel<'f> {
        _tree: &'f ryo_language::FileColumns,
    }

    struct HiddenWalk;

    impl Fillers for HiddenWalk {
        type Instruments = instrumentation::Off;
        fn instruments(&self) -> &Self::Instruments { &instrumentation::Off }
        type File<'f> = HiddenFileModel<'f>;
        type Renderer = ryo_language::NoSyntaxRenderer;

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

    impl WalkProviderServicePort for HiddenWalk {
        type UseCase<'a, Tree: ryo_language::TreeRead, V: ParsedVisitServicePort<Self> + 'a> = WalkUseCaseImpl<(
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

    impl<Tree: ryo_language::TreeRead,V: ParsedVisitServicePort<HiddenWalk>> WalkUseCase
        for WalkUseCaseImpl<(
            &HiddenWalk,
            &mut Tree,
            &mut (),
            &mut V,
        )>
    {
        fn walk(&mut self, _: WalkRequest<'_>) -> Result<(), WalkError> {
            Err(WalkError::Unsupported)
        }
    }

    struct HiddenProject;

    impl ProjectUseCase for HiddenProject {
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

    pub fn connection() -> LanguageConnection {
        use ryo_table::table::interface::TableServicePort as _;
        let tables = ryo_table::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
        let trees = ryo_tree::factory::new(Off, tables.row_lookup());
        ryo_language::link!(
            "private-model",
            walk: || HiddenWalk,
            project: HiddenProject,
            dictionaries: ryo_symbols::factory::new(Off),
            instruments: Off,
            register: &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService,trees),
        )
        .expect("private model links")
    }
}

fn main() {
    let connection = private_language::connection();
    assert_eq!(connection.name().as_ref(), "private-model");
}
