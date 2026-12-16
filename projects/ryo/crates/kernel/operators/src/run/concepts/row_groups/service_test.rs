//! Verify distinct hashing for one-column projections.
use super::service::ODD_K_64;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::{
    DistinctRows, GroupHash, GroupIndex, Groups, Occurrence,
};
use ryo_table::table::schema::ColumnNumber;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::RowHit;
use ryo_table::table::types::{CellWord, DirectSlice, RowNumber};

#[derive(Clone, Copy)]
struct SliceColumn<'a>(&'a [CellWord]);

impl ColumnRead for SliceColumn<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0
            .get(usize::try_from(u32::from(row)).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or_else(|| u64::MAX.into())
    }

    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Contiguous(self.0)
    }
}

#[test]
fn single_column_distinct_bijection_distinguishes_upper_32_bits() {
    assert_eq!(ODD_K_64 & 1, 1, "bijective multiplier must be odd");
    let words = [
        CellWord::from(0x0000_0001_0000_0042_u64),
        CellWord::from(0x0000_0002_0000_0042_u64),
        CellWord::from(0x0000_0001_0000_0042_u64),
    ];
    let col = SliceColumn(&words);
    let kit = Recorder::default();
    let kernels = super::factory::new(kit.clone());
    let mut keys = DistinctRows::default();
    assert_eq!(
        kernels.first(&mut keys, &[col], RowNumber::from(0)),
        Occurrence::First
    );
    assert!(
        kernels.first(&mut keys, &[col], RowNumber::from(1)) == Occurrence::First,
        "distinct upper 32 bits must never collide in 1-col DistinctRows"
    );
    assert_eq!(
        kernels.first(&mut keys, &[col], RowNumber::from(2)),
        Occurrence::Repeated
    );
    let mut out = Vec::new();

    let first_rows = kernels.first_rows(
        &mut keys,
        &[col],
        [0_u32, 1, 2].into_iter().map(RowNumber::from),
        &mut out,
    );
    assert_eq!(first_rows, [RowNumber::from(0), RowNumber::from(1)]);
    assert_eq!(out, vec![RowNumber::from(0), RowNumber::from(1)]);
    let snapshot = kit.snapshot().expect("duplicate removal closed");
    let measured = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::row_groups::service::first_rows"];
    assert_eq!(measured.calls, 1);
    assert_eq!(measured.counts["rows_out"], 2);
    assert_eq!(
        kernels.first_rows(&mut keys, &[col], std::iter::empty(), &mut out),
        []
    );
    assert_eq!(out, Vec::<RowNumber>::new());
    let empty_snapshot = kit.snapshot().expect("empty input closed");
    let empty_measurement = &empty_snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::row_groups::service::first_rows"];
    assert_eq!(empty_measurement.calls, 2);
    assert_eq!(empty_measurement.counts["rows_out"], 2);
}

#[test]
fn encounter_order_and_collisions_preserve_the_original_row() {
    let kit = Recorder::default();
    let service = super::factory::new(kit.clone());
    check_observer(&service);
    check(&service);
    let snapshot = kit.snapshot().expect("group observer closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::row_groups::service::first_rows"];
    assert_eq!(point.calls, 2);
}

fn check_observer(service: &impl ObservationServicePort<Kit = Recorder>) {
    assert!(
        service
            .operation_observer()
            .snapshot()
            .unwrap()
            .threads
            .is_empty()
    );
}
fn check(service: &impl RowGroupsServicePort) {
    let words = [
        CellWord::from(0_u64),
        CellWord::from(1_u64),
        CellWord::from(0_u64),
    ];
    let columns = [SliceColumn(&words)];
    let mut groups = Groups::<usize>::default();
    let zero = RowNumber::from(0);
    let one = RowNumber::from(1);
    let two = RowNumber::from(2);
    assert_eq!(service.row_hash(&columns, zero), GroupHash(0));
    assert_eq!(
        service.row_hash(&columns, one),
        GroupHash(ODD_K_64.rotate_left(26))
    );
    assert_eq!(service.position(&mut groups, &columns, zero), GroupIndex(0));
    assert_eq!(service.position(&mut groups, &columns, one), GroupIndex(1));
    assert_eq!(service.position(&mut groups, &columns, two), GroupIndex(0));
    *service.data(&mut groups, GroupIndex(0)).unwrap() = 17;
    assert_eq!(service.data(&mut groups, GroupIndex(0)), Ok(&mut 17));
    assert_eq!(
        service.data(&mut groups, GroupIndex(2)),
        Err(OperatorFault::NotRun)
    );
    let mut collisions = Groups::<()>::default();
    let hash = GroupHash(99);
    assert_eq!(
        service.position_hashed(&mut collisions, &columns, zero, hash),
        GroupIndex(0)
    );
    assert_eq!(
        service.position_hashed(&mut collisions, &columns, one, hash),
        GroupIndex(1)
    );
    assert_eq!(
        service.position_hashed(&mut collisions, &columns, two, hash),
        GroupIndex(0)
    );

    let mut keys = DistinctRows::default();
    assert_eq!(service.first(&mut keys, &columns, zero), Occurrence::First);
    assert_eq!(
        service.first(&mut keys, &columns, two),
        Occurrence::Repeated
    );
    assert_eq!(
        service.membership(&keys, &columns, &columns, two),
        RowHit::Hit
    );
    assert_eq!(
        service.membership(&keys, &columns, &columns, one),
        RowHit::Miss
    );
    keys.clear();
    let fields = [&words[..]];
    let active = [0.into()];
    assert_eq!(
        service.first_output_fields(&mut keys, &fields, &active, zero),
        Occurrence::First
    );
    assert_eq!(
        service.first_output_fields(&mut keys, &fields, &active, two),
        Occurrence::Repeated
    );
    let mut output = Vec::new();
    assert_eq!(
        service.first_rows(
            &mut keys,
            &columns,
            [two, one, zero].into_iter(),
            &mut output
        ),
        [two, one]
    );
    assert_eq!(
        service.first_rows(&mut keys, &columns, [zero, two].into_iter(), &mut output),
        [zero]
    );
}

/// Use the selected rows unchanged or deliberately limit projection at the sink.
#[derive(Clone, Copy)]
pub(crate) enum Projection {
    All,
    FirstTwo,
}

/// Operation counts are shared by the worker clones of a single installed test policy.
#[derive(Default)]
pub(crate) struct GroupCalls {
    pub(crate) first: AtomicUsize,
    pub(crate) first_output_fields: AtomicUsize,
    pub(crate) first_rows: AtomicUsize,
    pub(crate) membership: AtomicUsize,
    pub(crate) position: AtomicUsize,
    pub(crate) data: AtomicUsize,
}

#[derive(Clone)]
struct TracedGroups<G> {
    inner: G,
    calls: Arc<GroupCalls>,
    projection: Projection,
}

pub(crate) fn traced(
    projection: Projection,
) -> (
    impl RowGroupsServicePort + Clone + Send + Sync,
    Arc<GroupCalls>,
) {
    let calls = Arc::new(GroupCalls::default());
    (
        TracedGroups {
            inner: super::factory::new(Off),
            calls: Arc::clone(&calls),
            projection,
        },
        calls,
    )
}
impl<G: RowGroupsServicePort> ObservationServicePort for TracedGroups<G> {
    type Kit = G::Kit;
    fn operation_observer(&self) -> &Self::Kit {
        self.inner.operation_observer()
    }
}
impl<G: RowGroupsServicePort> RowGroupsServicePort for TracedGroups<G> {
    fn first_rows<'out>(
        &self,
        keys: &mut DistinctRows,
        columns: &[impl ColumnRead],
        input: impl Iterator<Item = RowNumber>,
        output: &'out mut Vec<RowNumber>,
    ) -> &'out [RowNumber] {
        let _prior = self.calls.first_rows.fetch_add(1, Ordering::Relaxed);
        let rows = self.inner.first_rows(keys, columns, input, output);
        match self.projection {
            Projection::All => rows,
            Projection::FirstTwo => {
                assert_eq!(rows.len(), 4);
                &rows[..2]
            }
        }
    }
    fn position<T>(
        &self,
        groups: &mut Groups<T>,
        columns: &[impl ColumnRead],
        row: RowNumber,
    ) -> GroupIndex
    where
        T: Default,
    {
        let _prior = self.calls.position.fetch_add(1, Ordering::Relaxed);
        self.inner.position(groups, columns, row)
    }
    fn position_hashed<T>(
        &self,
        groups: &mut Groups<T>,
        columns: &[impl ColumnRead],
        row: RowNumber,
        hash: GroupHash,
    ) -> GroupIndex
    where
        T: Default,
    {
        self.inner.position_hashed(groups, columns, row, hash)
    }
    fn data<'a, T>(
        &self,
        groups: &'a mut Groups<T>,
        ordinal: GroupIndex,
    ) -> Result<&'a mut T, OperatorFault> {
        let _prior = self.calls.data.fetch_add(1, Ordering::Relaxed);
        self.inner.data(groups, ordinal)
    }
    fn row_hash(&self, columns: &[impl ColumnRead], row: RowNumber) -> GroupHash {
        self.inner.row_hash(columns, row)
    }
    fn membership(
        &self,
        keys: &DistinctRows,
        stored: &[impl ColumnRead],
        probe: &[impl ColumnRead],
        row: RowNumber,
    ) -> RowHit {
        let _prior = self.calls.membership.fetch_add(1, Ordering::Relaxed);
        self.inner.membership(keys, stored, probe, row)
    }
    fn first(
        &self,
        keys: &mut DistinctRows,
        columns: &[impl ColumnRead],
        row: RowNumber,
    ) -> Occurrence {
        let _prior = self.calls.first.fetch_add(1, Ordering::Relaxed);
        self.inner.first(keys, columns, row)
    }
    fn first_output_fields<C>(
        &self,
        keys: &mut DistinctRows,
        fields: &[C],
        active: &[ColumnNumber],
        row: RowNumber,
    ) -> Occurrence
    where
        C: AsRef<[CellWord]>,
    {
        let _prior = self
            .calls
            .first_output_fields
            .fetch_add(1, Ordering::Relaxed);
        self.inner.first_output_fields(keys, fields, active, row)
    }
}
