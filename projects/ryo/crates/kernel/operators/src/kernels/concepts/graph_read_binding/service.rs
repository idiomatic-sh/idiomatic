//! Physical graph reads deduplicate columns within each source loan.
use super::interface::{GraphReadBindingServicePort, GraphReaderServicePort};
use super::types::{GraphBuffers, GraphInput, GraphKeys, GraphRequest};
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::ColumnName;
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
impl<I: Instruments> ObservationServicePort for GraphReadBindingService<I> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.kit
    }
}

impl<I: Instruments> GraphReadBindingServicePort for GraphReadBindingService<I> {
    type Reader<'a, 'r: 'a, T: TableColumnsServicePort + 'r>
        = GraphReaderService<'a, 'r, I, T>
    where
        Self: 'a;
}

/// A single borrow of the source and key buffers.
pub(super) struct GraphReaderService<'a, 'r, I, T> {
    /// Recorder selected with the graph binding.
    kit: &'a I,
    /// Active input table.
    source: &'r T,
    /// Caller-provided partition storage.
    buffers: GraphBuffers<'a>,
}

impl<'a, 'r, I: Instruments, T: TableColumnsServicePort>
    From<(&'a GraphReadBindingService<I>, &'r T, GraphBuffers<'a>)>
    for GraphReaderService<'a, 'r, I, T>
{
    fn from(
        (binding, source, buffers): (&'a GraphReadBindingService<I>, &'r T, GraphBuffers<'a>),
    ) -> Self {
        Self::new(binding.operation_observer(), source, buffers)
    }
}

impl<'a, 'r, I: Instruments, T: TableColumnsServicePort> GraphReaderService<'a, 'r, I, T> {
    /// Bind the physical source and reusable key storage for one scan.
    pub(super) const fn new(kit: &'a I, source: &'r T, buffers: GraphBuffers<'a>) -> Self {
        Self {
            kit,
            source,
            buffers,
        }
    }
}

/// Resolve a typed column while retaining its name and shape on failure.
fn ordinal(shape: &Shape, name: &ColumnName) -> Result<ColumnNumber, TableError> {
    ColumnNumber::try_from((shape, name.as_ref().into())).map_err(|_missing| {
        TableError::NoSuchColumn {
            name: name.clone(),
            shape: shape.clone(),
        }
    })
}

impl<'r, I: Instruments, T: TableColumnsServicePort> GraphReaderServicePort
    for GraphReaderService<'_, 'r, I, T>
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
                        positions.push(ordinal(shape, name)?);
                    }
                    kinds.extend(positions.iter().map(|&column| source.kind(column)));
                    positions.as_slice()
                }
                GraphBuffers::Components => &[],
            };
            let origin = ordinal(shape, start)?;
            let destination = ordinal(shape, end)?;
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
            let mut opened = OpenedColumns::default();
            Ok(GraphInput {
                origin: source.open_column(&mut opened, origin),
                destination: source.open_column(&mut opened, destination),
                keys: GraphKeys(source.bind_columns(&mut opened, positions)),
                endpoints,
            })
        })
    }
}
