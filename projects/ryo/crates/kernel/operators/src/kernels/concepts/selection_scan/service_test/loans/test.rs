//! Compare actual worker loans with independent counts across single-source and paired routes.
use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest};
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;
use crate::kernels::concepts::execution_policies::service_test::{Loans, TracePolicy};
use crate::kernels::concepts::flat_eval::interface::{
    FlatCompilerServicePort, FlatEvalServicePort, FlatRowsConstructorServicePort,
};
use crate::kernels::concepts::flat_eval::schema::{
    CompiledChecksRequest, FlatCheck, FlatChecks, FlatProj, FlatProjs, FlatVerdict,
    ProjectionSource, ScanFilter, SelectScanPlan,
};
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::candidate_cursor::interface::{
    CandidateCursorServicePort, CandidateRowsServicePort,
};
use crate::operator_catalog::concepts::candidate_cursor::schema::CandidateStep;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::recording::Recorder;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::{CellWord, RowHit, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort;
use std::fmt::Debug;
use std::sync::Arc;
use std::sync::atomic::Ordering;

#[test]
fn every_scan_opens_only_the_workers_its_route_needs() {
    check(&super::super::super::factory::new(
        Recorder::default(),
        trace(
            crate::kernels::concepts::band::factory::new(Recorder::default()),
            2,
        ),
        trace(
            crate::kernels::concepts::band_paths::factory::new(Recorder::default()),
            2,
        ),
        trace(
            crate::operator_catalog::concepts::candidate_cursor::factory::new(Recorder::default()),
            1,
        ),
        trace(
            crate::kernels::concepts::flat_eval::factory::new(Recorder::default()),
            3,
        ),
    ));
}

fn trace<B>(inner: B, limit: usize) -> TracePolicy<B> {
    TracePolicy {
        inner,
        calls: Arc::default(),
        limit,
    }
}

fn check(
    service: &(
         impl SelectionBindingServicePort<
        Band: BandBindingServicePort<Kit = Recorder> + Debug + PartialEq<Loans>,
        PairPaths: BandPathBindingServicePort<Kit = Recorder> + Debug + PartialEq<Loans>,
        Candidates: CandidateCursorServicePort<Kit = Recorder> + Debug + PartialEq<Loans>,
        Flat: FlatEvalServicePort<Kit = Recorder> + Debug + PartialEq<Loans>,
    > + ObservationServicePort<Kit = Recorder>
     ),
) {
    assert_eq!(service.bands(), &Loans(0));
    assert_eq!(service.pair_paths(), &Loans(0));
    assert_eq!(service.candidates(), &Loans(0));
    assert_eq!(service.flat(), &Loans(0));
    super::super::check_general(service);
    assert_eq!(service.bands(), &Loans(0));
    assert_eq!(service.pair_paths(), &Loans(0));
    assert_eq!(service.candidates(), &Loans(1));
    assert_eq!(service.flat(), &Loans(1));
    super::super::check_pair(service);
    assert_eq!(service.bands(), &Loans(2));
    assert_eq!(service.pair_paths(), &Loans(2));
    assert_eq!(service.candidates(), &Loans(1));
    assert_eq!(service.flat(), &Loans(3));
}

/// Count construction once, then delegate every method to the selected worker.
pub(crate) struct Opened<T>(T);

impl<'a, B, T, R> From<(&'a TracePolicy<B>, R)> for Opened<T>
where
    T: From<(&'a B, R)>,
{
    fn from((binding, resources): (&'a TracePolicy<B>, R)) -> Self {
        assert!(binding.calls.fetch_add(1, Ordering::Relaxed) < binding.limit);
        Self(T::from((&binding.inner, resources)))
    }
}
impl<'a, B, T, S, C, P, E, F> From<(&'a TracePolicy<B>, S, C, P, E, F)> for Opened<T>
where
    T: From<(&'a B, S, C, P, E, F)>,
{
    fn from(
        (binding, sources, context, compiler, eval, emit): (&'a TracePolicy<B>, S, C, P, E, F),
    ) -> Self {
        assert!(binding.calls.fetch_add(1, Ordering::Relaxed) < binding.limit);
        Self(T::from((
            &binding.inner,
            sources,
            context,
            compiler,
            eval,
            emit,
        )))
    }
}
impl<B: BandBindingServicePort> BandBindingServicePort for TracePolicy<B> {
    type Kit = B::Kit;
    fn observer(&self) -> &Self::Kit {
        self.inner.observer()
    }
    type Pair<'scan, P>
        = Opened<B::Pair<'scan, P>>
    where
        Self: 'scan,
        P: BandPathsServicePort + 'scan;
}
impl<T: BandServicePort> BandServicePort for Opened<T> {
    fn run_pair(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        self.0.run_pair(request)
    }
}
impl<B: BandPathBindingServicePort> BandPathBindingServicePort for TracePolicy<B> {
    type Kit = B::Kit;
    fn observer(&self) -> &Self::Kit {
        self.inner.observer()
    }
    type Paths<'scan, 'read, 'cols, S, P, E, F>
        = Opened<B::Paths<'scan, 'read, 'cols, S, P, E, F>>
    where
        Self: 'scan,
        'cols: 'read,
        'read: 'scan,
        S: TableReadServicePort + 'cols,
        P: FlatCompilerServicePort<'read, S::Cursor<'cols>> + 'scan,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
        F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan;
}
impl<T: BandPathsServicePort> BandPathsServicePort for Opened<T> {
    fn sorted(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        self.0.sorted(request)
    }
    fn pushed(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        self.0.pushed(request)
    }
}
impl<B: CandidateCursorServicePort> CandidateCursorServicePort for TracePolicy<B> {
    type Kit = B::Kit;
    fn observer(&self) -> &Self::Kit {
        self.inner.observer()
    }
    type Scan<'a, 'q, S: TableReadServicePort + 'a>
        = B::Scan<'a, 'q, S>
    where
        Self: 'a;
    type CandidateCursor<'a, S: TableReadServicePort + 'a>
        = Opened<B::CandidateCursor<'a, S>>
    where
        Self: 'a;
}
impl<T: CandidateRowsServicePort> CandidateRowsServicePort for Opened<T> {
    fn next_candidate(&mut self, previous_hit: RowHit) -> CandidateStep<'_> {
        self.0.next_candidate(previous_hit)
    }
}
impl<B: FlatEvalServicePort> FlatEvalServicePort for TracePolicy<B> {
    type Kit = B::Kit;
    fn observer(&self) -> &Self::Kit {
        self.inner.observer()
    }
    type Compiler<'a, C: ColumnReadServicePort + 'a>
        = Opened<B::Compiler<'a, C>>
    where
        Self: 'a;
}
impl<'a, C, T: FlatCompilerServicePort<'a, C>> FlatCompilerServicePort<'a, C> for Opened<T> {
    fn compile_checks<'expr>(&self, preds: &[&'expr Scalar]) -> FlatChecks<'expr, C>
    where
        'a: 'expr,
    {
        self.0.compile_checks(preds)
    }
    fn bind_checks<'expr>(&self, request: CompiledChecksRequest<'_, 'expr>) -> FlatChecks<'expr, C>
    where
        'a: 'expr,
    {
        self.0.bind_checks(request)
    }
    fn compile_projections<'expr>(&self, source: ProjectionSource<'expr>) -> FlatProjs<'expr, C>
    where
        'a: 'expr,
    {
        self.0.compile_projections(source)
    }
    fn plan_select_scan<'expr>(&self, filter: ScanFilter<'expr>) -> SelectScanPlan<'expr, C>
    where
        'a: 'expr,
    {
        self.0.plan_select_scan(filter)
    }
    fn predicate<'row, E>(
        &self,
    ) -> impl FlatRowsConstructorServicePort<'row, [FlatCheck<'row, C>], E, FlatVerdict>
    where
        C: 'row,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'row,
    {
        self.0.predicate()
    }
    fn projection<'row, E>(
        &self,
    ) -> impl FlatRowsConstructorServicePort<'row, FlatProj<'row, C>, E, CellWord>
    where
        C: 'row,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'row,
    {
        self.0.projection()
    }
}
