//! Composition for TOML unit tests.
use crate::domain::documents::{
    interface::{Documents, VisitDocument},
    types::{Header, Keyness},
};
use crate::domain::file_view::{
    service::FileViewService,
    types::{TomlScratch, TomlSyntax},
};
use crate::domain::syntax::types::Kind;
use crate::fixtures::contract::QuietKit;
use ryo_language::Position;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// The provider's parser and readers, bound to the fixture kit.
pub(crate) fn walk()
-> impl ryo_language::walk::interface::WalkUseCase<Instruments = QuietKit, Scratch = TomlScratch> {
    crate::build_walk(QuietKit)
}

/// The production file reader for tests of individual components.
pub(crate) const fn view() -> FileViewService<QuietKit, ryo_language::CellsService> {
    FileViewService::new(QuietKit, ryo_language::CellsService)
}

/// Bind the production parser to the same fixture kit as the file reader.
pub(crate) fn parser() -> impl crate::outbound::syntax::interface::SyntaxPort<QuietKit> {
    crate::outbound::syntax::factory::toml_parser(
        QuietKit,
        view(),
        ryo_language::SourceTextService::owned(QuietKit),
    )
}

/// Count real document traversals made through the selected reader.
pub(crate) struct CountedReader<R> {
    /// Production reader under observation.
    pub(crate) reader: R,
    /// Visits reached through this reader.
    pub(crate) calls: Arc<AtomicUsize>,
}
impl<R: Documents> Documents for CountedReader<R> {
    fn keyness(&self, kind: Kind) -> Keyness {
        self.reader.keyness(kind)
    }
}
impl<R: VisitDocument> VisitDocument for CountedReader<R> {
    fn visit_document<D>(
        &self,
        tree: &TomlSyntax<'_, impl ryo_language::Instruments>,
        root: Position,
        document: &mut D,
        open: impl FnMut(&mut D, Header) -> Option<Position>,
        pair: impl FnMut(&mut D, Position, Position),
    ) {
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        self.reader.visit_document(tree, root, document, open, pair);
    }
}
