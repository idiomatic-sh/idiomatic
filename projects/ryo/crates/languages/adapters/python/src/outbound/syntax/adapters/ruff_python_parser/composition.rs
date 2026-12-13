//! Bind the native parser passes once, sharing the field projector across both writers.
//! The existing `RuffPasses` point names remain stable for recordings and replay manifests.

use super::adapter::SyntaxRuffPythonParserAdapter;
use super::annotation::service::AnnotationService;
use super::declaration::service::DeclarationService;
use super::embedded::service::EmbeddedService;
use super::future::service::FutureImportsService;
use super::lexical::service::LexicalService;
use super::options::service::{ModuleOptions, OptionsService};
use super::scopes::service::ScopeService;
use super::walk::service::{WalkParts, WalkService};
use super::writer::service::ModuleWriterService;
use crate::domain::node::interface::{NodeIdentity, NodeTraversal};
use crate::domain::node_fields::interface::NodeFields;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::settings::parser_settings::value::PythonParserSettings;
use ryo_language::Instruments;
use std::sync::Arc;

/// Select the configured Python target for the native parser.
pub(crate) fn parser<I>(
    settings: PythonParserSettings,
    instruments: I,
    fields: impl NodeFields + Send + Sync,
    nodes: impl NodeTraversal + NodeIdentity + Clone + Send + Sync,
) -> impl SyntaxPort<I>
where
    I: Instruments,
{
    with_options(
        OptionsService::new(settings, instruments.clone()),
        instruments,
        fields,
        nodes,
    )
}

/// Assemble the adapter with the selected source mode and version policy.
pub(super) fn with_options<I>(
    options: impl ModuleOptions + Send + Sync,
    instruments: I,
    fields: impl NodeFields + Send + Sync,
    nodes: impl NodeTraversal + NodeIdentity + Clone + Send + Sync,
) -> impl SyntaxPort<I>
where
    I: Instruments,
{
    let node_fields = Arc::new(fields);
    let parts = WalkParts {
        options,
        future: FutureImportsService::new(instruments.clone()),
        lexical: LexicalService::new(instruments.clone()),
        declarations: DeclarationService::new(
            ScopeService::new(instruments.clone()),
            instruments.clone(),
        ),
        annotations: AnnotationService::new(instruments.clone()),
        writer: ModuleWriterService::new(
            nodes.clone(),
            Arc::clone(&node_fields),
            instruments.clone(),
        ),
        embedded: EmbeddedService::new(nodes.clone(), node_fields, instruments.clone()),
        nodes,
    };
    SyntaxRuffPythonParserAdapter::new(WalkService::new(parts, instruments.clone()), instruments)
}
