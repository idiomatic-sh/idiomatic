//! Construct the worker's `inherits` reader.
use super::item::InheritsItem;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::name_facts::interface::NameSyntaxServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Inherits;
use ryo_language::Instruments;
use ryo_language::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    names: impl NameSyntaxServicePort + Send + Sync + 'static,
    scope: impl ModelLexicalServicePort + Send + Sync + 'static,
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
) -> impl for<'a> KeyedFillBindingServicePort<
    Instruments = I,
    Relation = Inherits,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    InheritsItem::new(names, scope, spelling, instruments, nodes)
}
