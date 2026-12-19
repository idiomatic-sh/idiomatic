//! Measuring-vocabulary literals for the `refusal` port.

/// Measuring point recorded around [`super::interface::RefusalOutboundPort::refusal`].
pub(crate) const REFUSAL_EXPLAIN_POINT: &[u8] = b"refusal.explain";

/// Outcome recorded when a refusal had no source span.
pub(crate) const REFUSAL_UNSPANNED_OUTCOME: &[u8] = b"unspanned";
