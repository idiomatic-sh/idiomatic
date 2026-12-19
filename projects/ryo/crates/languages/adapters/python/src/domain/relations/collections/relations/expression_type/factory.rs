//! Construct the worker's `expression_type` reader.
use super::item::ExpressionTypeItem;
use crate::domain::expression_types::interface::ExpressionTypesServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::type_facts::interface::TypeFactsServicePort;
use ryo_language::ExpressionType;
use ryo_language::Instruments;
use ryo_language::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
    types: impl TypeFactsServicePort + Send + Sync + 'static,
) -> impl for<'a> KeyedFillBindingServicePort<
    Instruments = I,
    Relation = ExpressionType,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: ExpressionTypesServicePort + Send + Sync + 'static,
{
    ExpressionTypeItem::new(instruments, writer, types)
}
