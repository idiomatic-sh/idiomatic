//! Observe worker operations and provider requests, including refused relations.
#![cfg(test)]
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::BoundObservationPlace;
use crate::prepare::types::Demand;
use crate::prepare::types::FrontierPlace;
use crate::prepare::types::HostedNumber;
use crate::prepare::types::InputNumber;
use crate::relation_fill::interface::RelationFillServicePort;
use crate::run::types::FactRows;
use crate::run::types::FieldWords;
use crate::run::types::HeldRows;
use crate::run::types::NativeExtent;
use crate::run::types::RunPhase;
use crate::run::types::TextCarriage;
use crate::steps::types::RelationInput;
use crate::test_tables::{Store, TestTable};
use crate::test_worker::FixtureFill;
use crate::test_worker::Inputs;
use crate::worker_write::interface::WorkerWriteServicePort;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::FileColumns;
use std::cell::{Cell, RefCell};

pub(crate) enum Supply {
    All,
    Refuse(RelationInput),
    /// Materialize one length per spelling through the actual worker's writer.
    WriteLengths {
        shape: Shape,
        words: Vec<TextId>,
    },
}
/// Observe actual reads of external populations without changing the worker or backing tables.
pub(crate) struct Observed<'a, Tree> {
    pub input: &'a mut Inputs<Tree>,
    pub reads: RefCell<Vec<u32>>,
    pub fills: Vec<u32>,
    pub supply: Supply,
    pub external: Cell<usize>,
}

/// Retain the real write capability and dictionary for the duration of the request.
pub(crate) struct ObservedFill<'a, T, W> {
    input: &'a mut T,
    writer: W,
    symbols: &'a mut Dictionary,
}
impl<'a, T, W> From<(&'a mut T, W, &'a mut Dictionary)> for ObservedFill<'a, T, W> {
    fn from((input, writer, symbols): (&'a mut T, W, &'a mut Dictionary)) -> Self {
        Self {
            input,
            writer,
            symbols,
        }
    }
}

impl<Tree: TreeReadServicePort, W: WorkerWriteServicePort<Store = Store>> RelationFillServicePort
    for ObservedFill<'_, Observed<'_, Tree>, W>
{
    fn fill(mut self, relation: RelationInput, demand: &Demand) -> Result<(), OperatorFault> {
        self.input.fills.push(relation.into());
        if let Supply::WriteLengths { shape, words } = &self.input.supply {
            let prepared = self.writer.prepare(shape);
            let mut writer = self.writer.write(&prepared, words.len().into());
            for id in words {
                let text = <&[u8]>::from(TextBytes::from(&self.symbols[*id]));
                writer.row(&[u64::try_from(text.len()).expect("small fixture").into()]);
            }
            let slot = usize::try_from(u32::from(relation)).expect("fixture relation");
            self.input.input.tables[slot] = writer.finish();
        }
        FixtureFill(self.input.input).fill(relation, demand)
    }
}
impl<Tree: TreeReadServicePort> PlanInputsServicePort<Store> for Observed<'_, Tree> {
    type Fill<'fill, W>
        = ObservedFill<'fill, Self, W>
    where
        Self: 'fill,
        W: WorkerWriteServicePort<Store = Store> + 'fill;

    type TreeReader = Tree::Lookup;
    fn facts(&self, relation: RelationInput) -> FactRows<TestTable> {
        self.reads.borrow_mut().push(relation.into());
        match self.supply {
            Supply::Refuse(id) if id == relation => FactRows::Refused(OperatorFault::NotRun),
            Supply::All | Supply::Refuse(_) | Supply::WriteLengths { .. } => {
                self.input.facts(relation)
            }
        }
    }
    fn frontier(&self, place: FrontierPlace) -> HeldRows<TestTable> {
        self.external.set(self.external.get() + 1);
        self.input.frontier(place)
    }
    fn observation(&self, place: BoundObservationPlace) -> HeldRows<TestTable> {
        self.external.set(self.external.get() + 1);
        self.input.observation(place)
    }
    fn hosted(&self, number: HostedNumber) -> HeldRows<TestTable> {
        self.external.set(self.external.get() + 1);
        self.input.hosted(number)
    }
    fn supplied(&self, number: InputNumber) -> HeldRows<TestTable> {
        self.external.set(self.external.get() + 1);
        self.input.supplied(number)
    }
    fn tree_reader(&self) -> &Self::TreeReader {
        self.input.tree_reader()
    }
    fn tree(&self) -> &FileColumns {
        self.input.tree()
    }
    fn phase(&self) -> RunPhase<'_> {
        self.input.phase()
    }
    fn kind_words(&self) -> &[CellWord] {
        self.input.kind_words()
    }
    fn field_words(&self) -> FieldWords<'_> {
        self.input.field_words()
    }
    fn native_extent(&self, relation: RelationInput) -> NativeExtent {
        self.input.native_extent(relation)
    }
    fn text_kinds(&self) -> &[TextCarriage] {
        self.input.text_kinds()
    }
}

/// Distinguish the selected observer from the independent matcher and merger recorders.
#[derive(Clone)]
pub(crate) struct ScanRecorder {
    /// Scope selected at worker construction.
    pub(crate) scope: &'static str,
    /// Real observations made by the worker.
    pub(crate) events: Recorder,
}

impl Instruments for ScanRecorder {
    type Start = <Recorder as Instruments>::Start;

    fn enter(&self, point: PointName) -> Self::Start {
        self.events.enter(point)
    }

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.events.measure(point, operation)
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.events.outcome(point, outcome);
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        self.events.leave(start, counts);
    }
}

/// A completed operation count on the worker thread.
#[derive(Debug)]
pub(crate) struct Calls(pub(crate) &'static str, pub(crate) u64);

impl PartialEq<Calls> for Recorder {
    fn eq(&self, other: &Calls) -> bool {
        let snapshot = self.snapshot().expect("all operation scopes closed");
        snapshot
            .threads
            .get(&std::thread::current().id())
            .and_then(|thread| thread.points.get(other.0))
            .map_or(0, |point| point.calls)
            == other.1
    }
}
