//! Second local language double with distinct vocabulary and shared skip directory.
use crate::recorder::PointLog;
use crate::subject::author::concepts::decoded::constants::FLOAT_TEXT_BYTES;
use crate::subject::author::types::{FixedNames, SourcePath, SyntaxCompleteness};
use crate::subject::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::subject::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use crate::subject::connection::concepts::parsed_file_visit::types::ParsedFile;
use crate::subject::connection::concepts::source_words::types::SourceWords;
use crate::subject::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use crate::subject::connection::errors::WalkError;
use crate::subject::connection::types::{
    Coverage, FileCompleteness, FileRelation, FillCompleteness, ProjectUse, Recognition,
    WalkRequest,
};
use crate::subject::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use crate::subject::walk::concepts::walk_provider::interface::WalkServicePort;
use crate::walk_fixture::{SECOND_SKIP, SHARED_SKIP};
use ryo_language::connection::concepts::fillers::interface::{FileNotes, NamedFills};
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::terms::types::{AbsenceCause, ReasonName, UnknownName, UnknownReason};
use ryo_table::table::types::{Count, NameText, Offset};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::FieldCode;
use ryo_tree::tree_read::types::KindBits;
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
pub(crate) struct SecondWalk(PointLog);

impl SecondWalk {
    /// Builds a fresh second-language worker.
    pub(crate) fn factory(kit: PointLog) -> impl Fn() -> Self {
        move || Self(kit.clone())
    }
}

impl Fillers for SecondWalk {
    type Instruments = PointLog;
    fn instruments(&self) -> &Self::Instruments {
        &self.0
    }
    type File<'f> = ();
    type Renderer = NoSyntaxRenderer;

    ryo_relations::each_relation!(ryo_language::no_fillers);

    fn completeness(&self, &(): &Self::File<'_>) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn fills_are_complete(&self, &(): &Self::File<'_>) -> FillCompleteness {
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
        WalkVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 0_usize.into(),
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
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        second_reasons()
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<Tree: TreeRead, V: ParsedVisitServicePort<SecondWalk>> WalkServicePort
    for WalkUseCaseImpl<(&SecondWalk, &mut Tree, &mut EmptyScratchReader, &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (_, tree, _, visit) = &mut self.0;
        tree.enter_node(
            KindBits::from(1_u16),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
        tree.leave_node(Offset::from(0_u32));
        let finished = tree.finished().as_ref();
        let mut state = ();
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}
