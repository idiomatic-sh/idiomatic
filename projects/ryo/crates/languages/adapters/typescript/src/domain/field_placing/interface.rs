//! Contract for child placement and grammar clauses during numbered field classification.
use super::types::OperatorChild;
use crate::domain::fields::types::{
    ChildFamily, ChildIndex, Field, KindRole, Ordinal, Returning, Setting, Sharing, Standing,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ryo_language::Instruments as InstrumentsPort;

/// Placement and grammar clause helpers over `ChildFamily`.
pub(crate) trait FieldPlacingServicePort: Clone + Send + Sync + 'static {
    /// Recorder supplied by the worker.
    type Instruments: InstrumentsPort;

    /// Whether `child` is held aside (`Aside`) or ordered among siblings (`Placed`).
    fn setting(&self, child: Kind) -> Setting;
    /// Ordinal and lastness of `at` among placed node children.
    fn place(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Standing;
    /// Role of `at` by its placed ordinal in `roles`, clamping to the last role.
    fn placed_nth(&self, family: &ChildFamily<'_>, at: ChildIndex, roles: &[Field]) -> Field;
    /// Resolve the child's role from the parser's ordered clause starts.
    fn by_clause(&self, family: &ChildFamily<'_>, at: ChildIndex, initial: Field) -> Field;
    /// Whether all node children share `at`'s start offset.
    fn sharing(&self, family: &ChildFamily<'_>, at: ChildIndex) -> Sharing;
    /// Role at `ordinal` in `roles`, clamping to the last entry.
    fn nth(&self, roles: &[Field], ordinal: Ordinal) -> Field;
    /// Whether a type annotation under `holder` is a return type or held type.
    fn returning(&self, holder: Node) -> Returning;
    /// Pairs a child `Node` kind with its role.
    fn kinded(&self, node: Node, field: Field) -> KindRole;
    /// Role matched by `child` kind in `kinds`, else `otherwise`.
    fn by_kind(&self, child: Kind, kinds: &[KindRole], otherwise: Field) -> Field;
    /// Index of the operator token for unary/binary/assignment expressions, if any.
    fn operator_of(&self, family: &ChildFamily<'_>) -> OperatorChild;
}
