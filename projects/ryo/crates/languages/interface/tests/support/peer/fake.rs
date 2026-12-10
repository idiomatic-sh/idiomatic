//! Second local language double with distinct vocabulary and shared skip directory.

use crate::subject::walk::interface::WalkUseCase;
use crate::subject::{
    AbsenceCause, ByteSlice, Bytes, Connection as _, ConnectionService, Count, Coverage,
    Dictionary, Expansions, FLOAT_TEXT_BYTES, FieldNames, FileCompleteness, FileFacts,
    FileRelation, FileRows, FileTree, FileTreeWriter, FileVisit, FillCompleteness, Fillers,
    FixedNames, KindBits, LanguageNaming, NO_FIELD, NameText, NamedRequest, Offset,
    OptionalCapability, ParseConfigurationIdentity, ProjectUse, ReasonName, Recognition, Relation,
    RelationNeeds, RenderOutcome, RenderRequest, SkippedDirectory, SourcePath, SourceWords,
    SyntaxCompleteness, TableFill, TextCarriage, TreeWrite as _, UnknownName, UnknownReason,
    WalkError, WalkKinds, WalkRequest, WalkVocabulary,
};
use crate::walk_fixture::{SECOND_SKIP, SHARED_SKIP};
use instrumentation::Off;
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
#[derive(Clone, Copy, Debug)]
pub(crate) struct SecondWalk;

impl Fillers for SecondWalk {
    type File<'f> = ();

    ryo_language::each_relation!(ryo_language::no_fillers);

    fn completeness(&(): &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn coverage(_: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn fills_are_complete(&mut (): &mut Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        &mut (): &mut Self::File<'_>,
        request: NamedRequest<'_, '_>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }
    fn notes(&mut (): &mut Self::File<'_>, _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}
    fn render(
        &mut (): &mut Self::File<'_>,
        _: RenderRequest<'_>,
        _: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
    fn spells(_: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }
    fn vocabulary() -> WalkVocabulary {
        WalkVocabulary {
            kinds: WalkKinds(vec![NameText::from("blank"), NameText::from("doc")]),
            fields: FieldNames(vec![NameText::from("")]),
            fixed: FixedNames(vec![NameText::from("let"), NameText::from("pub")]),
        }
    }
}

impl WalkUseCase for SecondWalk {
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
    fn recognizes(&self, path: SourcePath<'_>, _: LanguageNaming) -> Recognition {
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

    fn walk(
        &self,
        request: WalkRequest<'_>,
        _needs: RelationNeeds<'_>,
        tree: &mut FileTreeWriter<'_>,
        _scratch: &mut Self::Scratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        tree.enter_node(KindBits::from(1_u16), NO_FIELD, Offset::from(0_u32));
        tree.leave_node(Offset::from(0_u32));
        let finished = ryo_tree::tree_write::service::finished(tree);
        let mut state = ();
        let mut facts = ConnectionService.file_source::<Self, Off>(&mut state, &Off);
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
