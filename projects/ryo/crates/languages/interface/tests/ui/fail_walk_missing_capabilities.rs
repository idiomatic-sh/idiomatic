//! walk_missing_capabilities: the compiler rejects this.

use ryo_language::walk::interface::{WalkScratch as _, WalkUseCase};
use ryo_language::{
    AbsenceCause, Count, Coverage, Expansions, FileCompleteness, FileRelation, FileTreeWriter,
    ParsedVisit, FillCompleteness, Fillers, KindBits, ParseConfigurationIdentity, ProjectUse,
    Recognition, Relation, SkippedDirectory, SourcePath, SourceWords, SyntaxCompleteness,
    TextCarriage, UnknownName, WalkError, WalkRequest, WalkVocabulary,
};

struct MissingCapabilities;

impl Fillers for MissingCapabilities {
    type Instruments = instrumentation::Off;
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

impl WalkUseCase for MissingCapabilities {
    type Scratch = ();
    fn reset_after_file(&self, scratch: &mut Self::Scratch) {
        scratch.reset_after_file();
    }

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

fn main() {}
