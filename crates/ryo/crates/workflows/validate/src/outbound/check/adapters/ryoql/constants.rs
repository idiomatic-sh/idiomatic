//! Measuring point byte spellings for the RyoQL check adapter.

/// Point emitted around `Check::check`.
pub(super) const POINT_CHECK: &[u8] = b"validate.validate.check";

/// Point emitted around `Check::locate`.
pub(super) const POINT_LOCATE: &[u8] = b"validate.validate.locate";

/// Point emitted around `Check::summary`.
pub(super) const POINT_SUMMARY: &[u8] = b"validate.validate.summary";
