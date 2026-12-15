//! Resolve imported calls and retain their source trace in linked programs and diagnostics.

use super::errors::LinkingError;
use crate::program::types::ImportDeclaration;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryTrace;
use crate::query_tokens::types::QueryTraceSite;
use instrumentation::Instruments;
use std::sync::Arc;

/// Resolves the target module identifier written by an import.
pub(crate) fn source_id(
    source: &QuerySourceId,
    import: &ImportDeclaration,
) -> Result<QuerySourceId, LinkingError> {
    let module = crate::program::service::spelling(&import.module);
    if module.trim().is_empty() {
        let error = crate::ryo_ql_syntax::errors::QueryBundleError::BlankSourceId;
        return Err(located(
            source,
            import.span,
            &[],
            format!("invalid module id: {error}"),
        ));
    }
    Ok(QuerySourceId::from(
        crate::query_tokens::types::QueryView::from(module),
    ))
}

/// Records one source-to-target import location in a diagnostic trace.
pub(crate) fn trace_site(
    source: &QuerySourceId,
    target: &QuerySourceId,
    span: QuerySpan,
) -> QueryTraceSite {
    QueryTraceSite {
        source_id: source.clone(),
        target_id: target.clone(),
        span,
    }
}

/// Builds a link error with its source and import trace.
pub(crate) fn located(
    source_id: &QuerySourceId,
    span: QuerySpan,
    trace: &[QueryTraceSite],
    message: impl std::fmt::Display,
) -> LinkingError {
    LinkingError::Located {
        origin: QueryOrigin {
            source_id: source_id.clone(),
            span,
            trace: QueryTrace {
                sites: trace.into(),
            },
        },
        message: message.to_string().into(),
    }
}

/// Target and complete trace for a call crossing a module boundary.
pub(crate) struct LinkedCall {
    /// Resolved module identity.
    pub target: QuerySourceId,
    /// Import and invocation sites from the root through this call.
    pub trace: Arc<[QueryTraceSite]>,
}

/// Resolve imports for root and nested fragment invocations.
pub(crate) struct CallLinks<'a, I> {
    /// Instruments bound to the caller.
    instruments: &'a I,
}
impl<'a, I: Instruments> CallLinks<'a, I> {
    /// Borrow the checker instruments for call resolution.
    pub(crate) const fn new(instruments: &'a I) -> Self {
        Self { instruments }
    }
    /// Resolve the target once and append the import and call in traversal order.
    pub(crate) fn link_call(
        &self,
        source: &QuerySourceId,
        import: &ImportDeclaration,
        span: QuerySpan,
        parents: &[QueryTraceSite],
    ) -> Result<LinkedCall, LinkingError> {
        let point = concat!(module_path!(), stringify!(::link_call)).into();
        self.instruments.measure(point, || {
            let target = source_id(source, import)?;
            let sites = [
                trace_site(source, &target, import.span),
                trace_site(source, &target, span),
            ];
            let trace: Arc<[QueryTraceSite]> = if parents.is_empty() {
                Arc::new(sites)
            } else {
                parents.iter().cloned().chain(sites).collect()
            };
            Ok(LinkedCall { target, trace })
        })
    }
}
