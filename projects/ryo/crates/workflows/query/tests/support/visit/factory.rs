//! Per-file visit and lend factory (`visit_and_lend`) shared across tests and replays.
use super::{catalog, cross_file_parts};
use instrumentation::{Instruments, Off};
use ryo_engine::file_lend::interface::FileLendServicePort;
use ryo_engine::file_visit::interface::FileVisitServicePort;
use ryo_engine::file_visit::types::{FilePreparation, GroupPreparation, VocabularyResources};
use ryo_engine::scan::concepts::{
    catalog_snapshot, crossing_origins, evaluation, fact_access, file_inputs, file_relations,
    outcomes, rule_dispatch, rule_eval, screening_pass, upfront_fill, word_projection,
};
use ryo_engine::screen::concepts::{
    clause_binding, clauses, compact, compile, cost, exact, fact_words, probe, roots, witness_run,
    word_patterns,
};
use ryo_engine::screen::interface::ScreenServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_programs::bind::interface::BindServicePort;
use ryo_table::table::types::Count;
use ryo_table::tables::interface::TablesServicePort;
use ryo_tree::trees::interface::TreesServicePort as _;

/// Assembles the file screen service bound to `kit`.
fn screen<I>(kit: I) -> impl ScreenServicePort
where
    I: Instruments,
{
    let words = catalog::dictionaries(kit.clone());
    let ex_svc = exact::factory::new(catalog::catalog(Off), catalog::operators(Off), kit.clone());
    ryo_engine::screen::factory::new(
        cost::factory::new(compact::factory::new(kit.clone()), Count::from, kit.clone()),
        clause_binding::factory::new(words, kit.clone()),
        clauses::factory::new(kit.clone()),
        witness_run::factory::new(
            probe::factory::new(kit.clone()),
            fact_words::factory::new(
                word_patterns::factory::new(catalog::compare(Off), kit.clone()),
                kit.clone(),
            ),
            kit.clone(),
        ),
        compile::factory::new(
            word_patterns::factory::new(catalog::compare(Off), kit.clone()),
            ex_svc,
            catalog::description(Off),
            kit.clone(),
        ),
        roots::factory::new(kit.clone()),
        kit,
    )
}

/// Builds matching production `FileVisitServicePort` and `FileLendServicePort` collaborators for
/// wiring `ryo_query::factory::new`.
pub(crate) fn visit_and_lend<F, B, I>(
    stores: F,
    binder: B,
    kit: I,
) -> (
    impl FileVisitServicePort<F, Locate: Clone + Send + Sync>,
    impl FileLendServicePort<F::Store, I>,
)
where
    F: TablesServicePort + Send + Sync + 'static,
    B: BindServicePort + 'static,
    I: Instruments,
{
    let words = catalog::dictionaries(kit.clone());
    let tbl = catalog::table(kit.clone());
    let tree_svc = catalog::trees(kit.clone());
    let syms = || catalog::symbol_table(kit.clone());
    let relations = file_relations::factory::new(words.clone(), tbl.clone(), kit.clone());
    let inputs = file_inputs::factory::new(
        relations.clone(),
        tree_svc.lookup().clone(),
        ryo_engine::demand::factory::new(kit.clone()),
        kit.clone(),
    );
    let upfront = || upfront_fill::factory::new(inputs.clone(), kit.clone());
    let projection = || word_projection::factory::new(words.clone(), kit.clone());
    let groups = GroupPreparation {
        catalog: catalog_snapshot::factory::new(catalog::catalog(kit.clone()), kit.clone()),
        upfront: upfront(),
        registrar: crossing_origins::factory::new(kit.clone()),
    };
    let worker_kit = kit.clone();
    let prefix = cross_file_parts::worker(kit.clone(), tree_svc.lookup().clone()).prefix();
    let visit = ryo_engine::file_visit::factory::new(
        FilePreparation {
            stores,
            bind: binder,
            prepare_screens: screen(kit.clone()),
        },
        tree_svc.locate(),
        groups,
        VocabularyResources {
            terms: catalog::terms(kit.clone()),
            dictionaries: words.clone(),
            table: tbl,
        },
        relations,
        move |store| {
            cross_file_parts::runner_with_prefix(store, prefix.clone(), worker_kit.clone())
        },
        kit.clone(),
    );
    let pass = screening_pass::factory::new(
        screen(kit.clone()),
        syms(),
        projection(),
        upfront(),
        kit.clone(),
    );
    let eval_upfront = upfront();
    let nodes = rule_eval::factory::new(
        ryo_engine::answers::factory::new(kit.clone()),
        ryo_engine::completeness::factory::new(kit.clone()),
        catalog::operators(Off),
        inputs,
        kit.clone(),
    );
    let frontiers = outcomes::factory::new(kit.clone());
    let dispatch = rule_dispatch::factory::new(
        nodes,
        frontiers,
        crossing_origins::factory::new(kit.clone()),
        kit.clone(),
    );
    let eval = evaluation::factory::new(pass, dispatch, eval_upfront, kit.clone());
    let lend = ryo_engine::file_lend::factory::new(
        eval,
        fact_access::factory::new(kit.clone()),
        syms(),
        kit,
    );
    (visit, lend)
}
