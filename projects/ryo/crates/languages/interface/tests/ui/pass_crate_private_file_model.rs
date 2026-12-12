//! crate_private_file_model: the compiler accepts this.

mod private_language {
    use instrumentation::Off;
    use ryo_language::project::interface::ProjectUseCase;
    use ryo_language::walk::interface::WalkUseCase;
    use ryo_language::{
        AbsenceCause, ByteSlice, Bytes, Count, Coverage, Expansions, FLOAT_TEXT_BYTES,
        FileCompleteness, FileRelation, FileRows, FileTree, FileTreeWriter, FileVisit,
        FillCompleteness, Fillers, KindBits, LanguageConnection, ManifestName, ManifestReader,
        NamedRequest, OptionalCapability, ParseConfigurationIdentity, PrimaryFileRole,
        ProjectEntries, ProjectError, ProjectRequest, ProjectUse, Recognition, Relation, Resolved,
        SkippedDirectory, SourcePath, SourceWords, Support, SyntaxCompleteness, TableFill,
        TextCarriage, UnknownName, WalkError, WalkRequest, WalkVocabulary, absent,
    };

    macro_rules! no_manifests {
        (
            syntax { $( $syntax:tt )* }
            manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
            engine { $( $engine:tt )* }
        ) => {
            $(
                fn $module(&self) -> Support<ManifestReader<ryo_language::$variant, Self::Derived>> {
                    absent(AbsenceCause::NoManifests)
                }
            )*
        };
    }

    struct HiddenFileModel<'f> {
        _tree: &'f FileTree,
    }

    struct HiddenWalk;

    impl Fillers for HiddenWalk {
        type File<'f> = HiddenFileModel<'f>;
        type Renderer = ryo_language::NoSyntaxRenderer;

        ryo_language::each_relation!(ryo_language::no_fillers);

        fn completeness(_: &Self::File<'_>) -> FileCompleteness {
            FileCompleteness {
                syntax: SyntaxCompleteness::Complete,
                lexical: SyntaxCompleteness::Complete,
            }
        }

        fn coverage(_: Relation) -> Coverage {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }

        fn fills_are_complete(_: &Self::File<'_>) -> FillCompleteness {
            FillCompleteness::Complete
        }

        fn named(
            _: &mut Self::File<'_>,
            request: NamedRequest<'_, '_>,
            _: &mut [&mut dyn TableFill],
        ) -> Vec<Result<FileRows, WalkError>> {
            request.relations.iter().map(|_| Err(WalkError::Unsupported)).collect()
        }

        fn notes(_: &mut Self::File<'_>, _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}

        fn spells(_: KindBits) -> TextCarriage {
            TextCarriage::Omitted
        }

        fn vocabulary() -> WalkVocabulary {
            WalkVocabulary::default()
        }
    }

    impl WalkUseCase for HiddenWalk {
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

        fn walk(
            &self,
            _: WalkRequest<'_>,
            _: &mut FileTreeWriter<'_>,
            _: &mut Self::Scratch,
            _: &mut impl FileVisit,
        ) -> Result<(), WalkError> {
            Err(WalkError::Unsupported)
        }
    }

    struct HiddenProject;

    impl ProjectUseCase for HiddenProject {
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

        fn project_entries(&self, _: &ProjectRequest<'_>, _: &mut ProjectEntries) {}

        fn resolve(&self, _: &ProjectRequest<'_>) -> Result<Resolved<Self::Derived>, ProjectError> {
            Ok(Resolved::default())
        }

        ryo_language::each_relation!(no_manifests);
    }

    pub fn connection() -> LanguageConnection {
        ryo_language::link!(
            "private-model",
            walk: HiddenWalk,
            project: HiddenProject,
            instruments: Off,
        )
        .expect("private model links")
    }
}

fn main() {
    let connection = private_language::connection();
    assert_eq!(connection.name().as_ref(), "private-model");
}
