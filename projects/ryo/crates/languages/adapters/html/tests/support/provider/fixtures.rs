//! Capture numbered file deliveries in tests that need no rows.
use ryo_language::author::concepts::symbol_table::types::Symbols;

use ryo_language::connection::concepts::{
    facts::interface::FileFactsServicePort,
    typed_reader::{
        interface::{ConsumeServicePort, NumberedConsumerServicePort, VisitServicePort as _},
        types::NumberedFile,
    },
    walk_engine::interface::NumberedReaderServicePort,
};
use ryo_language::connection::{errors::WalkError, types::VisitRequest};

/// Capture the file and symbols for a fixture that needs no deferred fills.
pub(crate) trait Observe: NumberedReaderServicePort + Sized {
    /// Call the observer while the delivered file is borrowed.
    fn visit(
        &mut self,
        request: VisitRequest<'_>,
        symbols: &mut Symbols,
        callback: &mut impl FnMut(NumberedFile<'_>, &mut Symbols),
    ) -> Result<(), WalkError> {
        let mut receiver = Observer(Some(callback));
        Self::Session::from((self, &mut receiver)).visit(request, symbols)?;
        assert!(receiver.0.is_none(), "expected one HTML file delivery");
        Ok(())
    }
}
impl<R: NumberedReaderServicePort> Observe for R {}
/// Captures the callback for this visit.
struct Observer<C>(Option<C>);
/// One invocation with active facts.
struct Observing<'a, C>(&'a mut Option<C>);
impl<C: FnMut(NumberedFile<'_>, &mut Symbols)> NumberedConsumerServicePort for Observer<C> {
    type Session<'a, F: FileFactsServicePort + 'a>
        = Observing<'a, C>
    where
        Self: 'a;
}
impl<'a, C, F> From<(&'a mut Observer<C>, &'a mut F)> for Observing<'a, C> {
    fn from((observer, _): (&'a mut Observer<C>, &'a mut F)) -> Self {
        Self(&mut observer.0)
    }
}
impl<C: FnMut(NumberedFile<'_>, &mut Symbols)> ConsumeServicePort for Observing<'_, C> {
    fn consume(self, file: NumberedFile<'_>, symbols: &mut Symbols) {
        assert!(self.0.is_some(), "duplicate HTML file delivery");
        if let Some(mut callback) = self.0.take() {
            callback(file, symbols);
        }
    }
}
