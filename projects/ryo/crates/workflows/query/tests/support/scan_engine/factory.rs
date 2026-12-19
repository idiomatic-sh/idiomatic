//! Full per-file scan engine factory (`scan_with_bind`) for unit tests (`lib`).
use super::visit;
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_engine::host_tables::interface::HostTablesServicePort;
use ryo_engine::project_tables::interface::ProjectTablesServicePort;
use ryo_engine::scan::interface::ScanServicePort;
use ryo_engine::scan_family::interface::ScanFamilyServicePort;
use ryo_engine::whole_file_openers::interface::WholeFileOpenersServicePort;
use ryo_programs::bind::interface::BindServicePort;
use ryo_table::tables::interface::TablesServicePort;
use ryo_tree::locate::interface::LocateServicePort;

/// Type-level scan family binding host, project, store, locator, and opener policies.
struct TestScanFamily<F, O, H, P, L> {
    openers: O,
    stores: PhantomData<fn() -> F>,
    host: PhantomData<fn() -> H>,
    project: PhantomData<fn() -> P>,
    locate: PhantomData<fn() -> L>,
}

impl<F, O, H, P, L> ScanFamilyServicePort for TestScanFamily<F, O, H, P, L>
where
    F: TablesServicePort + Send + Sync,
    O: WholeFileOpenersServicePort + Send + Sync,
    H: HostTablesServicePort,
    P: ProjectTablesServicePort<O::Instruments>,
    L: LocateServicePort,
{
    type Host = H;
    type Project = P;
    type Stores = F;
    type Locate = L;
    type Openers = O;
    type Instruments = O::Instruments;

    fn openers(&self) -> &O {
        &self.openers
    }
}

/// Assembles the production per-file scan service with a caller-supplied program binder.
pub(crate) fn scan_with_bind<F, H, P, O, B, I>(
    stores: F,
    openers: O,
    binder: B,
    kit: I,
) -> impl ScanServicePort<Instruments = I, Host = H, Project = P, Store = F::Store>
where
    F: TablesServicePort + Send + Sync + 'static,
    H: HostTablesServicePort + 'static,
    P: ProjectTablesServicePort<I> + 'static,
    O: WholeFileOpenersServicePort<Instruments = I> + Send + Sync + 'static,
    B: BindServicePort + 'static,
    I: Instruments,
{
    let (visit_svc, lend) = visit::visit_and_lend(stores, binder, kit.clone());
    let family = TestScanFamily::<F, O, H, P, _> {
        openers,
        stores: PhantomData,
        host: PhantomData,
        project: PhantomData,
        locate: PhantomData,
    };
    ryo_engine::factory::new(
        ryo_engine::demand::factory::new(kit.clone()),
        visit_svc,
        lend,
        family,
        kit,
    )
}
