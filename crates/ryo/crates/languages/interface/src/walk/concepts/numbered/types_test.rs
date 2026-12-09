//! Unit tests for `NumberedWalk` storage accessors and `Debug`.

use super::types::{NumberedWalk, NumberedWalkState};
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::types::{ByteSlice, Bytes, SourcePath};
use crate::connection::concepts::file_visit::interface::FileVisit;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::interface::Fillers;
use crate::connection::types::{
    Coverage, FileCompleteness, FileRelation, FileRows, FillCompleteness, LanguageNaming,
    NamedRequest, ProjectUse, Recognition, RelationNeeds, WalkRequest,
};
use crate::walk::constants::NO_CONFIGURATION;
use crate::walk::interface::WalkUseCase;
use instrumentation::Off;
use ryo_operators::{RenderOutcome, RenderRequest, TextCarriage};
use ryo_relations::{AbsenceCause, Expansions, OptionalCapability, Relation, UnknownName};
use ryo_symbols::{Dictionary, FrozenDictionary};
use ryo_table::{Count, TableFill};
use ryo_tree::{FileTree, FileTreeWriter, KindBits};

struct StubWalk;

impl Fillers for StubWalk {
    type File<'f> = ();
    ryo_relations::each_relation!(crate::no_fillers);
    fn completeness(_file: &()) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn coverage(_: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn fills_are_complete(_file: &mut ()) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        _file: &mut (),
        _: NamedRequest<'_, '_>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
    }
    fn notes(_file: &mut (), _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}
    fn render(
        _file: &mut (),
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

impl WalkUseCase for StubWalk {
    type Scratch = ();
    const KIND_COUNT: Count = ryo_table::table::service::count_from_le_bytes(1_usize.to_le_bytes());
    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        NO_CONFIGURATION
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
        _scratch: &mut (),
        _: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

#[test]
fn numbered_walk_accessors_and_debug() {
    let numbered = NumberedWalk::from(NumberedWalkState {
        walk: StubWalk,
        fields: FieldNames::default(),
        base: FrozenDictionary::default(),
        instruments: Off,
    });
    let state: &NumberedWalkState<StubWalk, Off> = numbered.as_ref();
    assert_eq!(
        state.walk.uses_project(),
        ProjectUse::Ignores,
        "borrows walk"
    );
    assert!(state.fields.0.is_empty(), "borrows fields");
    assert_eq!(format!("{:?}", state.instruments), "Off");
    assert!(
        format!("{:?}", state.base).contains("FrozenDictionary"),
        "borrows frozen base"
    );
    assert!(
        format!("{numbered:?}").contains("NumberedWalk"),
        "Debug names NumberedWalk"
    );
}
