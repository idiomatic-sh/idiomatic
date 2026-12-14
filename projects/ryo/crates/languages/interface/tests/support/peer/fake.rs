//! Second local language double with distinct vocabulary and shared skip directory.

use crate::recorder::PointLog;
use crate::subject::walk::interface::{WalkProviderServicePort, WalkUseCase};
use crate::subject::{
    AbsenceCause, Connection as _, ConnectionService, Count, Coverage, Expansions,
    FLOAT_TEXT_BYTES, FieldNames, FileCompleteness, FileFacts, FileRelation, FileTreeWriter,
    FileVisit, FillCompleteness, Fillers, FixedNames, KindBits, NO_FIELD, NameText, Offset,
    OptionalCapability, ParseConfigurationIdentity, ProjectUse, ReasonName, Recognition, Relation,
    SkippedDirectory, SourcePath, SourceWords, SyntaxCompleteness, TextCarriage, TreeWrite as _,
    UnknownName, UnknownReason, WalkError, WalkKinds, WalkRequest, WalkVocabulary,
};
use crate::walk_fixture::{SECOND_SKIP, SHARED_SKIP};
use std::path::Path;
use std::sync::OnceLock;

/// Returns the static unknown reasons declared by `SecondWalk`.
fn second_reasons() -> &'static [UnknownName] {
    static REASONS: OnceLock<[UnknownName; 2]> = OnceLock::new();
    REASONS.get_or_init(|| {
        [
            UnknownName {
                reason: UnknownReason::from(2_u8),
                text: ReasonName::from("shared-reason"),
            },
            UnknownName {
                reason: UnknownReason::from(3_u8),
                text: ReasonName::from("second-only"),
            },
        ]
    })
}

/// Second language double with its own vocabulary, shared `.cache` skip, and distinct fixed words.
pub(crate) struct SecondWalk(pub(crate) PointLog);

impl SecondWalk {
    /// Builds fresh workers sharing the test recorder.
    pub(crate) fn factory(instruments: PointLog) -> impl Fn() -> Self {
        move || Self(instruments.clone())
    }
}

impl Fillers for SecondWalk {
    type Instruments = PointLog;
    type File<'f> = ();
    type Renderer = ryo_language::NoSyntaxRenderer;

    ryo_language::each_relation!(ryo_language::no_fillers);

    fn completeness(&(): &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn fills_are_complete(&(): &Self::File<'_>) -> FillCompleteness {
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
        WalkVocabulary {
            kinds: WalkKinds(vec![NameText::from("blank"), NameText::from("doc")]),
            fields: FieldNames(vec![NameText::from("")]),
            fixed: FixedNames(vec![NameText::from("let"), NameText::from("pub")]),
        }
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

impl WalkProviderServicePort for SecondWalk {
    type UseCase<'a, 'tree: 'a, V: FileVisit<Instruments = Self::Instruments> + 'a> =
        WalkUseCaseImpl<(
            &'a Self,
            &'a mut FileTreeWriter<'tree, Self::Instruments>,
            &'a mut Self::Scratch,
            &'a mut V,
        )>;

    type Scratch = ();

    const KIND_COUNT: Count = FLOAT_TEXT_BYTES;

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(b"second-walk-v1")
    }
    fn includes_expansions(&self, _: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        let is_sec = Path::new(path.as_ref())
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("sec"));
        if is_sec {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        &[SHARED_SKIP, SECOND_SKIP]
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        second_reasons()
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<V: FileVisit<Instruments = PointLog>> WalkUseCase
    for WalkUseCaseImpl<(
        &SecondWalk,
        &mut FileTreeWriter<'_, PointLog>,
        &mut (),
        &mut V,
    )>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, (), visit) = &mut self.0;
        tree.enter_node(KindBits::from(1_u16), NO_FIELD, Offset::from(0_u32));
        tree.leave_node(Offset::from(0_u32));
        let finished = ryo_tree::tree_write::service::finished(tree);
        let mut state = ();
        let mut facts =
            ConnectionService.file_source::<SecondWalk, PointLog>(&mut state, &provider.0);
        visit.visit(FileFacts {
            file: request.file,
            path: request.path,
            tree: finished,
            source: request.source,
            facts: &mut facts,
        });
        Ok(())
    }
}
