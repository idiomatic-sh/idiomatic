//! Builds the manifest reading adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

/// The `gomod` manifest reading adapter: the manifests of Go, `go.mod` and `go.work`, read by the line grammar `cmd/go` reads them with.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn gomod<I>(
    instruments: I,
    literals: impl crate::domain::literals::interface::Literals + Send + Sync,
) -> impl crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapters::gomod::adapter::ManifestReadingGomodAdapter {
        literals,
        instruments,
    }
}
