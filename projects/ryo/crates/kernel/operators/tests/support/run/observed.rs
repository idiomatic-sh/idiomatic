//! Observe actual requests made to a file provider; optionally refuse a named relation.
#![cfg(test)]
use crate::OperatorFault;
pub(crate) enum Supply {
    All,
    Refuse(crate::RelationInput),
}
/// Observe actual reads of external populations without changing the worker or backing tables.
pub(crate) struct Observed<'a, Tree> {
    pub input: &'a mut crate::test_worker::Inputs<Tree>,
    pub reads: std::cell::RefCell<Vec<u32>>,
    pub fills: Vec<u32>,
    pub supply: Supply,
    pub external: std::cell::Cell<usize>,
}

impl<Tree: ryo_tree::tree_read::interface::TreeReadServicePort>
    crate::PlanInputs<crate::test_tables::Store> for Observed<'_, Tree>
{
    type Instruments = instrumentation::Off;
    type TreeReader = Tree::Lookup;
    fn facts(
        &self,
        relation: crate::RelationInput,
    ) -> crate::FactRows<crate::test_tables::TestTable> {
        self.reads.borrow_mut().push(relation.into());
        match self.supply {
            Supply::Refuse(id) if id == relation => crate::FactRows::Refused(OperatorFault::NotRun),
            Supply::All | Supply::Refuse(_) => self.input.facts(relation),
        }
    }
    fn fill(
        &mut self,
        relation: crate::RelationInput,
        demand: &crate::Demand,
        buffers: &mut crate::FileBuffers<crate::test_tables::Store>,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<(), OperatorFault> {
        self.fills.push(relation.into());
        self.input.fill(relation, demand, buffers, symbols)
    }
    fn frontier(
        &self,
        place: crate::FrontierPlace,
    ) -> crate::HeldRows<crate::test_tables::TestTable> {
        self.external.set(self.external.get() + 1);
        self.input.frontier(place)
    }
    fn observation(
        &self,
        place: crate::BoundObservationPlace,
    ) -> crate::HeldRows<crate::test_tables::TestTable> {
        self.external.set(self.external.get() + 1);
        self.input.observation(place)
    }
    fn hosted(
        &self,
        number: crate::HostedNumber,
    ) -> crate::HeldRows<crate::test_tables::TestTable> {
        self.external.set(self.external.get() + 1);
        self.input.hosted(number)
    }
    fn supplied(
        &self,
        number: crate::InputNumber,
    ) -> crate::HeldRows<crate::test_tables::TestTable> {
        self.external.set(self.external.get() + 1);
        self.input.supplied(number)
    }
    fn tree_reader(&self) -> &Self::TreeReader {
        self.input.tree_reader()
    }
    fn tree(&self) -> &ryo_tree::tree_read::types::FileColumns {
        self.input.tree()
    }
    fn phase(&self) -> crate::RunPhase<'_> {
        self.input.phase()
    }
    fn kind_words(&self) -> &[ryo_table::table::types::CellWord] {
        self.input.kind_words()
    }
    fn field_words(&self) -> crate::FieldWords<'_> {
        self.input.field_words()
    }
    fn native_extent(&self, relation: crate::RelationInput) -> crate::NativeExtent {
        self.input.native_extent(relation)
    }
    fn text_kinds(&self) -> &[crate::TextCarriage] {
        self.input.text_kinds()
    }
}
