//! Bind a typed consumer and its deferred fact source for one walked file.
use instrumentation::Off;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, TypedReaderServicePort, VisitServicePort as _,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::VisitRequest;
use ryo_relations::cells::interface::CellsServicePort;
/// Pair a consumer and the current fact provider.
pub(crate) struct Bound<'a, C, F>(pub(crate) &'a mut C, pub(crate) &'a mut F);
impl<'a, C, F> From<(&'a mut C, &'a mut F)> for Bound<'a, C, F> {
    fn from((consumer, facts): (&'a mut C, &'a mut F)) -> Self {
        Self(consumer, facts)
    }
}
/// Open a scoped visit with the supplied consumer.
pub(crate) fn visit<R, C>(
    reader: &mut R,
    req: VisitRequest<'_>,
    symbols: &mut Symbols,
    consumer: &mut C,
) -> Result<(), WalkError>
where
    R: TypedReaderServicePort,
    C: NumberedConsumerServicePort,
{
    R::Session::from((reader, consumer)).visit(req, symbols)
}
/// Select the encoder for the visit fixture.
pub(crate) fn cells() -> impl CellsServicePort + Send + Sync + 'static {
    ryo_relations::cells::factory::new(Off)
}
