//! Operations for answer rows.
use crate::tables::concepts::answer_writer::interface::AnswerWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;

use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowCount;

/// Allocate located answer rows for publication.
pub(crate) trait AnswerRowsServicePort {
    /// Published rows readable on any thread.
    type Answers: StoredReadServicePort + Send + Sync + 'static;
    /// Builder associated with this answer representation.
    type Writer: AnswerWriterServicePort<Table = Self::Answers>;
    /// Start an independent empty batch with room for at least the requested rows.
    fn open(&self, shape: &Shape, room: RowCount) -> Self::Writer;
}
