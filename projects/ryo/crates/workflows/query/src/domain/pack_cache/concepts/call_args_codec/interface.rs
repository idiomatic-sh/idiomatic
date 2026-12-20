//! Contract for binary wire encoding and decoding of [`OperatorCall`] argument structs.

use super::super::pack_wire::types::{WireBytes, WireOwnedBytes, WireTag};
use crate::domain::pack_cache::types::{
    CallPool, DecodedColumns, DecodedOutputColumns, PackDecodeFault,
};
use instrumentation::Instruments;
use ryo_operators::operands::types::OutputColumn;
use ryo_operators::operator_catalog::types::{
    AsOfArguments, GroupCountArguments, OperatorCall, OrderedDfsArguments, SelectArguments,
    SourceMatchesArguments, SubtreeClassArguments, WorklistArguments,
};
use ryo_table::table::types::ColumnName;

/// Checked codecs for the larger boxed [`OperatorCall`] argument structs.
pub(crate) trait CallArgsCodecServicePort: Send + Sync {
    /// Recorder selected by the composition root.
    type Instruments: Instruments;

    /// Write a slice of [`ColumnName`]s.
    fn enc_cols(&self, encoded: &mut WireOwnedBytes, cols: &[ColumnName]);

    /// Read a vector of [`ColumnName`]s.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on truncated or invalid UTF-8 input.
    fn dec_cols(&self, unread: &mut WireBytes<'_>) -> Result<DecodedColumns, PackDecodeFault>;

    /// Write a slice of [`OutputColumn`]s.
    fn enc_output_cols(&self, encoded: &mut WireOwnedBytes, cols: &[OutputColumn]);

    /// Read a vector of [`OutputColumn`]s.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown tags or truncated input.
    fn dec_output_cols(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<DecodedOutputColumns, PackDecodeFault>;

    /// Encode [`SelectArguments`] for either persisted call pool.
    fn enc_select(&self, encoded: &mut WireOwnedBytes, pool: CallPool, args: &SelectArguments);

    /// Read [`SelectArguments`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on invalid tags, ordinals, or expressions.
    fn dec_select(&self, unread: &mut WireBytes<'_>) -> Result<SelectArguments, PackDecodeFault>;

    /// Write [`SourceMatchesArguments`].
    fn enc_source_matches(&self, encoded: &mut WireOwnedBytes, args: &SourceMatchesArguments);

    /// Read [`SourceMatchesArguments`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on truncated or invalid input.
    fn dec_source_matches(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<SourceMatchesArguments, PackDecodeFault>;

    /// Write [`WorklistArguments`].
    fn enc_worklist(&self, encoded: &mut WireOwnedBytes, args: &WorklistArguments);

    /// Read [`WorklistArguments`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on truncated or invalid input.
    fn dec_worklist(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<WorklistArguments, PackDecodeFault>;

    /// Write [`SubtreeClassArguments`].
    fn enc_subtree_class(&self, encoded: &mut WireOwnedBytes, args: &SubtreeClassArguments);

    /// Read [`SubtreeClassArguments`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on truncated or invalid input.
    fn dec_subtree_class(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<SubtreeClassArguments, PackDecodeFault>;

    /// Write [`AsOfArguments`].
    fn enc_as_of(&self, encoded: &mut WireOwnedBytes, args: &AsOfArguments);

    /// Read [`AsOfArguments`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown bound tags or truncated input.
    fn dec_as_of(&self, unread: &mut WireBytes<'_>) -> Result<AsOfArguments, PackDecodeFault>;

    /// Write [`OrderedDfsArguments`].
    fn enc_ordered_dfs(&self, encoded: &mut WireOwnedBytes, args: &OrderedDfsArguments);

    /// Read [`OrderedDfsArguments`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on truncated or invalid input.
    fn dec_ordered_dfs(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<OrderedDfsArguments, PackDecodeFault>;

    /// Write [`GroupCountArguments`].
    fn enc_group_count(&self, encoded: &mut WireOwnedBytes, args: &GroupCountArguments);

    /// Read [`GroupCountArguments`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown tags or truncated input.
    fn dec_group_count(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<GroupCountArguments, PackDecodeFault>;

    /// Write group, text, and span [`OperatorCall`] variants (tags `12..=22`).
    fn enc_misc_call(&self, encoded: &mut WireOwnedBytes, call: &OperatorCall);

    /// Read group, text, and span [`OperatorCall`] variants given leading tag `12..=22`.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown tags or truncated input.
    fn dec_misc_call(
        &self,
        tag: WireTag,
        unread: &mut WireBytes<'_>,
    ) -> Result<OperatorCall, PackDecodeFault>;
}
