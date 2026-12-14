//! Unit tests for `NumberedWalk` storage accessors and `Debug`.

use super::types::NumberedWalk;
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::types::SourcePath;
use crate::connection::concepts::file_visit::interface::ParsedVisitServicePort;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::interface::{Fillers, NoSyntaxRenderer};
use crate::connection::types::{
    Coverage, FileCompleteness, FileRelation, FillCompleteness, ProjectUse, Recognition,
    WalkRequest,
};
use crate::walk::constants::NO_CONFIGURATION;
use crate::walk::interface::{WalkProviderServicePort, WalkUseCase};
use instrumentation::Off;
use ryo_operators::TextCarriage;
use ryo_relations::{AbsenceCause, Expansions, OptionalCapability, Relation, UnknownName};
use ryo_symbols::FrozenDictionary;
use ryo_table::Count;
use ryo_tree::{FileTreeWriter, KindBits};

struct StubWalk;

impl Fillers for StubWalk {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = ();
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(crate::no_fillers);
    fn completeness(_file: &()) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn fills_are_complete(_file: &()) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named<Sink>() -> crate::NamedFills<Self, Sink>
    where
        Sink: crate::TableFill + ?Sized,
    {
        crate::NamedFills::Unsupported
    }
    fn notes() -> crate::FileNotes<Self> {
        crate::FileNotes::Absent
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
    type UseCase<'a, 'tree: 'a, V: ParsedVisitServicePort<Self> + 'a> = WalkUseCaseImpl<(
        &'a Self,
        &'a mut FileTreeWriter<'tree, Self::Instruments>,
        &'a mut Self::Scratch,
        &'a mut V,
    )>;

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

impl<V: ParsedVisitServicePort<StubWalk>> WalkUseCase
    for WalkUseCaseImpl<(&StubWalk, &mut FileTreeWriter<'_, Off>, &mut (), &mut V)>
{
    fn walk(&mut self, _: WalkRequest<'_>) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

#[test]
fn numbered_walk_accessors_and_debug() {
    let numbered = NumberedWalk {
        workers: || StubWalk,
        table: crate::SymbolTableService,
        walk: StubWalk,
        dictionaries: crate::DictionaryFactory::new(Off),
        vocabulary: WalkVocabulary::default(),
        base: FrozenDictionary::default(),
        instruments: Off,
    };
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
