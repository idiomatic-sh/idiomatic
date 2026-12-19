//! Verify distinct hashing for one-column projections.
use super::interface::RowGroupsServicePort;
use super::service::ODD_K_64;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::project_kernel::interface::ProjectKernelServicePort;
use crate::kernels::concepts::unary_binding::interface::ProjectionBinding;
use crate::kernels::concepts::unary_binding::interface::ProjectionOutput;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort;
use crate::run::concepts::row_groups::schema::{
    DistinctRows, GroupHash, GroupIndex, Groups, Occurrence,
};
use crate::run::service_test::Recording;
use instrumentation::recording::Snapshot;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort;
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
    let service = super::factory::new(kit.clone(), ProjectWriter::default());
    let columns = [col];
    let kernels = project_keys(&service, &columns);
    let mut keys = DistinctRows::default();
    assert_eq!(
        kernels.first(&mut keys, RowNumber::from(0)),
        Occurrence::First
    );
    assert!(
        kernels.first(&mut keys, RowNumber::from(1)) == Occurrence::First,
        "distinct upper 32 bits must never collide in 1-col DistinctRows"
    );
    assert_eq!(
        kernels.first(&mut keys, RowNumber::from(2)),
        Occurrence::Repeated
    );
    let mut out = Vec::new();

    let first_rows = kernels.first_rows(
        &mut keys,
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
        kernels.first_rows(&mut keys, std::iter::empty(), &mut out),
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
    let service = super::factory::new(kit.clone(), ProjectWriter::default());
    check(&service);
    let snapshot = kit.snapshot().expect("group observer closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::row_groups::service::first_rows"];
    assert_eq!(point.calls, 2);
}

fn check<W>(service: &W)
where
    W: RowGroupsServicePort<Kit = Recorder>,
{
    assert_eq!(
        service.operation_observer(),
        &Recording(Snapshot::default())
    );
    let words = [0_u64, 1, 0].map(CellWord::from);
    let columns = &[SliceColumn(&words)][..];
    let mut groups = Groups::<usize>::default();
    let [zero, one, two] = [0, 1, 2].map(RowNumber::from);
    assert_eq!(
        W::Keys::from((service, columns)).row_hash(zero),
        GroupHash(0)
    );
    assert_eq!(
        W::Keys::from((service, columns)).row_hash(one),
        GroupHash(0xa8b9_8aa7_17c4_d5eb)
    );
    assert_eq!(
        W::Keys::from((service, columns)).position(&mut groups, zero),
        GroupIndex(0)
    );
    assert_eq!(
        W::Keys::from((service, columns)).position(&mut groups, one),
        GroupIndex(1)
    );
    assert_eq!(
        W::Keys::from((service, columns)).position(&mut groups, two),
        GroupIndex(0)
    );
    *service.data(&mut groups, GroupIndex(0)).unwrap() = 17;
    assert_eq!(service.data(&mut groups, GroupIndex(0)), Ok(&mut 17));
    assert_eq!(service.data(&mut groups, GroupIndex(1)), Ok(&mut 0));
    assert_eq!(
        service.data(&mut groups, GroupIndex(2)),
        Err(OperatorFault::NotRun)
    );
    let mut collisions = Groups::<()>::default();
    let hash = GroupHash(99);
    assert_eq!(
        W::Keys::from((service, columns)).position_hashed(&mut collisions, zero, hash),
        GroupIndex(0)
    );
    assert_eq!(
        W::Keys::from((service, columns)).position_hashed(&mut collisions, one, hash),
        GroupIndex(1)
    );
    assert_eq!(
        W::Keys::from((service, columns)).position_hashed(&mut collisions, two, hash),
        GroupIndex(0)
    );

    let mut keys = DistinctRows::default();
    assert_eq!(
        W::Keys::from((service, columns)).first(&mut keys, zero),
        Occurrence::First
    );
    assert_eq!(
        W::Keys::from((service, columns)).first(&mut keys, two),
        Occurrence::Repeated
    );
    assert_eq!(
        W::Keys::from((service, columns)).membership(&keys, [0.into()].into_iter()),
        RowHit::Hit
    );
    assert_eq!(
        W::Keys::from((service, columns)).membership(&keys, [1.into()].into_iter()),
        RowHit::Miss
    );
    assert_ne!(keys.len, 0);
    service.reset_distinct(&mut keys);
    assert_eq!(keys.len, 0);
    assert_eq!(
        W::Keys::from((service, columns)).membership(&keys, [0.into()].into_iter()),
        RowHit::Miss
    );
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
    let reverse = [two, one, zero].into_iter();
    assert_eq!(
        W::Keys::from((service, columns)).first_rows(&mut keys, reverse, &mut output),
        [two, one]
    );
    let duplicates = [zero, two].into_iter();
    assert_eq!(
        W::Keys::from((service, columns)).first_rows(&mut keys, duplicates, &mut output),
        [zero]
    );
    let recording = service
        .operation_observer()
        .snapshot()
        .expect("both projections finished");
    let point = &recording.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::row_groups::service::first_rows"];
    assert_eq!(point.counts["rows_out"], 3);
}

/// Use the selected rows unchanged or deliberately limit projection at the sink.
#[derive(Clone, Copy)]
pub(crate) enum Projection {
    All,
    FirstTwo,
    Refuse,
}

/// Operation counts are shared by the worker clones of a single installed test policy.
#[derive(Default)]
pub(crate) struct GroupCalls {
    pub(crate) projections: AtomicUsize,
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
}

pub(crate) fn traced(
    projection: Projection,
) -> (
    impl RowGroupsServicePort + ProjectionBinding + Clone + Send + Sync,
    Arc<GroupCalls>,
) {
    let calls = Arc::new(GroupCalls::default());
    (
        TracedGroups {
            inner: super::factory::new(
                Off,
                TracedOutput {
                    calls: Arc::clone(&calls),
                    projection,
                },
            ),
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
impl<G: ProjectionBinding> ProjectionBinding for TracedGroups<G> {
    type Output = G::Output;
}
impl<G: ProjectionBinding> AsRef<G::Output> for TracedGroups<G> {
    fn as_ref(&self) -> &G::Output {
        self.inner.as_ref()
    }
}

#[derive(Clone)]
struct TracedOutput {
    calls: Arc<GroupCalls>,
    projection: Projection,
}

impl ProjectionOutput for TracedOutput {
    type Writer<'a, Worker, Source, Writer>
        = TracedProjection<'a, Worker, Source, Writer>
    where
        Self: 'a,
        Worker: GroupWorkerServicePort<Groups: AsRef<Self>> + ObservationServicePort + 'a,
        Source: TableColumnsServicePort + 'a,
        Writer: RowWriteServicePort + 'a;
}

struct TracedProjection<'a, Worker, Source, Writer>(
    &'a Worker,
    &'a Source,
    &'a mut Writer,
    &'a mut DistinctRows,
    &'a mut Vec<RowNumber>,
);
impl<'a, Worker, Source, Writer>
    From<(
        &'a Worker,
        &'a Source,
        &'a mut Writer,
        &'a mut DistinctRows,
        &'a mut Vec<RowNumber>,
    )> for TracedProjection<'a, Worker, Source, Writer>
{
    fn from(
        (owner, source, writer, seen, kept): (
            &'a Worker,
            &'a Source,
            &'a mut Writer,
            &'a mut DistinctRows,
            &'a mut Vec<RowNumber>,
        ),
    ) -> Self {
        Self(owner, source, writer, seen, kept)
    }
}
impl<Worker, Source, Writer> ProjectKernelServicePort
    for TracedProjection<'_, Worker, Source, Writer>
where
    Worker: GroupWorkerServicePort<Groups: AsRef<TracedOutput>> + ObservationServicePort,
    Source: TableColumnsServicePort,
    Writer: RowWriteServicePort,
{
    fn project_distinct(self, selected: &[ColumnNumber]) -> Result<(), OperatorFault> {
        let Self(owner, source, writer, seen, kept) = self;
        let policy = owner.row_groups().as_ref();
        let _previous = policy.calls.projections.fetch_add(1, Ordering::Relaxed);
        if matches!(policy.projection, Projection::Refuse) {
            return Err(OperatorFault::WrongBinding);
        }
        ProjectWriter::from((owner, source, writer, seen, kept)).project_distinct(selected)
    }
}
impl<G: RowGroupsServicePort + ProjectionBinding<Output = TracedOutput>> RowGroupsServicePort
    for TracedGroups<G>
{
    type Keys<'a, C>
        = TracedKeys<'a, G::Keys<'a, C>>
    where
        Self: 'a,
        C: ColumnRead + 'a;
    fn reset_distinct(&self, keys: &mut DistinctRows) {
        self.inner.reset_distinct(keys);
    }
    fn data<'a, T>(
        &self,
        groups: &'a mut Groups<T>,
        ordinal: GroupIndex,
    ) -> Result<&'a mut T, OperatorFault> {
        let _prior = self.as_ref().calls.data.fetch_add(1, Ordering::Relaxed);
        self.inner.data(groups, ordinal)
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
            .as_ref()
            .calls
            .first_output_fields
            .fetch_add(1, Ordering::Relaxed);
        self.inner.first_output_fields(keys, fields, active, row)
    }
    fn first_word(&self, keys: &mut DistinctRows, word: CellWord, row: RowNumber) -> Occurrence {
        let _prior = self
            .as_ref()
            .calls
            .first_output_fields
            .fetch_add(1, Ordering::Relaxed);
        self.inner.first_word(keys, word, row)
    }
}

struct TracedKeys<'a, K> {
    inner: K,
    policy: &'a TracedOutput,
}

impl<'a, G, C> From<(&'a TracedGroups<G>, &'a [C])> for TracedKeys<'a, G::Keys<'a, C>>
where
    G: RowGroupsServicePort + ProjectionBinding<Output = TracedOutput>,
    C: ColumnRead,
{
    fn from((worker, columns): (&'a TracedGroups<G>, &'a [C])) -> Self {
        Self {
            inner: G::Keys::from((&worker.inner, columns)),
            policy: worker.as_ref(),
        }
    }
}

impl<K: GroupKeysServicePort> GroupKeysServicePort for TracedKeys<'_, K> {
    fn first_rows<'out>(
        &self,
        keys: &mut DistinctRows,
        input: impl Iterator<Item = RowNumber>,
        output: &'out mut Vec<RowNumber>,
    ) -> &'out [RowNumber] {
        let _prior = self.policy.calls.first_rows.fetch_add(1, Ordering::Relaxed);
        let rows = self.inner.first_rows(keys, input, output);
        match self.policy.projection {
            Projection::All => rows,
            Projection::Refuse => panic!("a refused projection must not gather keys"),
            Projection::FirstTwo => {
                assert_eq!(rows.len(), 4);
                &rows[..2]
            }
        }
    }
    fn position<T>(&self, groups: &mut Groups<T>, row: RowNumber) -> GroupIndex
    where
        T: Default,
    {
        let _prior = self.policy.calls.position.fetch_add(1, Ordering::Relaxed);
        self.inner.position(groups, row)
    }
    fn position_hashed<T>(
        &self,
        groups: &mut Groups<T>,
        row: RowNumber,
        hash: GroupHash,
    ) -> GroupIndex
    where
        T: Default,
    {
        self.inner.position_hashed(groups, row, hash)
    }
    fn row_hash(&self, row: RowNumber) -> GroupHash {
        self.inner.row_hash(row)
    }
    fn membership(
        &self,
        keys: &DistinctRows,
        probe: impl ExactSizeIterator<Item = CellWord> + Clone,
    ) -> RowHit {
        let _prior = self.policy.calls.membership.fetch_add(1, Ordering::Relaxed);
        self.inner.membership(keys, probe)
    }
    fn first(&self, keys: &mut DistinctRows, row: RowNumber) -> Occurrence {
        let _prior = self.policy.calls.first.fetch_add(1, Ordering::Relaxed);
        self.inner.first(keys, row)
    }
}

#[test]
fn two_and_three_column_indexes_accept_external_probes_in_projection_order() {
    let service = super::factory::new(Off, ProjectWriter::default());
    let fields = [[2_u64, 5], [3, 7], [11, 13]].map(|column| column.map(CellWord::from));
    let columns = fields.each_ref().map(|column| SliceColumn(column));
    for width in [2_usize, 3] {
        let keys = project_keys(&service, &columns[..width]);
        let mut stored = DistinctRows::default();
        let mut emitted = DistinctRows::default();
        let projection = [0.into(), 1.into(), 2.into()];
        assert_eq!(keys.first(&mut stored, 1.into()), Occurrence::First);
        assert_eq!(
            service.first_output_fields(&mut emitted, &fields, &projection[..width], 1.into()),
            Occurrence::First
        );
        for index in [&stored, &emitted] {
            for (probe, expected) in [
                ([5_u64, 7, 13], RowHit::Hit),
                ([7, 5, 13], RowHit::Miss),
                (
                    [5, 7, 11],
                    if width == 2 {
                        RowHit::Hit
                    } else {
                        RowHit::Miss
                    },
                ),
            ] {
                assert_eq!(
                    keys.membership(index, probe.into_iter().take(width).map(CellWord::from)),
                    expected
                );
            }
        }
    }
}

#[test]
fn simultaneous_projections_retain_their_own_column_order_and_width() {
    let service = super::factory::new(Off, ProjectWriter::default());
    let common = [CellWord::from(7); 3];
    let varying = [CellWord::from(1), CellWord::from(2), CellWord::from(1)];
    let fixed = SliceColumn(&common);
    let narrow = [fixed];
    let wide = [fixed, fixed, fixed, SliceColumn(&varying)];
    let narrow_keys = project_keys(&service, &narrow);
    let wide_keys = project_keys(&service, &wide);
    let mut single = DistinctRows::default();
    let mut tuple = DistinctRows::default();
    let mut emitted = DistinctRows::default();
    let fields = [varying, common];
    let active = [1.into(), 1.into(), 1.into(), 0.into()];
    for (row, small, large) in [
        (0, Occurrence::First, Occurrence::First),
        (1, Occurrence::Repeated, Occurrence::First),
        (2, Occurrence::Repeated, Occurrence::Repeated),
    ] {
        let row = RowNumber::from(row);
        assert_eq!(narrow_keys.first(&mut single, row), small);
        assert_eq!(wide_keys.first(&mut tuple, row), large);
        assert_eq!(
            service.first_output_fields(&mut emitted, &fields, &active, row),
            large
        );
    }
    for index in [&tuple, &emitted] {
        assert_eq!(
            wide_keys.membership(index, [7, 7, 7, 2].into_iter().map(CellWord::from)),
            RowHit::Hit
        );
        assert_eq!(
            wide_keys.membership(index, [2, 7, 7, 7].into_iter().map(CellWord::from)),
            RowHit::Miss
        );
        assert_eq!(
            wide_keys.membership(index, [7.into()].into_iter()),
            RowHit::Miss
        );
    }
    assert_eq!(
        narrow_keys.membership(&single, [7.into()].into_iter()),
        RowHit::Hit
    );
}

#[derive(Clone, Copy)]
struct Parity;
impl ColumnRead for Parity {
    fn at(&self, row: RowNumber) -> CellWord {
        u64::from(u32::from(row) % 2).into()
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

#[test]
fn translated_keys_preserve_first_positions_even_when_hashes_collide() {
    let columns = [Parity];
    let worker = super::factory::new(Off, ProjectWriter::default());
    let service = project_keys(&worker, &columns);
    check_keys(&service);
}

fn check_keys(service: &impl GroupKeysServicePort) {
    let zero = RowNumber::from(0);
    let one = RowNumber::from(1);
    let two = RowNumber::from(2);
    let mut groups = Groups::<()>::default();
    let mut keys = DistinctRows::default();
    let mut rows = Vec::new();
    assert_eq!(service.row_hash(zero), GroupHash(0));
    assert_eq!(service.position(&mut groups, zero), GroupIndex(0));
    assert_eq!(
        service.position_hashed(&mut groups, one, GroupHash(0)),
        GroupIndex(1)
    );
    assert_eq!(
        service.position_hashed(&mut groups, two, GroupHash(0)),
        GroupIndex(0)
    );
    assert_eq!(service.first(&mut keys, two), Occurrence::First);
    assert_eq!(service.first(&mut keys, zero), Occurrence::Repeated);
    assert_eq!(
        service.membership(&keys, [0.into()].into_iter()),
        RowHit::Hit
    );
    assert_eq!(
        service.membership(&keys, [1.into()].into_iter()),
        RowHit::Miss
    );
    assert_eq!(
        service.first_rows(&mut keys, [one, two, zero].into_iter(), &mut rows),
        [one, two]
    );
}

/// Open the projection selected by the same worker used in production.
pub(crate) fn project_keys<'a, G, C>(worker: &'a G, columns: &'a [C]) -> G::Keys<'a, C>
where
    G: RowGroupsServicePort,
    C: ColumnRead,
{
    G::Keys::from((worker, columns))
}

/// Re-entering generation one must invalidate the very first keys stored there.
#[test]
fn wrapping_projection_preserves_capacity_without_resurrecting_prior_rows() {
    let service = super::factory::new(Off, ProjectWriter::default());
    let words = [CellWord::from(41_u64)];
    let columns = [SliceColumn(&words)];
    let projected = project_keys(&service, &columns);
    let mut keys = DistinctRows::default();
    assert_eq!(projected.first(&mut keys, 0.into()), Occurrence::First);
    let capacity = keys.slots.capacity();
    keys.epoch = u32::MAX;
    service.reset_distinct(&mut keys);
    assert_eq!(keys.epoch, 1);
    assert_eq!(keys.slots.capacity(), capacity);
    assert_eq!(projected.membership(&keys, words.into_iter()), RowHit::Miss);
    assert_eq!(projected.first(&mut keys, 0.into()), Occurrence::First);
}

/// A large projection may grow beyond the retention cap, but the next file starts small.
#[test]
fn reset_retains_the_limit_and_releases_an_oversized_projection() {
    const ROWS: u32 = 16_384;
    let limit = usize::try_from(ROWS).unwrap();
    let service = super::factory::new(Off, ProjectWriter::default());
    let words: Vec<_> = (0..ROWS).map(u64::from).map(CellWord::from).collect();
    let columns = [SliceColumn(&words)];
    let projected = project_keys(&service, &columns);
    let mut keys = DistinctRows::default();
    for row in 0..ROWS {
        assert_eq!(projected.first(&mut keys, row.into()), Occurrence::First);
        if keys.slots.len() == limit {
            break;
        }
    }
    assert_eq!(
        keys.slots.len(),
        limit,
        "projection must reach the retention boundary"
    );
    let retained = keys.slots.capacity();
    service.reset_distinct(&mut keys);
    assert_eq!(keys.slots.capacity(), retained);
    assert_eq!(keys.slots.len(), limit);

    for row in 0..ROWS {
        assert_eq!(projected.first(&mut keys, row.into()), Occurrence::First);
    }
    assert!(keys.slots.len() > limit);
    service.reset_distinct(&mut keys);
    assert_eq!(keys.slots.capacity(), 0);
    assert_eq!(
        projected.membership(&keys, [0.into()].into_iter()),
        RowHit::Miss
    );
    assert_eq!(projected.first(&mut keys, 0.into()), Occurrence::First);
    assert!(keys.slots.capacity() < limit);
}
