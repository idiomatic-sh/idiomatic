//! Bind the worker's keyed rows operations.

use super::interface::KeyedRowsServicePort;
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::lookup_path::interface::LookupPathServicePort;
use crate::domain::model_names::interface::FindName;
use crate::domain::model_view::interface::ModelView;
use crate::domain::node::interface::NodeServicePort;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    nodes: impl NodeServicePort + Clone + Send + Sync + 'static,
    facts: impl LexicalFactsServicePort + Clone + Send + Sync + 'static,
    bindings: impl BindingFactsServicePort + Clone + Send + Sync + 'static,
    lookup: impl LookupPathServicePort + Clone + Send + Sync + 'static,
    names: impl FindName + Clone + Send + Sync + 'static,
    view: impl ModelView + Clone + Send + Sync + 'static,
    instruments: impl ryo_language::Instruments,
) -> impl KeyedRowsServicePort + Clone + Send + Sync + 'static {
    super::service::KeyedRowsService::new(nodes, facts, bindings, lookup, names, view, instruments)
}
