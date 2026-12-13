//! Emit optional primitive-literal properties from parser-owned payloads.

use crate::domain::literal_facts::interface::{LiteralFacts as _, WriteLiteralFacts as _};
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::relations::types::PythonFile;

/// The optional Python primitive-literal reader.
pub(crate) struct LiteralPropertiesItem<I>(core::marker::PhantomData<I>);

// The engine fills `literal-properties` from the walked file: every row of the file, once.
ryo_language::fills! {
    LiteralPropertiesItem<I> => ryo_language::LiteralProperties, file('f, PythonFile<'f, I>) |file, words, rows, kit| {
        LiteralFactsService.writer(kit).literal_properties_rows(&file.syntax, &mut file.model.words.get_mut().fixed, words, rows);
    }
}
