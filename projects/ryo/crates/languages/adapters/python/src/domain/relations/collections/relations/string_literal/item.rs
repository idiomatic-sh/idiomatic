//! The `string_literal` relation of the language: every string, f-string and t-string, its parts joined as the library decoded them;
//! one that interpolates has the unknown value of an interpolated string. A bytes `Constant` is no string, and the format spec of an
//! interpolation is part of its f-string. The name `__import__(..)` or `importlib.import_module(..)` loads is an import specifier.

use crate::domain::literal_facts::interface::WriteLiteralFacts as _;

use crate::domain::keyed_rows::interface::PrepareLexical;

use crate::domain::relations::types::PythonFile;

/// Reads the `string-literal` rows of one Python file from its syntax tree.
pub(crate) struct StringLiteralItem<I>(core::marker::PhantomData<I>);

// The engine fills `string-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    StringLiteralItem<I> => ryo_language::StringLiteral, file('f, PythonFile<'f, I>) readers(readers: PrepareLexical) |file, words, rows| {
        readers.prepare_lexical((&mut *file).into());
        file.literals.string_literal_rows(&file.syntax, &file.model.lexical.scope_of, &mut file.buffers.text, words, rows);
    }
}
