//! Profiling point constants for the arena-backed lexical scope service.

/// Profiling point recorded when opening a per-file lexical scope session.
pub(super) const OPEN_POINT: &str =
    "ryo_operators::lexical_scope::service::LexicalScopeService.open";

/// Profiling point recorded when answering lexical scope and binding queries.
pub(super) const QUERY_POINT: &str =
    "ryo_operators::lexical_scope::service::LexicalScopeService.query";
