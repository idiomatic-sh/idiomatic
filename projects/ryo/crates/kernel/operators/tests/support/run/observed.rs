//! Observe actual requests made to a file provider; optionally refuse a named relation.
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
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::FileColumns;
use std::cell::{Cell, RefCell};

pub(crate) enum Supply {
    All,
    Refuse(RelationInput),
}
/// Observe actual reads of external populations without changing the worker or backing tables.
pub(crate) struct Observed<'a, Tree> {
    pub input: &'a mut Inputs<Tree>,
    pub reads: RefCell<Vec<u32>>,
    pub fills: Vec<u32>,
    pub supply: Supply,
    pub external: Cell<usize>,
}

impl<Tree: TreeReadServicePort> RelationFillServicePort for FixtureFill<'_, Observed<'_, Tree>> {
    fn fill(self, relation: RelationInput, demand: &Demand) -> Result<(), OperatorFault> {
        self.0.fills.push(relation.into());
        FixtureFill(self.0.input).fill(relation, demand)
    }
}
impl<Tree: TreeReadServicePort> PlanInputsServicePort<Store> for Observed<'_, Tree> {
    type Fill<'fill, W>
        = FixtureFill<'fill, Self>
    where
        Self: 'fill,
        W: WorkerWriteServicePort<Store = Store> + 'fill;

    type TreeReader = Tree::Lookup;
    fn facts(&self, relation: RelationInput) -> FactRows<TestTable> {
        self.reads.borrow_mut().push(relation.into());
        match self.supply {
            Supply::Refuse(id) if id == relation => FactRows::Refused(OperatorFault::NotRun),
            Supply::All | Supply::Refuse(_) => self.input.facts(relation),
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
