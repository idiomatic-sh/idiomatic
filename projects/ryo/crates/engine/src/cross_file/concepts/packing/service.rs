//! Pack retained columns without materializing unrelated cells.
use super::types::{CarryBlock, PackedBlock};
use crate::cross_file::concepts::packing::interface::{
    CarryNumbersServicePort, PackServicePort, PackingServicePort,
};
use instrumentation::Instruments;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, PackedColumn, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// An unbound measuring policy or a packing loan from it.
pub(super) struct PackingService<I, B = ()> {
    /// Recorder or its owning policy.
    policy: I,
    /// Writer and mapping lent to this source only.
    binding: B,
}
impl<I: Instruments> PackingService<I> {
    /// Bind the recorder for the life of this policy.
    pub(super) fn new(instruments: I) -> Self {
        Self {
            policy: instruments,
            binding: (),
        }
    }
}
impl<I: Instruments> PackingServicePort for PackingService<I> {
    type Kit = I;
    fn packing_observer(&self) -> &Self::Kit {
        &self.policy
    }
    type Session<'a, W, N>
        = PackingService<&'a Self, (W, &'a mut N)>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        N: CarryNumbersServicePort + 'a;
}
impl<P, W, N> From<(P, W, N)> for PackingService<P, (W, N)> {
    fn from((policy, store, numbers): (P, W, N)) -> Self {
        Self {
            policy,
            binding: (store, numbers),
        }
    }
}
impl<S: Tables, I: Instruments, W: WorkerWriteServicePort<Store = S>, N: CarryNumbersServicePort>
    PackServicePort<S> for PackingService<&PackingService<I>, (W, &mut N)>
{
    fn carry<'t, B>(
        &mut self,
        home: CellWord,
        blocks: impl IntoIterator<Item = CarryBlock<'t, B, S::Table>>,
    ) -> impl Iterator<Item = Result<PackedBlock<B, S::Packed>, TableError>>
    where
        S::Table: 't,
    {
        let mut remaining = blocks.into_iter().map(move |item| {
            PackServicePort::pack(self, item.table, home, item.retained).map(|packed| PackedBlock {
                block: item.block,
                packed,
            })
        });
        let mut failed = false;
        std::iter::from_fn(move || {
            if failed {
                return None;
            }
            let result = remaining.next()?;
            failed = result.is_err();
            Some(result)
        })
    }
    fn pack(
        &mut self,
        table: &S::Table,
        home: CellWord,
        retained: &[ColumnNumber],
    ) -> Result<S::Packed, TableError> {
        let (store, numbers) = &mut self.binding;
        PackingServicePort::packing_observer(self.policy).measure_result(
            concat!(module_path!(), stringify!(::pack)).into(),
            || {
                let origin = numbers.file(home)?;
                if u64::from(origin) > u64::from(u32::MAX) {
                    return Err(TableError::UnboundFile { file: home });
                }
                let reader = store.columns(table);
                let width = usize::from(reader.width());
                let rows = usize::from(reader.rows());
                let absent = CellWord::from(u64::MAX);
                if rows == 0_usize {
                    let columns = std::iter::repeat_n(absent, width).map(PackedColumn::Constant);
                    return store.pack(table, CellWord::from(0_u64), columns);
                }
                let mut columns = Vec::with_capacity(width);
                columns.resize_with(width, || PackedColumn::Constant(absent));
                for &requested in retained {
                    if let Ok(index) = usize::try_from(u32::from(requested))
                        && let Some(slot) = columns.get_mut(index)
                    {
                        *slot = PackedColumn::Original;
                    }
                }
                for (ordinal, slot) in (0_u32..=u32::MAX).zip(&mut columns) {
                    if !matches!(slot, PackedColumn::Original) {
                        continue;
                    }
                    let column = ColumnNumber::from(ordinal);
                    let kind = reader.kind(column);
                    if matches!(kind, CellKind::Span | CellKind::Number | CellKind::Flag) {
                        continue;
                    }
                    let last =
                        u32::try_from(rows - 1_usize).map_err(|_err| TableError::TooManyRows)?;
                    let cursor = reader.column(column);
                    let ordinals = (0_u32..=last).map(RowNumber::from);
                    if kind == CellKind::File && ordinals.clone().all(|row| cursor.at(row) == home)
                    {
                        *slot = PackedColumn::Constant(origin);
                        continue;
                    }
                    let mut translated = Vec::with_capacity(rows);
                    for row in ordinals {
                        let word = cursor.at(row);
                        let mapped = match kind {
                            _ if word == absent => word,
                            CellKind::File if word == home => origin,
                            CellKind::File => {
                                let file = numbers.file(word)?;
                                if u32::try_from(u64::from(file)).is_err() {
                                    return Err(TableError::UnboundFile { file: word });
                                }
                                file
                            }
                            CellKind::Symbol => {
                                let translated_word =
                                    CarryNumbersServicePort::word(&mut **numbers, word)?;
                                if u32::try_from(u64::from(translated_word)).is_err() {
                                    return Err(TableError::UnboundWord { word });
                                }
                                translated_word
                            }
                            CellKind::Node => {
                                let node = u32::try_from(u64::from(word))
                                    .map_err(|_err| TableError::UnboundNode { node: word })?;
                                let joined =
                                    CellWord::from((u64::from(origin) << 32_u32) | u64::from(node));
                                if joined == absent {
                                    return Err(TableError::UnboundNode { node: word });
                                }
                                joined
                            }
                            CellKind::Span | CellKind::Number | CellKind::Flag => word,
                        };
                        translated.push(mapped);
                    }
                    *slot = PackedColumn::Translated(translated);
                }
                store.pack(table, origin, columns)
            },
        )
    }
}
