//! Resolve imported calls and retain their source trace in linked programs and diagnostics.
use super::errors::LinkingError;
use super::interface::LinkingServicePort;
use super::types::{ImportTarget, LinkedCall};
use crate::linking::schema::ResolvedImport;
use crate::linking::types::ImportSource;
use crate::linking::types::{LinkFailure, LinkRefusal};
use crate::program::types::ImportDeclaration;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryTrace;
use crate::query_tokens::types::QueryTraceSite;
use instrumentation::Instruments;
use std::fmt::Display;
use std::sync::Arc;
/// Resolve imports for root and nested fragment invocations.
pub(super) struct LinkingService<I> {
    /// Instruments bound to the caller.
    instruments: I,
}
impl<I: Instruments> LinkingService<I> {
    /// Borrow the checker instruments for call resolution.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> LinkingServicePort for LinkingService<I> {
    /// Resolve an import once for all validation, binding and expansion phases.
    fn resolve_import(&self, source: &QuerySourceId, import: &ImportDeclaration) -> ImportTarget {
        ImportTarget {
            span: import.span,
            target: ResolvedImport::try_from(ImportSource { source, import })
                .map(|target| target.0),
        }
    }
    /// Append the resolved import and call in traversal order.
    fn link_call(
        &self,
        source: &QuerySourceId,
        import: &ImportTarget,
        span: QuerySpan,
        parents: &[QueryTraceSite],
    ) -> Result<LinkedCall, LinkingError> {
        let point = concat!(module_path!(), stringify!(::link_call)).into();
        self.instruments.measure(point, || {
            let target = import.target.clone()?;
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

/// Records one source-to-target import location in a diagnostic trace.
fn trace_site(source: &QuerySourceId, target: &QuerySourceId, span: QuerySpan) -> QueryTraceSite {
    QueryTraceSite {
        source_id: source.clone(),
        target_id: target.clone(),
        span,
    }
}

/// Builds a link error with its source and import trace.
impl<T: Display> From<LinkRefusal<'_, T>> for LinkFailure {
    fn from(
        LinkRefusal {
            source_id,
            span,
            trace,
            message,
        }: LinkRefusal<'_, T>,
    ) -> Self {
        Self(LinkingError::Located {
            origin: QueryOrigin {
                source_id: source_id.clone(),
                span,
                trace: QueryTrace {
                    sites: trace.into(),
                },
            },
            message: message.to_string().into(),
        })
    }
}
