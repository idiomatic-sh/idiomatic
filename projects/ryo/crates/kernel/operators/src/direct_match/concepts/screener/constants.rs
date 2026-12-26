//! Named constants and instrumentation point labels for `screener`.

/// Per-kind bit flag: subtree may contain an active clause root.
pub(crate) const KF_DESCEND: u8 = 1;
/// Per-kind bit flag: kind has at least one active clause root.
pub(crate) const KF_ACTIVE: u8 = 2;
/// Per-kind bit flag: cache `TokenSelection::All` on root nodes of this kind.
pub(crate) const KF_CACHE_TOKS: u8 = 4;

/// Instrumentation point label for file-guard screening.
pub(super) const POINT_FILE_GUARDS: &str =
    "ryo_operators::direct_match::concepts::screener::service.file_guards";
/// Instrumentation point label for literal pre-parse screening.
pub(super) const POINT_LITERAL: &str =
    "ryo_operators::direct_match::concepts::screener::service.literal";
/// Instrumentation point label for regex pre-parse screening.
pub(super) const POINT_REGEX: &str =
    "ryo_operators::direct_match::concepts::screener::service.regex";
/// Instrumentation point label for base-admit merge.
pub(super) const POINT_ADMIT: &str =
    "ryo_operators::direct_match::concepts::screener::service.admit";
/// Instrumentation point label for active table preparation.
pub(super) const POINT_PREPARE: &str =
    "ryo_operators::direct_match::concepts::screener::service.prepare";
/// Instrumentation point label for exclude table preparation.
pub(super) const POINT_PREPARE_EXCLUDE: &str =
    "ryo_operators::direct_match::concepts::screener::service.prepare_exclude";
