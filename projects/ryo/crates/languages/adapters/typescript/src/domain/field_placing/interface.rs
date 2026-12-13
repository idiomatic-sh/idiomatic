//! Contract for child placement and marker-based sibling queries during numbered field classification.

use crate::domain::fields::types::{
    ChildFamily, ChildIndex, Field, KindRole, Marker, MarkerRole, Ordinal, Precedence, Returning,
    Setting, Sharing, Standing,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;

/// Placement and sibling-marker helpers over `ChildFamily`.
pub(crate) trait FieldPlacing {
    /// Operator lookup on the numbered writer’s worker.
    type Finder<I: ryo_language::Instruments>: FindOperators<Kit = I>;

    /// Whether `child` is held aside (`Aside`) or ordered among siblings (`Placed`).
    fn setting(&self, child: Kind) -> Setting;
    /// Ordinal and lastness of `at` among placed node children.
    fn place(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Standing;
    /// Role of `at` by its placed ordinal in `roles`, clamping to the last role.
    fn placed_nth(&self, family: &ChildFamily<'_>, at: ChildIndex, roles: &[Field]) -> Field;
    /// Whether a token spelled `marker` precedes `at`.
    fn after(&self, family: &ChildFamily<'_>, at: ChildIndex, marker: Marker) -> Precedence;
    /// Count of tokens spelled `marker` preceding `at`.
    fn count_before(&self, family: &ChildFamily<'_>, at: ChildIndex, marker: Marker) -> Ordinal;
    /// Whether all node children share `at`'s start offset.
    fn sharing(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Sharing;
    /// Role at `ordinal` in `roles`, clamping to the last entry.
    fn nth(&self, roles: &[Field], ordinal: Ordinal) -> Field;
    /// Whether a type annotation under `holder` is a return type or held type.
    fn returning(&self, holder: Node) -> Returning;
    /// Pairs a child `Node` kind with its role.
    fn kinded(&self, node: Node, field: Field) -> KindRole;
    /// Pairs a preceding token `Marker` with its role.
    fn marked(&self, marker: Marker, field: Field) -> MarkerRole;
    /// Role matched by `child` kind in `kinds`, else `otherwise`.
    fn by_kind(&self, child: Kind, kinds: &[KindRole], otherwise: Field) -> Field;
    /// Role matched by the first preceding marker in `markers`, else `otherwise`.
    fn by_marker(
        &self,
        family: &ChildFamily<'_>,
        at: ChildIndex,
        markers: &[MarkerRole],
        otherwise: Field,
    ) -> Field;
}

/// Search for the operator among the children of an expression.
pub(crate) trait FindOperators {
    /// Worker recorder.
    type Kit: ryo_language::Instruments;
    /// Bind the selected collaborators once for this worker.
    fn new(instruments: Self::Kit) -> Self;

    /// Index of the operator token for unary/binary/assignment expressions, if any.
    fn operator_of(&self, family: &ChildFamily<'_>) -> Option<ChildIndex>;
}
