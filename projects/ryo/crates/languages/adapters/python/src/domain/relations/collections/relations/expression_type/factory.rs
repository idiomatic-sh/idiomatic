//! Construct the worker's `expression_type` reader.
use super::item::ExpressionTypeItem;
use crate::domain::expression_types::interface::ExpressionTypesServicePort;
use crate::domain::type_facts::interface::TypeFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{ExpressionType, Instruments, KeyedFillItem};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
    types: impl TypeFactsServicePort + Send + Sync + 'static,
) -> impl for<'a> KeyedFillItem<
    Instruments = I,
    Relation = ExpressionType,
    File<'a> = IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: ExpressionTypesServicePort + Send + Sync + 'static,
{
    ExpressionTypeItem::new(instruments, writer, types)
}
