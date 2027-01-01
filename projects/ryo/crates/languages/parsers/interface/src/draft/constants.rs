//! Internal sentinel and instrumentation point constants for the draft AST arena.

use super::types::DraftLink;
use crate::tree::schema::NO_NODE;

/// Sentinel [`DraftLink`] indicating no linked child, sibling, or pending root.
pub(super) const NO_DRAFT_LINK: DraftLink = DraftLink(NO_NODE);

/// Instrumentation point name for [`super::service::DraftService`] arena flattening.
pub(super) const FLATTEN_ARENA_POINT: &str =
    "ryo_parser::draft::service::DraftService.flatten_arena";

/// Instrumentation point name for [`super::service::DraftService`] bottom-up span propagation.
pub(super) const PROPAGATE_SPANS_POINT: &str =
    "ryo_parser::draft::service::DraftService.propagate_arena_spans";

/// Instrumentation point name for [`super::service::DraftService`] draft node updates.
pub(super) const UPDATE_NODE_POINT: &str =
    "ryo_parser::draft::service::DraftService.update_draft_node";
