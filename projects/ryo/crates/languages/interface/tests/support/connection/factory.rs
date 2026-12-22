//! Two concrete walk providers used by the mixed registration fixtures.
use instrumentation::Off;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, VisitServicePort,
};
use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::concepts::walk_engine::types::OptionalCapabilities;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{
    Coverage, FileRelation, FillDemand, ProjectUse, Recognition, RenderSupport, VisitRequest,
};
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::types::{Expansions, Relation};
use ryo_relations::cells::interface::CellsServicePort as Cells;
use ryo_relations::terms::types::UnknownName;
use ryo_table::table::types::{Count, NameText};
use ryo_tree::tree_read::types::{KindBits, TokenDemand};

/// Statically dispatch between two registered workers.
pub(crate) enum Choice<A, B> {
    /// First registered language.
    First(A),
    /// Second registered language.
    Second(B),
}

/// Delegate matching operations to the active provider.
macro_rules! forward {
    ($($method:ident($($arg:ident:$ty:ty),*) -> $ret:ty;)*)=>{
        $(fn $method(&self,$($arg:$ty),*) -> $ret{
            match self{Self::First(w)=>w.$method($($arg),*),Self::Second(w)=>w.$method($($arg),*)}
        })*
    };
}
impl<A: WalkEngineServicePort, B: WalkEngineServicePort> WalkEngineServicePort for Choice<A, B> {
    type Reader<'a>
        = Choice<A::Reader<'a>, B::Reader<'a>>
    where
        Self: 'a;
    fn open(&self) -> Self::Reader<'_> {
        match self {
            Self::First(w) => Choice::First(w.open()),
            Self::Second(w) => Choice::Second(w.open()),
        }
    }
    forward! {
        capabilities()->OptionalCapabilities;
        configuration_identity()->ParseConfigurationIdentity<'_>;
        coverage(relation:Relation)->Coverage;
        includes_expansions(relation:Relation)->Expansions;
        fill_demand(relation:Relation)->FillDemand;
        node_id_demand()->TokenDemand;
        kind_count()->Count;
        named_declarations()->&'static [FileRelation];
        projections()->&'static [Relation];
        recognizes(path:SourcePath<'_>)->Recognition;
        render_support()->RenderSupport;
        skips()->&'static [SkippedDirectory];
        source_words()->SourceWords;
        classify_source_words(texts:&[NameText<'_>],out:&mut [WordForm])->();
        spells(kind:KindBits)->TextCarriage;
        unknown_reasons()->&'static [UnknownName];
        uses_project()->ProjectUse;
        vocabulary()->WalkVocabulary;
    }
}

impl<A: NumberedReaderServicePort, B: NumberedReaderServicePort> NumberedReaderServicePort
    for Choice<A, B>
{
    type Session<'a, C>
        = Choice<A::Session<'a, C>, B::Session<'a, C>>
    where
        Self: 'a,
        C: NumberedConsumerServicePort + 'a;
    fn release_tree(&mut self) {
        match self {
            Self::First(reader) => reader.release_tree(),
            Self::Second(reader) => reader.release_tree(),
        }
    }
}

impl<'a, A: NumberedReaderServicePort, B: NumberedReaderServicePort, C: NumberedConsumerServicePort>
    From<(&'a mut Choice<A, B>, &'a mut C)> for Choice<A::Session<'a, C>, B::Session<'a, C>>
{
    fn from((reader, consumer): (&'a mut Choice<A, B>, &'a mut C)) -> Self {
        match reader {
            Choice::First(reader) => Self::First(A::Session::from((reader, consumer))),
            Choice::Second(reader) => Self::Second(B::Session::from((reader, consumer))),
        }
    }
}

impl<A: VisitServicePort, B: VisitServicePort> VisitServicePort for Choice<A, B> {
    fn visit(&mut self, visit: VisitRequest<'_>, symbols: &mut Symbols) -> Result<(), WalkError> {
        match self {
            Self::First(reader) => reader.visit(visit, symbols),
            Self::Second(reader) => reader.visit(visit, symbols),
        }
    }
}

/// Use an unrecorded encoder for fixture data.
pub(crate) fn cells() -> impl Cells + Send + Sync + Clone + 'static {
    ryo_relations::cells::factory::new(Off)
}
