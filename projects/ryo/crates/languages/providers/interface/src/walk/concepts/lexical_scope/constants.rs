//! Static item-key tags emitted for primary and additional lexical declarations.

/// Item key emitted for a symbol's primary declaration span.
pub(super) const PRIMARY_DECL: &str = "primary";

/// Item key emitted for a symbol's additional declaration or re-declaration spans.
pub(super) const ADDITIONAL_DECL: &str = "additional";

/// Instrumentation point name for `LexicalScopeService::query`.
pub(super) const QUERY_POINT: &str =
    "ryo_language::walk::concepts::lexical_scope::service::LexicalScopeService.query";
