//! Measurement for the declaration resolver.

use instrumentation::{PointName, point_literal};

/// Resolve explicit and linked named schemas for one query.
pub(super) const POINT_DECLARATIONS: PointName = point_literal(b"validate.declarations");
