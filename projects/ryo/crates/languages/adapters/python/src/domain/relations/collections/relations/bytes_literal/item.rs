//! Optional decoded bytes; source spelling is never parsed by this reader.

use crate::domain::literal_facts::interface::WriteLiteralFacts as _;

use crate::domain::keyed_rows::interface::PrepareLexical;

use crate::domain::relations::types::PythonFile;

/// Optional reader for original byte-string occurrences.
pub(crate) struct BytesLiteralItem<I>(core::marker::PhantomData<I>);

// The engine fills `bytes-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    BytesLiteralItem<I> => ryo_language::BytesLiteral, file('f, PythonFile<'f, I>) readers(readers: PrepareLexical) |file, words, rows| {
        readers.prepare_lexical((&mut *file).into());
        file.literals.bytes_literal_rows(&file.syntax, &file.model.lexical.scope_of, &mut file.buffers.text, words, rows);
    }
}
