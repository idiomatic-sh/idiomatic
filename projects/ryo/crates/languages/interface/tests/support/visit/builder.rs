//! Bind a typed consumer and its deferred fact source for one walked file.
use instrumentation::Off;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, TypedReaderServicePort, VisitServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::VisitRequest;
use ryo_relations::cells::interface::CellsServicePort;
pub(crate) struct Bound<'a, C, F>(pub(crate) &'a mut C, pub(crate) &'a mut F);
impl<'a, C, F> From<(&'a mut C, &'a mut F)> for Bound<'a, C, F> {
    fn from((consumer, facts): (&'a mut C, &'a mut F)) -> Self {
        Self(consumer, facts)
    }
}
pub(crate) fn visit<R: TypedReaderServicePort, C: NumberedConsumerServicePort>(
    reader: &mut R,
    req: VisitRequest<'_>,
    symbols: &mut Symbols,
    consumer: &mut C,
) -> Result<(), WalkError> {
    R::Session::from((reader, consumer)).visit(req, symbols)
}
pub(crate) fn cells() -> impl CellsServicePort + Send + Sync + 'static {
    ryo_relations::cells::factory::new(Off)
}
