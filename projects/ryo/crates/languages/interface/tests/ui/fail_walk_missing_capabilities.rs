//! walk_missing_capabilities: the compiler rejects this.

use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase};
use ryo_language::{
    AbsenceCause, Count, Coverage, Expansions, FileCompleteness, FileRelation, FileTreeWriter,
    FillCompleteness, Fillers, KindBits, ParseConfigurationIdentity, ParsedVisitServicePort,
    ProjectUse, Recognition, Relation, SkippedDirectory, SourcePath, SourceWords,
    SyntaxCompleteness, TextCarriage, UnknownName, WalkError, WalkRequest, WalkVocabulary,
};

struct MissingCapabilities;

impl Fillers for MissingCapabilities {
    type Instruments = instrumentation::Off;
    fn instruments(&self) -> &Self::Instruments { &instrumentation::Off }
    type File<'f> = ();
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

impl WalkProviderServicePort for MissingCapabilities {
    type UseCase<'a, 'tree: 'a, V: ParsedVisitServicePort<Self> + 'a> = WalkUseCaseImpl<(
        &'a Self,
        &'a mut FileTreeWriter<'tree, Self::Instruments>,
        &'a mut Self::Scratch,
        &'a mut V,
    )>;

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

impl<V: ParsedVisitServicePort<MissingCapabilities>> WalkUseCase
    for WalkUseCaseImpl<(
        &MissingCapabilities,
        &mut FileTreeWriter<'_, instrumentation::Off>,
        &mut (),
        &mut V,
    )>
{
    fn walk(&mut self, _: WalkRequest<'_>) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

fn main() {}
