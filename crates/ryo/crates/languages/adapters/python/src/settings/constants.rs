//! Canonical parser configuration identities for each supported Python target version.

use ryo_language::ParseConfigurationIdentity;

/// Configuration identity for Python 3.7.
pub(super) const IDENTITY_PY37: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.7");
/// Configuration identity for Python 3.8.
pub(super) const IDENTITY_PY38: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.8");
/// Configuration identity for Python 3.9.
pub(super) const IDENTITY_PY39: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.9");
/// Configuration identity for Python 3.10.
pub(super) const IDENTITY_PY310: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.10");
/// Configuration identity for Python 3.11.
pub(super) const IDENTITY_PY311: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.11");
/// Configuration identity for Python 3.12.
pub(super) const IDENTITY_PY312: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.12");
/// Configuration identity for Python 3.13.
pub(super) const IDENTITY_PY313: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.13");
/// Configuration identity for Python 3.14.
pub(super) const IDENTITY_PY314: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.14");
/// Configuration identity for Python 3.15.
pub(super) const IDENTITY_PY315: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=3.15");
/// Configuration identity for the parser's latest target version.
pub(super) const IDENTITY_LATEST: ParseConfigurationIdentity<'static> =
    ParseConfigurationIdentity::literal(b"python-target=latest");
