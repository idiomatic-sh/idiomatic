//! Optional decoded bytes; source spelling is never parsed by this reader.

use crate::domain::literal_facts::interface::{LiteralFacts as _, WriteLiteralFacts as _};
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::model_view::interface::BuildModel as _;
use crate::domain::model_view::types::ModelPart;
use crate::domain::relations::types::PythonFile;

/// Optional reader for original byte-string occurrences.
pub(crate) struct BytesLiteralItem<I>(core::marker::PhantomData<I>);

// The engine fills `bytes-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    BytesLiteralItem<I> => ryo_language::BytesLiteral, file('f, PythonFile<'f, I>) |file, words, rows, kit| {
        file.builder.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
        LiteralFactsService.writer(kit).bytes_literal_rows(&file.syntax, &file.model.lexical.scope_of, &mut file.buffers.text, words, rows);
    }
}
