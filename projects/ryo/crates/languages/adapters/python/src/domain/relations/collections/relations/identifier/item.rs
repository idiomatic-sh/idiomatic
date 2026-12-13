//! Emit parser-normalized spelling without changing lossless source tokens.
use crate::domain::node::interface::{Node as _, WriteNode as _};
use crate::domain::node::service::NodeService;
use crate::domain::relations::types::PythonFile;

/// Python lexical identifier occurrences.
pub(crate) struct IdentifierItem<I>(core::marker::PhantomData<I>);

// The engine fills `identifier` from the walked file: every row of the file, once.
ryo_language::fills! {
    IdentifierItem<I> => ryo_language::Identifier, file('f, PythonFile<'f, I>) |file, words, rows, kit| {
        NodeService.writer(kit).identifier_rows(&file.syntax, words, rows);
    }
}
