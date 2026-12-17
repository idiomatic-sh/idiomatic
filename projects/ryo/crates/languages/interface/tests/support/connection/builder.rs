//! Two concrete walk providers used by the mixed registration fixtures.
use ryo_language::connection::concepts::language_connection::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, VisitServicePort,
};
use ryo_language::{
    Count, Coverage, Expansions, FileRelation, KindBits, LanguageConnection, Languages,
    OptionalCapability, ParseConfigurationIdentity, ProjectUse, Recognition, Relation,
    RenderSupport, SkippedDirectory, SourcePath, SourceWords, Symbols, TextCarriage, UnknownName,
    VisitRequest, WalkError, WalkVocabulary,
};
use std::sync::Arc;

pub(crate) enum Choice<A, B> {
    First(A),
    Second(B),
}

pub(crate) fn paired<A, B, P>(
    first: LanguageConnection<A, P>,
    second: LanguageConnection<B, P>,
) -> Languages<Choice<Arc<A>, Arc<B>>, P> {
    Languages(vec![
        LanguageConnection {
            identity: first.identity,
            walk: Arc::new(Choice::First(first.walk)),
            project: first.project,
        },
        LanguageConnection {
            identity: second.identity,
            walk: Arc::new(Choice::Second(second.walk)),
            project: second.project,
        },
    ])
}

macro_rules! forward {
    ($($method:ident($($arg:ident:$ty:ty),*) -> $ret:ty;)*)=>{
        $(fn $method(&self,$($arg:$ty),*) -> $ret{
            match self{Self::First(w)=>w.$method($($arg),*),Self::Second(w)=>w.$method($($arg),*)}
        })*
    };
}
impl<A: WalkEngineServicePort, B: WalkEngineServicePort> WalkEngineServicePort
    for Choice<Arc<A>, Arc<B>>
{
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
        capabilities()->Vec<OptionalCapability>;
        configuration_identity()->ParseConfigurationIdentity<'_>;
        coverage(relation:Relation)->Coverage;
        includes_expansions(relation:Relation)->Expansions;
        kind_count()->Count;
        named_declarations()->&'static [FileRelation];
        projections()->&'static [Relation];
        recognizes(path:SourcePath<'_>)->Recognition;
        render_support()->RenderSupport;
        skips()->&'static [SkippedDirectory];
        source_words()->SourceWords;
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
            Self::First(r) => r.release_tree(),
            Self::Second(r) => r.release_tree(),
        }
    }
}

impl<'a, A: NumberedReaderServicePort, B: NumberedReaderServicePort, C: NumberedConsumerServicePort>
    From<(&'a mut Choice<A, B>, &'a mut C)> for Choice<A::Session<'a, C>, B::Session<'a, C>>
{
    fn from((reader, consumer): (&'a mut Choice<A, B>, &'a mut C)) -> Self {
        match reader {
            Choice::First(r) => Self::First(A::Session::from((r, consumer))),
            Choice::Second(r) => Self::Second(B::Session::from((r, consumer))),
        }
    }
}

impl<A: VisitServicePort, B: VisitServicePort> VisitServicePort for Choice<A, B> {
    fn visit(&mut self, request: VisitRequest<'_>, symbols: &mut Symbols) -> Result<(), WalkError> {
        match self {
            Self::First(r) => r.visit(request, symbols),
            Self::Second(r) => r.visit(request, symbols),
        }
    }
}

pub(crate) fn cells() -> impl ryo_language::Cells + Send + Sync + Clone + 'static {
    ryo_relations::cells::factory::new(instrumentation::Off)
}
