//! Construct the standard format spec component for one worker.

use crate::types::{PythonSemantics, SemanticProvider};
use ryo_language::Instruments;
/// Build the standard format writer using the linked provider's node selection.
pub(crate) fn new<I, Voc>(
    spelling: Voc,
    nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    instruments: I,
) -> <PythonSemantics as SemanticProvider<I>>::FStrings<Voc>
where
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: Instruments,
{
    crate::domain::standard_format_spec::service::FStringWriter::new(
        spelling,
        nodes,
        crate::domain::spec_facts::service::SpecFactsService::new(nodes, instruments.clone()),
        instruments,
    )
}
