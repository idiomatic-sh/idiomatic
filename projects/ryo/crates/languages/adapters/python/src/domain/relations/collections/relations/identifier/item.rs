//! Emit parser-normalized spelling without changing lossless source tokens.
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::interface::WriteNodeServicePort as _;
use ryo_language::Identifier;

/// Python lexical identifier occurrences.
pub(super) struct IdentifierItem<I, W, V> {
    /// Worker recorder.
    instruments: I,
    /// Worker identifier writer.
    writer: W,
    /// Selected dictionary operations.
    spelling: V,
}
impl<I, W, V> IdentifierItem<I, W, V> {
    /// Bind the selected identifier writer.
    pub(super) const fn new(instruments: I, writer: W, spelling: V) -> Self {
        Self {
            instruments,
            writer,
            spelling,
        }
    }
}
ryo_language::fills! {
    IdentifierItem<I, W: NodeServicePort,V:NameBatchServicePort> => Identifier, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            W::Writer::from((&owner.writer,&owner.spelling,rows)).identifier_rows(&file.syntax,words);
        }
}
