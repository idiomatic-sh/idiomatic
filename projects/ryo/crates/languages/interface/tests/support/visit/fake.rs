//! Fail immediately if a refused walk reaches its consumer.
use crate::visit_fixture::Bound;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use ryo_language::connection::concepts::typed_reader::interface::{
    ConsumeServicePort, NumberedConsumerServicePort as NumberedConsumer,
};
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
/// No-op consumer for refusal visits that must never invoke `consume`.
pub(crate) struct NeverConsume;
impl NumberedConsumer for NeverConsume {
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<F: FactSource> ConsumeServicePort for Bound<'_, NeverConsume, F> {
    fn consume(self, _: NumberedFile<'_>, _: &mut Symbols) {
        let Bound(_, _) = self;
        panic!("refused walk must not invoke consumer");
    }
}
