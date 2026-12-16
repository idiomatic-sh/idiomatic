//! Speculative pattern evaluation.
/// Maximum anchor posting-list count evaluated eagerly inside the stop policy to kill rules early.
/// Larger anchors remain `Pending*` until demanded in `try_materialize`, avoiding wasted scans on dead rules.
pub(crate) const LAZY_STOP_ANCHOR_LIMIT: usize = 64;
