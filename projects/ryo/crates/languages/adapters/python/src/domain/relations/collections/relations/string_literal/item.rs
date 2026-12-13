//! The `string_literal` relation of the language: every string, f-string and t-string, its parts joined as the library decoded them;
//! one that interpolates has the unknown value of an interpolated string. A bytes `Constant` is no string, and the format spec of an
//! interpolation is part of its f-string. The name `__import__(..)` or `importlib.import_module(..)` loads is an import specifier.

use crate::domain::literal_facts::interface::{LiteralFacts as _, WriteLiteralFacts as _};
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::model_view::interface::BuildModel as _;
use crate::domain::model_view::types::ModelPart;
use crate::domain::relations::types::PythonFile;

/// Reads the `string-literal` rows of one Python file from its syntax tree.
pub(crate) struct StringLiteralItem<I>(core::marker::PhantomData<I>);

// The engine fills `string-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    StringLiteralItem<I> => ryo_language::StringLiteral, file('f, PythonFile<'f, I>) |file, words, rows, kit| {
        file.builder.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
        LiteralFactsService.writer(kit).string_literal_rows(&file.syntax, &file.model.lexical.scope_of, &mut file.buffers.text, words, rows);
    }
}
