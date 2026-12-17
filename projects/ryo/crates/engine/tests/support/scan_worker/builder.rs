//! Common composition for scan contracts, allocation tests and captured workloads.
use super::fake_store::{CrossingCounter, Store};
use super::graph;
use core::marker::PhantomData;
use instrumentation::{Instruments, Off};
use ryo_engine::host_tables::interface::HostTablesServicePort;
use ryo_engine::project_tables::interface::ProjectTablesServicePort;
use ryo_engine::scan::concepts::file_visit::types::{FilePreparation, GroupPreparation};
use ryo_engine::scan::concepts::{
    catalog_snapshot, crossing_origins, demand, evaluation, fact_access, file_inputs, file_lend,
    file_relations, file_visit, rule_eval, screening_pass, upfront_fill, word_projection,
};
use ryo_engine::scan::interface::ScanServicePort;
use ryo_engine::scan_family::interface::ScanFamilyServicePort;
use ryo_engine::screen::interface::ScreenServicePort;
use ryo_engine::whole_file_openers::interface::WholeFileOpenersServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_programs::bind::interface::BindServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::trees::interface::TreesServicePort;

/// Group the selected reusable dictionary, table, and tree workers.
pub(crate) struct Resources<D, A, T> {
    /// Per-scan dictionary operations.
    pub(crate) dictionaries: D,
    /// Tables used by file facts and host rows.
    pub(crate) table: A,
    /// Tree lookups and locator for per-file scans.
    pub(crate) trees: T,
}
struct Family<O, H, P, C, L> {
    openers: O,
    host: PhantomData<H>,
    project: PhantomData<P>,
    counter: PhantomData<C>,
    locate: PhantomData<L>,
}
impl<O, H, P, C, L> ScanFamilyServicePort for Family<O, H, P, C, L>
where
    O: WholeFileOpenersServicePort + Send + Sync,
    H: HostTablesServicePort + Send,
    P: ProjectTablesServicePort<O::Instruments> + Send + Sync,
    C: CrossingCounter + 'static,
    L: LocateServicePort,
{
    type Host = H;
    type Project = P;
    type Stores = Store<C>;
    type Locate = L;
    type Openers = O;
    type Instruments = O::Instruments;
    fn openers(&self) -> &O {
        &self.openers
    }
}
/// Construct both the host-only and language-backed evaluation paths with one measurement policy.
pub(crate) fn assemble<I, C, H, P, D, A, T, Exec>(
    kit: I,
    stores: Store<C>,
    openers: impl WholeFileOpenersServicePort<Instruments = I> + Send + Sync,
    bind: impl BindServicePort,
    (screen, prepare_screens): (impl ScreenServicePort, impl ScreenServicePort),
    resources: Resources<D, A, T>,
    open_worker: impl Fn(Store<C>) -> Exec + Send + Sync,
) -> impl ScanServicePort<Instruments = I, Host = H, Project = P, Store = Store<C>>
where
    I: Instruments,
    C: CrossingCounter + 'static,
    H: HostTablesServicePort + Send,
    P: ProjectTablesServicePort<I> + Send + Sync,
    D: InternServicePort<Instruments = I>,
    A: TableServicePort,
    T: TreesServicePort,
    Exec: RunServicePort<Store<C>>,
{
    let Resources {
        dictionaries,
        table,
        trees,
    } = resources;
    let symbols = || {
        ryo_language::author::concepts::symbol_table::factory::new(
            graph::terms(kit.clone()),
            kit.clone(),
        )
    };
    let relations = file_relations::factory::new(dictionaries.clone(), table.clone(), kit.clone());
    let inputs = file_inputs::factory::new(relations.clone(), trees.lookup().clone(), kit.clone());
    let upfront = || upfront_fill::factory::new(inputs.clone(), kit.clone());
    let projection = || word_projection::factory::new(dictionaries.clone(), kit.clone());
    let groups = GroupPreparation {
        catalog: catalog_snapshot::factory::new(graph::relations(kit.clone()), kit.clone()),
        upfront: upfront(),
        registrar: crossing_origins::factory::new(kit.clone()),
    };
    let visit = file_visit::factory::new(
        FilePreparation {
            stores,
            bind,
            prepare_screens,
        },
        trees.locate(),
        groups,
        graph::terms(kit.clone()),
        dictionaries.clone(),
        table,
        relations,
        open_worker,
        kit.clone(),
    );
    let pass = screening_pass::factory::new(
        screen,
        symbols(),
        projection(),
        upfront(),
        projection(),
        kit.clone(),
    );
    let nodes = rule_eval::factory::new(
        ryo_engine::answers::factory::new(kit.clone()),
        ryo_engine::completeness::factory::new(kit.clone()),
        graph::operators(Off),
        inputs.clone(),
        kit.clone(),
    );
    let eval = evaluation::factory::new(pass, nodes, upfront(), kit.clone());
    let lend = file_lend::factory::new(
        eval,
        fact_access::factory::new(kit.clone()),
        symbols(),
        kit.clone(),
    );
    let family = Family::<_, H, P, C, T::Locate> {
        openers,
        host: PhantomData,
        project: PhantomData,
        counter: PhantomData,
        locate: PhantomData,
    };
    ryo_engine::factory::new(demand::factory::new(kit.clone()), visit, lend, family, kit)
}
