//! Contract for binary wire encoding and decoding of primitive operator, table, and relation types.

use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use crate::outbound::load::adapters::programs::types::PackDecodeFault;
use crate::outbound::load::types::PackFrameFault;
use instrumentation::Instruments;
use ryo_operators::compare::types::{
    Comparator, Function, PlanConstant, PlanExpression, SourceAlias,
};
use ryo_operators::operands::types::ExistsMark;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, Count};
use ryo_tree::tree_read::types::Presence;

/// Binary wire codec for primitive operator, table, and relation types.
pub(crate) trait OperatorCodecServicePort: Send + Sync {
    /// Recorder selected by the composition root.
    type Instruments: Instruments;

    /// Write a [`StepNumber`].
    fn enc_step(&self, encoded: &mut WireOwnedBytes, step: StepNumber);

    /// Read a [`StepNumber`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on truncated input or out-of-range ordinals.
    fn dec_step(&self, unread: &mut WireBytes<'_>) -> Result<StepNumber, PackDecodeFault>;

    /// Write a [`Count`].
    fn enc_count(&self, encoded: &mut WireOwnedBytes, count: Count);

    /// Read a [`Count`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on truncated input or out-of-range counts.
    fn dec_count(&self, unread: &mut WireBytes<'_>) -> Result<Count, PackDecodeFault>;

    /// Write a [`Presence`] flag.
    fn enc_presence(&self, encoded: &mut WireOwnedBytes, flag: Presence);

    /// Read a [`Presence`] flag.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on unknown tags or truncated input.
    fn dec_presence(&self, unread: &mut WireBytes<'_>) -> Result<Presence, PackDecodeFault>;

    /// Write a [`CellKind`].
    fn enc_cell_kind(&self, encoded: &mut WireOwnedBytes, kind: CellKind);

    /// Read a [`CellKind`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on unknown tags or truncated input.
    fn dec_cell_kind(&self, unread: &mut WireBytes<'_>) -> Result<CellKind, PackDecodeFault>;

    /// Write the ordered shape pool for a prepared plan.
    fn enc_shapes(&self, encoded: &mut WireOwnedBytes, shapes: &[Shape]);

    /// Write a [`Shape`].
    fn enc_shape(&self, encoded: &mut WireOwnedBytes, shape: &Shape);

    /// Read a [`Shape`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on invalid column names, kinds, or truncated input.
    fn dec_shape(&self, unread: &mut WireBytes<'_>) -> Result<Shape, PackDecodeFault>;

    /// Write a [`Relation`] by dense catalog ordinal.
    ///
    /// # Errors
    ///
    /// Returns [`PackFrameFault::InvalidOrdinal`] if the catalog ordinal does not fit in 16 bits
    /// or fails round-trip verification.
    fn enc_relation(
        &self,
        encoded: &mut WireOwnedBytes,
        relation: Relation,
    ) -> Result<(), PackFrameFault>;

    /// Read a [`Relation`] with bounds-checked catalog lookup.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on truncated input or unknown ordinals.
    fn dec_relation(&self, unread: &mut WireBytes<'_>) -> Result<Relation, PackDecodeFault>;

    /// Write a [`Comparator`].
    fn enc_comparator(&self, encoded: &mut WireOwnedBytes, op: Comparator);

    /// Read a [`Comparator`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on unknown tags or truncated input.
    fn dec_comparator(&self, unread: &mut WireBytes<'_>) -> Result<Comparator, PackDecodeFault>;

    /// Write a [`Function`].
    fn enc_function(&self, encoded: &mut WireOwnedBytes, func: Function);

    /// Read a [`Function`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on unknown tags or truncated input.
    fn dec_function(&self, unread: &mut WireBytes<'_>) -> Result<Function, PackDecodeFault>;

    /// Write an [`OperatorName`].
    fn enc_operator_name(&self, encoded: &mut WireOwnedBytes, name: OperatorName);

    /// Read an [`OperatorName`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on unknown tags or truncated input.
    fn dec_operator_name(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<OperatorName, PackDecodeFault>;

    /// Write an [`ExistsMark`].
    fn enc_exists_mark(&self, encoded: &mut WireOwnedBytes, mark: ExistsMark);

    /// Read an [`ExistsMark`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on unknown tags or truncated input.
    fn dec_exists_mark(&self, unread: &mut WireBytes<'_>) -> Result<ExistsMark, PackDecodeFault>;

    /// Write an [`OperatorFault`].
    fn enc_fault(&self, encoded: &mut WireOwnedBytes, fault: &OperatorFault);

    /// Read an [`OperatorFault`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown tags or malformed fault fields.
    fn dec_fault(&self, unread: &mut WireBytes<'_>) -> Result<OperatorFault, PackDecodeFault>;

    /// Write a [`PlanConstant`].
    fn enc_constant(&self, encoded: &mut WireOwnedBytes, constant: &PlanConstant);

    /// Read a [`PlanConstant`] with bounded nesting depth.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on excessive depth, unknown tags, or truncated input.
    fn dec_constant(&self, unread: &mut WireBytes<'_>) -> Result<PlanConstant, PackDecodeFault>;

    /// Write a [`SourceAlias`].
    fn enc_alias(&self, encoded: &mut WireOwnedBytes, alias: &SourceAlias);

    /// Read a [`SourceAlias`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on unknown tags or truncated input.
    fn dec_alias(&self, unread: &mut WireBytes<'_>) -> Result<SourceAlias, PackDecodeFault>;

    /// Write a [`PlanExpression`].
    fn enc_expr(&self, encoded: &mut WireOwnedBytes, expr: &PlanExpression);

    /// Read a [`PlanExpression`] with bounded nesting depth.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on excessive depth, unknown tags, or truncated input.
    fn dec_expr(&self, unread: &mut WireBytes<'_>) -> Result<PlanExpression, PackDecodeFault>;
}
