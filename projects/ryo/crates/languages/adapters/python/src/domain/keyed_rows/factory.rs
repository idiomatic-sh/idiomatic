//! Bind the worker's keyed rows operations.
use super::interface::KeyedRowsServicePort;
use super::service::KeyedRowsService;
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::lookup_path::interface::LookupPathServicePort;
use crate::domain::model_names::interface::FindNameServicePort;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;
use std::sync::Arc;

/// Construct the reader once for all files handled by the worker.
pub(crate) fn new(
    nodes: impl NodeServicePort + Send + Sync + 'static,
    facts: Arc<impl LexicalFactsServicePort + Send + Sync + 'static>,
    bindings: Arc<impl BindingFactsServicePort + Send + Sync + 'static>,
    lookup: Arc<impl LookupPathServicePort + Send + Sync + 'static>,
    names: impl FindNameServicePort + Send + Sync + 'static,
    view: Arc<impl ModelViewServicePort + Send + Sync + 'static>,
    instruments: impl Instruments,
) -> impl KeyedRowsServicePort + Send + Sync + 'static {
    KeyedRowsService::new(nodes, facts, bindings, lookup, names, view, instruments)
}
