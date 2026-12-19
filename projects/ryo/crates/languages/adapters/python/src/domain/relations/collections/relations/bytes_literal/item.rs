//! Optional decoded bytes; source spelling is never parsed by this reader.
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::literal_facts::interface::LiteralProjectionServicePort as _;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::ModelPart;
use crate::domain::model_view::types::PythonFile;
use ryo_language::BytesLiteral;
use std::sync::Arc;

/// Optional reader for original byte-string occurrences.
pub(super) struct BytesLiteralItem<I, M, W> {
    /// Semantic stages selected by the provider.
    view: Arc<M>,
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<M, I, W> BytesLiteralItem<I, M, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(view: Arc<M>, instruments: I, writer: W) -> Self {
        Self {
            view,
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    BytesLiteralItem<I,M: ModelViewServicePort, W: LiteralFactsServicePort> => BytesLiteral, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            owner.view.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
            W::Projection::from((&owner.writer,rows)).bytes_literal_rows(&file.syntax, &file.model.lexical.scope_of, &mut file.buffers.text, words);
        }
}
