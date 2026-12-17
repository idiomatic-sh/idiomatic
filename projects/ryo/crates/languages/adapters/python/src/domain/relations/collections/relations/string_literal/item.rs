//! The `string_literal` relation of the language: every string, f-string and t-string, its parts joined as the library decoded them;
//! one that interpolates has the unknown value of an interpolated string. A bytes `Constant` is no string, and the format spec of an
//! interpolation is part of its f-string. The name `__import__(..)` or `importlib.import_module(..)` loads is an import specifier.
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::literal_facts::interface::LiteralProjectionServicePort as _;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::ModelPart;
use crate::domain::model_view::types::PythonFile;
use ryo_language::StringLiteral;
use std::sync::Arc;

/// Reads the `string-literal` rows of one Python file from its syntax tree.
pub(super) struct StringLiteralItem<I, M, W> {
    /// Semantic stages selected by the provider.
    view: Arc<M>,
    /// Worker recorder.
    instruments: I,
    /// Worker projection.
    writer: W,
}

impl<M, I, W> StringLiteralItem<I, M, W> {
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
    StringLiteralItem<I,M: ModelViewServicePort, W: LiteralFactsServicePort> => StringLiteral, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            owner.view.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
            W::Projection::from((&owner.writer,rows)).string_literal_rows(&file.syntax, &file.model.lexical.scope_of, &mut file.buffers.text, words);
        }
}
