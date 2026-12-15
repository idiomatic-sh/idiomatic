//! Operations for answer rows.
use ryo_table::answer_write::interface::AnswerWriteServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;

use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowCount;

/// Allocate located answer rows for publication.
pub(crate) trait AnswerRowsServicePort {
    /// Published rows readable on any thread.
    type Answers: StoredReadServicePort + Send + Sync + 'static;
    /// Builder associated with this answer representation.
    type Writer: AnswerWriteServicePort<Table = Self::Answers>;
    /// Allocate space for located answers using the declared column kinds.
    fn open(&self, shape: &Shape, room: RowCount) -> Self::Writer;
}
