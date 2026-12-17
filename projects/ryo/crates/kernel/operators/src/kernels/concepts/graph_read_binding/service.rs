//! Physical graph reads deduplicate columns within each source loan.
use super::interface::{GraphReadBindingServicePort, GraphReaderServicePort};
use super::schema::GraphColumn;
use super::types::{GraphBuffers, GraphInput, GraphKeys, GraphRequest};
use crate::kernels::concepts::columns::schema::BoundCursors;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;

use instrumentation::Instruments;
use ryo_table::table::errors::TableError;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Immutable reader policy shared across table loans.
#[derive(Clone)]
pub(super) struct GraphReadBindingService<I> {
    /// Times the complete index construction.
    kit: I,
}

impl<I: Instruments> GraphReadBindingService<I> {
    /// Keep the caller-selected recorder for every graph.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}
impl<I: Instruments> GraphReadBindingServicePort for GraphReadBindingService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.kit
    }
    type Reader<'a, 'r: 'a, T: TableColumnsServicePort + 'r>
        = GraphReaderService<'a, 'r, Self, T>
    where
        Self: 'a;
}

/// A single borrow of the source and key buffers.
pub(super) struct GraphReaderService<'a, 'r, G: GraphReadBindingServicePort, T> {
    /// Recorder selected with the graph binding.
    kit: &'a G::Kit,
    /// Active input table.
    source: &'r T,
    /// Caller-provided partition storage.
    buffers: GraphBuffers<'a>,
}

impl<'a, 'r, G: GraphReadBindingServicePort, T: TableColumnsServicePort>
    From<(&'a G, &'r T, GraphBuffers<'a>)> for GraphReaderService<'a, 'r, G, T>
{
    fn from((binding, source, buffers): (&'a G, &'r T, GraphBuffers<'a>)) -> Self {
        Self::new(binding.observer(), source, buffers)
    }
}

impl<'a, 'r, I: Instruments, G: GraphReadBindingServicePort<Kit = I>, T: TableColumnsServicePort>
    GraphReaderService<'a, 'r, G, T>
{
    /// Bind the physical source and reusable key storage for one scan.
    pub(super) const fn new(kit: &'a I, source: &'r T, buffers: GraphBuffers<'a>) -> Self {
        Self {
            kit,
            source,
            buffers,
        }
    }
}

impl<'r, I: Instruments, T: TableColumnsServicePort> GraphReaderServicePort
    for GraphReaderService<'_, 'r, GraphReadBindingService<I>, T>
{
    type Cursor = T::Cursor<'r>;
    fn read(self, request: GraphRequest<'_>) -> Result<GraphInput<Self::Cursor>, TableError> {
        let Self {
            kit,
            source,
            buffers,
        } = self;
        kit.measure(concat!(module_path!(), stringify!(::read)).into(), || {
            let GraphRequest {
                shape,
                start,
                end,
                partitions,
            } = request;
            let components = matches!(buffers, GraphBuffers::Components);
            let positions = match buffers {
                GraphBuffers::Index { positions, kinds } => {
                    for name in partitions {
                        positions.push(GraphColumn::try_from((shape, name))?.into());
                    }
                    kinds.extend(positions.iter().map(|&column| source.kind(column)));
                    positions.as_slice()
                }
                GraphBuffers::Components => &[],
            };
            let origin = GraphColumn::try_from((shape, start))?.into();
            let destination = GraphColumn::try_from((shape, end))?.into();
            let endpoints = [source.kind(origin), source.kind(destination)];
            if components && endpoints[0] != endpoints[1] {
                return Err(TableError::ShapesDiffer);
            }
            if components
                && usize::from(source.rows())
                    .checked_sub(1)
                    .is_some_and(|last| u32::try_from(last).is_err())
            {
                return Err(TableError::TooManyRows);
            }
            let mut inline = [
                origin,
                destination,
                origin,
                origin,
                origin,
                origin,
                origin,
                origin,
            ];
            let mut overflow = Vec::new();
            let total = 2 + positions.len();
            let all_columns = if let Some(prefix) = inline.get_mut(..total) {
                if let Some(tail) = prefix.get_mut(2..) {
                    tail.copy_from_slice(positions);
                }
                &*prefix
            } else {
                overflow.reserve_exact(total);
                overflow.push(origin);
                overflow.push(destination);
                overflow.extend_from_slice(positions);
                overflow.as_slice()
            };
            let bound = source.bind_columns(all_columns);
            let [origin_cursor, destination_cursor, rest @ ..] = bound.as_ref() else {
                return Err(TableError::ShapesDiffer);
            };
            Ok(GraphInput {
                origin: *origin_cursor,
                destination: *destination_cursor,
                keys: GraphKeys::from(BoundCursors::from(rest)),
                endpoints,
            })
        })
    }
}
