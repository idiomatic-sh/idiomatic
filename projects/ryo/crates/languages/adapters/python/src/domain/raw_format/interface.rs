//! The `raw_format` concept's interface.

use super::types::RawSegments;

use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use ryo_language::{Dictionary, RawFormatFieldRow, Rows};

/// Write a complete raw field request.
pub(crate) trait RawFormatServicePort: Send + Sync + 'static {
    /// Node coordinates shared with the traversing reader.
    type Nodes: crate::domain::node::interface::NodeServicePort;

    /// Group fields by literal and preserve segment order and ordinal.
    fn field_rows(
        &self,
        segments: RawSegments<'_>,
        next: impl FnMut(&mut RawSegments<'_>) -> Option<ryo_language::Position>,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl Rows<RawFormatFieldRow>,
    );
}
