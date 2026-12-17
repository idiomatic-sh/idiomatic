//! Unit tests for `NumberedWalk` storage accessors and `Debug`.
use crate::walk::concepts::walk_provider::types::EmptyScratchReader;
use super::schema::NumberedWalk;
use crate::author::types::SourcePath;
use crate::author::types::SyntaxCompleteness;
use crate::author::types_test::author_fixture;
use crate::connection::concepts::file_visit::interface::FileVisitServicePort as ParsedVisitServicePort;
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::fillers::interface::{FileNotes, NamedFills};
use crate::connection::concepts::fillers::types::NoSyntaxRenderer;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::types::{
    Coverage, FileCompleteness, FileRelation, FillCompleteness, ProjectUse, Recognition,
    WalkRequest,
};
use crate::walk::constants::NO_CONFIGURATION;
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use crate::walk::concepts::walk_provider::interface::WalkServicePort;
use instrumentation::Off;
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_table::table::types::Count;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::KindBits;

struct StubWalk;

impl Fillers for StubWalk {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = ();
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(crate::no_fillers);
    fn completeness(&self,_file: &()) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn fills_are_complete(&self,_file: &()) -> FillCompleteness {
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

impl WalkProviderServicePort for StubWalk {
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

    type Scratch = EmptyScratchReader;
    const KIND_COUNT: Count = Count(1_usize);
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

impl<Tree: TreeRead, V: ParsedVisitServicePort<StubWalk>> WalkServicePort
    for WalkUseCaseImpl<(&StubWalk, &mut Tree, &mut EmptyScratchReader, &mut V)>
{
    fn walk(&mut self, _: WalkRequest<'_>) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

#[test]
fn numbered_walk_accessors_and_debug() {
    let numbered = NumberedWalk::try_from((
        || StubWalk,
        crate::author::types_test::fixture_symbols::new(Off),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::author::types_test::fixture_trees::new(Off),
    ))
    .expect("the empty vocabulary is valid");
    assert_eq!(
        numbered.walk.uses_project(),
        ProjectUse::Ignores,
        "borrows walk"
    );
    assert!(numbered.vocabulary.fields.0.is_empty(), "borrows fields");
    assert_eq!(format!("{:?}", numbered.instruments), "Off");
    assert!(
        format!("{:?}", numbered.base).contains("FrozenDictionary"),
        "borrows frozen base"
    );
    assert!(
        format!("{numbered:?}").contains("NumberedWalk"),
        "Debug names NumberedWalk"
    );
}
