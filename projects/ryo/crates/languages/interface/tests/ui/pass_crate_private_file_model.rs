//! crate_private_file_model: the compiler accepts this.

mod private_language {
    use instrumentation::Off;
    use ryo_language::project::interface::ProjectUseCase;
    use ryo_language::walk::interface::{WalkScratch as _, WalkUseCase};
    use ryo_language::{
        AbsenceCause, Count, Coverage, Expansions, FLOAT_TEXT_BYTES, FileCompleteness,
        FileRelation, FileTree, FileTreeWriter, ParsedVisit, FillCompleteness, Fillers, KindBits,
        LanguageConnection, ManifestName, ManifestReader, OptionalCapability,
        ParseConfigurationIdentity, PrimaryFileRole,  ProjectError, ProjectRequest,
        ProjectUse, Recognition, Relation, Resolved, SkippedDirectory, SourcePath, SourceWords,
        Support, SyntaxCompleteness, TextCarriage, UnknownName, WalkError, WalkRequest,
        WalkVocabulary,
    };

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

    struct HiddenFileModel<'f> {
        _tree: &'f FileTree<instrumentation::Off>,
    }

    struct HiddenWalk;

    impl Fillers for HiddenWalk {
    type Instruments = instrumentation::Off;
        type File<'f> = HiddenFileModel<'f>;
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

    impl WalkUseCase for HiddenWalk {
        type Scratch = ();
        fn reset_after_file(&self, scratch: &mut Self::Scratch) {
            scratch.reset_after_file();
        }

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

    struct HiddenProject;

    impl ProjectUseCase for HiddenProject {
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

    pub fn connection() -> LanguageConnection<instrumentation::Off> {
        ryo_language::link!(
            "private-model",
            walk: HiddenWalk,
            project: HiddenProject,
            dictionaries: ryo_language::DictionaryFactory::new(Off),
            instruments: Off,
        )
        .expect("private model links")
    }
}

fn main() {
    use ryo_language::Connected as _;
    let connection = private_language::connection();
    assert_eq!(connection.name().as_ref(), "private-model");
}
