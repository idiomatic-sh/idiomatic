//! Write through the worker's exclusive borrow and record successful map installations.
use super::interface::WritePolicyServicePort;
use crate::run::constants::ROWS_IN;
use crate::run::types::OperatorsPoint;
use crate::worker_write::interface::WorkerWriteServicePort;
use crate::worker_write::types::WordBindingSlot;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, PackedColumn, RowCount, WordBinding, WordMap};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// A long-lived selection or one exclusive loan backed by that selection.
pub(super) struct WritePolicyService<I, Loan = ()> {
    /// Selected worker recorder.
    instruments: I,
    /// The store is available only for the lifetime of a write loan.
    loan: Loan,
}
impl<I: Instruments> WritePolicyService<I> {
    /// Bind the recorder before any table is lent.
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            instruments,
            loan: (),
        }
    }
}
impl<I: Instruments> WritePolicyServicePort for WritePolicyService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.instruments
    }
    type Writer<'a, S>
        = WritePolicyService<&'a I, &'a mut S>
    where
        Self: 'a,
        S: Tables + 'a;
}
impl<'a, S: Tables, W: WritePolicyServicePort> From<(&'a W, &'a mut S)>
    for WritePolicyService<&'a W::Kit, &'a mut S>
{
    fn from((owner, loan): (&'a W, &'a mut S)) -> Self {
        Self {
            instruments: owner.observer(),
            loan,
        }
    }
}
impl<'loan, S: Tables, I: Instruments> WorkerWriteServicePort
    for WritePolicyService<&'loan I, &'loan mut S>
{
    type Store = S;
    fn prepare(&mut self, shape: &Shape) -> S::Prepared {
        S::prepare(self.loan, shape)
    }
    fn write(&mut self, shape: &S::Prepared, room: RowCount) -> S::Writer {
        S::write(self.loan, shape, room)
    }
    fn write_filled(&mut self, shape: &S::Prepared) -> S::Filler {
        S::write_filled(self.loan, shape)
    }
    fn write_answers(&mut self, shape: &S::Prepared, room: RowCount) -> S::AnswerWriter {
        S::write_answers(self.loan, shape, room)
    }
    fn release(&mut self, table: S::Table) {
        S::release(self.loan, table);
    }
    fn population(
        &mut self,
        shape: &S::Prepared,
        packed: &[&S::Packed],
    ) -> Result<S::Table, TableError> {
        S::population(self.loan, shape, packed)
    }
    fn raw<'t>(
        &self,
        slot: &'t S::Validated,
    ) -> impl TableColumns + Copy + 't + use<'loan, 't, S, I>
    where
        S: 't,
    {
        S::raw(self.loan, slot)
    }
    fn bound(&self, slot: &S::Validated) -> S::Table {
        S::bound(self.loan, slot)
    }
    fn reborrow(&mut self) -> impl WorkerWriteServicePort<Store = S> + '_ {
        WritePolicyService {
            instruments: self.instruments,
            loan: &mut *self.loan,
        }
    }
    fn word_slot<'a>(self, slot: &'a S::Validated) -> WordBindingSlot<impl FnOnce(WordMap) + 'a>
    where
        S: 'a,
        Self: 'a,
    {
        let store = self.loan;
        let instruments = self.instruments;
        match store.words_bound(slot) {
            WordBinding::Bound => WordBindingSlot::Bound,
            WordBinding::Unbound => {
                // Only the vacant slot can publish. Dropping the loan leaves the slot unbound.
                WordBindingSlot::Vacant(move |map| {
                    let rows = store.raw(slot).rows();
                    let input = MeasurementCount {
                        name: ROWS_IN.into(),
                        value: u64::try_from(usize::from(rows)).unwrap_or(u64::MAX).into(),
                    };
                    instruments.measure_with_counts(
                        OperatorsPoint::WorkerWords.into(),
                        &[input],
                        || {
                            store.bind_words(slot, map);
                        },
                    );
                })
            }
        }
    }
    fn columns<'t>(
        &self,
        table: &'t S::Table,
    ) -> impl TableColumns + Copy + 't + use<'loan, 't, S, I>
    where
        S: 't,
    {
        S::columns(self.loan, table)
    }
    fn pack(
        &mut self,
        table: &S::Table,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<S::Packed, TableError> {
        S::pack(self.loan, table, origin, columns)
    }
}
