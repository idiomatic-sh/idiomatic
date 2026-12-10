//! walk_missing_capabilities: the compiler rejects this.

use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, Count, Coverage, Dictionary, Expansions, FileCompleteness,
    FileRelation, FileRows, FileTreeWriter, FileVisit, FillCompleteness, Fillers, KindBits,
    LanguageNaming, NamedRequest, ParseConfigurationIdentity, ProjectUse, Recognition, Relation,
    RelationNeeds, RenderOutcome, RenderRequest, SkippedDirectory, SourcePath, SourceWords,
    SyntaxCompleteness, TableFill, TextCarriage, UnknownName, WalkError, WalkRequest,
    WalkVocabulary,
};

struct MissingCapabilities;

impl Fillers for MissingCapabilities {
    type File<'f> = ();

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

    fn fills_are_complete(_: &mut Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }

    fn named(
        _: &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request.relations.iter().map(|_| Err(WalkError::Unsupported)).collect()
    }

    fn notes(_: &mut Self::File<'_>, _: &ryo_language::FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}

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
        WalkVocabulary::default()
    }
}

impl WalkUseCase for MissingCapabilities {
    type Scratch = ();

    const KIND_COUNT: Count = ryo_language::FLOAT_TEXT_BYTES;

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(b"")
    }

    fn includes_expansions(&self, _: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, _: SourcePath<'_>, _: LanguageNaming) -> Recognition {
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
        _: RelationNeeds<'_>,
        _: &mut FileTreeWriter<'_>,
        _: &mut Self::Scratch,
        _: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

fn main() {}
