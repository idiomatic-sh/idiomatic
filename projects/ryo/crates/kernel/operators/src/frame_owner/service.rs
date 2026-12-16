//! Publish request seeds and dictionary bindings on the caller-selected frame.

use super::interface::FrameOwnerServicePort;
use super::types::{FrameLoan, FrameView};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::run::concepts::request_seed::interface::RequestSeedServicePort;
use crate::run::constants::ROWS_IN;
use crate::run::types::{FileBuffers, OperatorsPoint};
use crate::steps::types::PlanNodeId;
use instrumentation::{Instruments, MeasurementCount};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::WordMap;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::borrow::{Borrow, BorrowMut};

/// Worker-local store and retained data with the selected publication recorder.
pub(super) struct FrameOwnerService<S: Tables, I> {
    /// The frame selected at construction.
    frame: FileBuffers<S>,
    /// Recorder for successful publications.
    instruments: I,
}
impl<S: Tables, I: Instruments> FrameOwnerService<S, I> {
    /// Retain the selected store for this worker's lifetime.
    pub(super) fn new(frame: FileBuffers<S>, instruments: I) -> Self {
        Self { frame, instruments }
    }
}
impl<S: Tables, I: Instruments> ObservationServicePort for FrameOwnerService<S, I> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<S: Tables, I: Instruments> FrameOwnerServicePort for FrameOwnerService<S, I> {
    type Store = S;
    fn view(&self) -> FrameView<'_, S> {
        FrameView::from(&self.frame)
    }
    fn lend(&mut self) -> FrameLoan<'_, S> {
        FrameLoan::from(&mut self.frame)
    }
}
impl<S: Tables, I> Borrow<FileBuffers<S>> for FrameOwnerService<S, I> {
    fn borrow(&self) -> &FileBuffers<S> {
        &self.frame
    }
}
impl<S: Tables, I> BorrowMut<FileBuffers<S>> for FrameOwnerService<S, I> {
    fn borrow_mut(&mut self) -> &mut FileBuffers<S> {
        &mut self.frame
    }
}
impl<S: Tables, I: Instruments> RequestSeedServicePort for &mut FrameOwnerService<S, I> {
    type Store = S;
    fn publish(self, node: PlanNodeId, value: S::Table) {
        let worker = self;
        let rows = worker.frame.store.read(&value).rows();
        let input = MeasurementCount {
            name: ROWS_IN.into(),
            value: u64::try_from(usize::from(rows)).unwrap_or(u64::MAX).into(),
        };
        worker.instruments.measure_with_counts(
            OperatorsPoint::WorkerFrame.into(),
            &[input],
            || {
                (&mut worker.frame).publish(node, value);
            },
        );
    }
    fn publish_words(self, slot: &S::Validated, map: WordMap) {
        let rows = self.frame.store.raw(slot).rows();
        let input = MeasurementCount {
            name: ROWS_IN.into(),
            value: u64::try_from(usize::from(rows)).unwrap_or(u64::MAX).into(),
        };
        self.instruments
            .measure_with_counts(OperatorsPoint::WorkerWords.into(), &[input], || {
                (&mut self.frame).publish_words(slot, map);
            });
    }
}
