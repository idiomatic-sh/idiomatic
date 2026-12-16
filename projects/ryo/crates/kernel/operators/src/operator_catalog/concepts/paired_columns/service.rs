//! The `paired_columns` service.

use super::interface::{PairIo, PairedColumnsServicePort};
use super::schema::RowNumbers;
use crate::kernels::concepts::composite_probe_binding::interface::CompositeProbeBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::{DistinctRows, Occurrence};
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowHit;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// One worker selection shared by every paired reader and writer loan.
#[derive(Clone)]
pub(super) struct PairPolicy<I, M, G, P> {
    /// Observer selected for paired operations by the caller.
    kit: I,
    /// Ordered pairing strategy.
    matcher: M,
    /// Membership and duplicate checks.
    groups: G,
    /// Composite key reader selected for the worker.
    probes: P,
}

/// Bind the worker policy and all streams for the same step together.
#[derive(Clone)]
pub(super) struct PairedColumnsService<D, IO> {
    /// Owned by the worker, borrowed as a unit by each session.
    policy: D,
    /// Readers and sink while a scan is active.
    streams: IO,
}
impl<
    I: Instruments,
    M: OrderedMatchGroupsServicePort,
    G: RowGroupsServicePort,
    P: CompositeProbeBindingServicePort,
> PairedColumnsService<PairPolicy<I, M, G, P>, ()>
{
    /// Install the selected policies before opening either input.
    pub(super) const fn new(kit: I, matcher: M, groups: G, probes: P) -> Self {
        Self {
            policy: PairPolicy {
                kit,
                matcher,
                groups,
                probes,
            },
            streams: (),
        }
    }
}
impl<I: Instruments, M, G, P> ObservationServicePort
    for PairedColumnsService<PairPolicy<I, M, G, P>, ()>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.policy.kit
    }
}
impl<
    I: Instruments,
    M: OrderedMatchGroupsServicePort,
    G: RowGroupsServicePort,
    P: CompositeProbeBindingServicePort,
> PairedBindingServicePort for PairedColumnsService<PairPolicy<I, M, G, P>, ()>
{
    type Matcher = M;
    type PairKit = I;
    type Policy = PairPolicy<I, M, G, P>;
    fn pair_policy(&self) -> &Self::Policy {
        &self.policy
    }
    type Pair<'a, L, R, W, const N: usize>
        = PairedColumnsService<&'a PairPolicy<I, M, G, P>, PairIo<'a, 'a, L, R, W, N>>
    where
        Self: 'a,
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + 'a;
}
impl<
    'a,
    I: Instruments,
    M: OrderedMatchGroupsServicePort,
    G: RowGroupsServicePort,
    P: CompositeProbeBindingServicePort,
    L: TableColumnsServicePort,
    R: TableColumnsServicePort,
    W: RowWriteServicePort,
    const N: usize,
>
    From<(
        &'a PairPolicy<I, M, G, P>,
        &'a L,
        &'a R,
        [&'a R; N],
        &'a mut W,
    )> for PairedColumnsService<&'a PairPolicy<I, M, G, P>, PairIo<'a, 'a, L, R, W, N>>
{
    fn from(
        (policy, left, right, related, writer): (
            &'a PairPolicy<I, M, G, P>,
            &'a L,
            &'a R,
            [&'a R; N],
            &'a mut W,
        ),
    ) -> Self {
        Self {
            policy,
            streams: PairIo {
                left,
                right,
                related,
                writer,
            },
        }
    }
}
impl<'a, I, M, G, P, L, R, W, const N: usize> PairedColumnsServicePort<'a, N>
    for PairedColumnsService<&'a PairPolicy<I, M, G, P>, PairIo<'a, 'a, L, R, W, N>>
where
    I: Instruments,
    M: OrderedMatchGroupsServicePort,
    G: RowGroupsServicePort,
    P: CompositeProbeBindingServicePort,
    L: TableColumnsServicePort,
    R: TableColumnsServicePort,
    W: RowWriteServicePort,
{
    type Kit = I;
    type Matcher = M;
    type Probes = P;
    fn probes(&self) -> &'a P {
        &self.policy.probes
    }
    type Left = L;
    type Right = R;
    type Writer = W;
    fn recorder(&self) -> &'a I {
        &self.policy.kit
    }
    fn matcher(&self) -> &'a M {
        &self.policy.matcher
    }
    fn active_pair(&mut self) -> PairIo<'a, '_, L, R, W, N> {
        PairIo {
            left: self.streams.left,
            right: self.streams.right,
            related: self.streams.related,
            writer: self.streams.writer,
        }
    }
    fn copy_matching(
        &mut self,
        order: &[ColumnNumber],
        expected: RowHit,
    ) -> Result<(), OperatorFault> {
        let kit = &self.policy.kit;
        let groups = &self.policy.groups;
        let PairIo {
            left,
            right,
            writer,
            ..
        } = self.active_pair();
        let right_columns = right.cursors(order);

        let left_columns = left.all_columns()?;
        let stored = G::Keys::from((groups, &right_columns));
        let projected = G::Keys::from((groups, left_columns.as_ref()));
        let mut members = DistinctRows::default();
        for row in RowNumbers::try_from(right.rows())? {
            let _new_member = stored.first(&mut members, row);
        }
        let mut emitted = DistinctRows::default();
        kit.measure_result(
            concat!(module_path!(), stringify!(::copy_matching)).into(),
            || {
                for row in RowNumbers::try_from(left.rows())? {
                    if stored.membership(
                        &members,
                        left_columns.as_ref().iter().map(|column| column.at(row)),
                    ) == expected
                        && projected.first(&mut emitted, row) == Occurrence::First
                    {
                        RowWriteServicePort::project_row(
                            writer,
                            ProjectedRow::from((&left_columns, row)),
                        );
                    }
                }
                Ok(())
            },
        )
    }
}
