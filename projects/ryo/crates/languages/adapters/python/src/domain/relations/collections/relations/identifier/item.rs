//! Emit parser-normalized spelling without changing lossless source tokens.
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::{NodeServicePort as _, WriteNode as _};
use crate::domain::node::service::NodeService;

/// Python lexical identifier occurrences.
pub(crate) struct IdentifierItem<I>(core::marker::PhantomData<I>);

// The engine fills `identifier` from the walked file: every row of the file, once.
ryo_language::fills! {
    IdentifierItem<I> => ryo_language::Identifier, walk(PythonWalk<I>) |file, words, rows, kit| {
        NodeService.writer(kit).identifier_rows(&file.syntax, words, rows);
    }
}
