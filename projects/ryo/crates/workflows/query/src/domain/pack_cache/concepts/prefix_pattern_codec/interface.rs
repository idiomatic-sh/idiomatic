//! Contract for binary wire encoding and decoding of [`TreePatternSnapshot`] and prefix conditions.

use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use crate::domain::pack_cache::types::{DecodedSnapshotWords, PackDecodeFault};
use instrumentation::Instruments;
use ryo_operators::snapshot::schema::{PrefixConditionSnapshot, SnapshotWord, TreePatternSnapshot};

/// Binary wire codec for [`TreePatternSnapshot`] and nested prefix conditions.
pub(crate) trait PrefixPatternCodecServicePort: Send + Sync {
    /// Recorder selected by the composition root.
    type Instruments: Instruments;

    /// Write a slice of [`SnapshotWord`]s.
    fn enc_words(&self, encoded: &mut WireOwnedBytes, words: &[SnapshotWord]);

    /// Read a vector of [`SnapshotWord`]s.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on truncated input.
    fn dec_words(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<DecodedSnapshotWords, PackDecodeFault>;

    /// Write the node kinds and condition for a single-node matcher.
    fn enc_node_filter(
        &self,
        encoded: &mut WireOwnedBytes,
        kinds: &[SnapshotWord],
        condition: &PrefixConditionSnapshot,
    );

    /// Read [`PrefixConditionSnapshot`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown tags, excessive depth, or truncated input.
    fn dec_cond(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PrefixConditionSnapshot, PackDecodeFault>;

    /// Write [`TreePatternSnapshot`].
    fn enc_tree_pattern(&self, encoded: &mut WireOwnedBytes, pat: &TreePatternSnapshot);

    /// Read [`TreePatternSnapshot`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown tags, excessive depth, or truncated input.
    fn dec_tree_pattern(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<TreePatternSnapshot, PackDecodeFault>;
}
