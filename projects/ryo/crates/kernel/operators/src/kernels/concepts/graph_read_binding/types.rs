//! Borrowed graph column requests and physical results.
use crate::kernels::concepts::columns::schema::BoundCursors;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ColumnName};

/// Reuse worker storage for partition ordinals and kinds across graph scans.
#[derive(Debug)]
pub enum GraphBuffers<'a> {
    /// Graphs with partitions retain positions and kinds between scans.
    Index {
        /// Physical positions in requested order.
        positions: &'a mut Vec<ColumnNumber>,
        /// Key kinds for output projection.
        kinds: &'a mut Vec<CellKind>,
    },
    /// An unpartitioned cycle stream requires compatible vertex kinds.
    Components,
}

/// Columns required for one reachability or component traversal.
#[derive(Debug)]
pub struct GraphRequest<'a> {
    /// Source table layout.
    pub shape: &'a Shape,
    /// Source vertex column.
    pub start: &'a ColumnName,
    /// Target vertex column.
    pub end: &'a ColumnName,
    /// Grouping columns in declaration order.
    pub partitions: &'a [ColumnName],
}

/// Ordered partition cursors. The default implementation keeps short keys inline.
#[derive(Debug)]
pub struct GraphKeys<C>(pub(crate) BoundCursors<C>);

impl<C> From<Vec<C>> for GraphKeys<C> {
    fn from(keys: Vec<C>) -> Self {
        Self(BoundCursors::Wide(keys))
    }
}

/// Opened cursors borrowing the table independently of any reusable buffers.
#[derive(Debug)]
pub struct GraphInput<C> {
    /// Origin vertex.
    pub origin: C,
    /// Destination vertex.
    pub destination: C,
    /// Partition key cursors.
    pub keys: GraphKeys<C>,
    /// Origin and destination kinds respectively.
    pub endpoints: [CellKind; 2],
}
