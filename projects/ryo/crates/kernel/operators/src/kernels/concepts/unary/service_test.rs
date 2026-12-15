//! Verify unary relational, aggregation, and text kernels execute on worker buffers.
use super::service::open;
use crate::kernels::concepts::unary::interface::UnaryKernels as _;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;

#[test]
fn runs_unary_kernels_end_to_end() {
    fn check_types<Words>(_: Words)
    where
        Words: ryo_symbols::intern::interface::InternServicePort,
    {
        assert_ne!(
            std::any::type_name_of_val(
                &|ctx: &mut super::types::UnaryContext<'_, crate::test_worker::Context<Words>>,
                  scratch: &mut super::types::UnaryScratch<'_>,
                  op,
                  recipe,
                  source: &crate::test_tables::TestReader<'_, false>,
                  out: &mut crate::test_tables::TestWriter| {
                    crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off)
                        .execute_unary::<crate::test_tables::Store, _>(
                        ctx, scratch, op, recipe, source, out,
                    )
                }
            ),
            ""
        );
        assert_ne!(
            std::any::type_name_of_val(
                &|buffers, node, op, source: &crate::test_tables::TestReader<'_, false>| {
                    open::<crate::test_tables::Store>(buffers, node, op, source)
                }
            ),
            ""
        );
    }
    check_types(ryo_symbols::factory::new(Off));
    for name in [
        OperatorName::Project,
        OperatorName::Extend,
        OperatorName::GroupCount,
        OperatorName::Closure,
        OperatorName::Cycles,
        OperatorName::Words,
    ] {
        let mut work = workload(name, 4, Off).expect("unary workload builds");
        let output = execute(&mut work).expect("unary executes");
        assert!(matches!(
            output,
            NodeTable::Materialized(_) | NodeTable::Empty
        ));
    }
}

#[test]
fn execute_unary_preserves_rows_or_fault_across_service_spans() {
    use ryo_symbols::intern::interface::InternServicePort as _;
    for outcome in ["Succeeded", "Failed"] {
        let kit = instrumentation::recording::Recorder::default();
        let mut work = workload(OperatorName::Words, 1, kit.clone()).unwrap();
        if outcome == "Failed" {
            work.context.dictionary = ryo_symbols::factory::new(Off)
                .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
            let id = work
                .context
                .dictionaries
                .intern(&mut work.context.dictionary, [0xff].as_slice().into());
            assert_eq!(u32::from(id), 0);
            assert!(matches!(
                execute(&mut work),
                Err(crate::OperatorFault::SourceNotText)
            ));
            assert!(matches!(
                crate::run::service::table(&work.worker, work.node),
                NodeTable::Absent
            ));
        } else {
            let NodeTable::Materialized(output) = execute(&mut work).unwrap() else {
                panic!("one input spelling produces three words");
            };
            assert_eq!(
                output.rows_as_words(),
                [
                    [0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 1],
                    [0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 2],
                    [0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 3],
                ]
            );
        }
        let snapshot = kit.snapshot().expect("all worker spans closed");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        for name in [
            "ryo_operators::kernels::service::kernel",
            "ryo_operators::kernels::concepts::execute::service::run_unary",
            "ryo_operators::kernels::concepts::unary::service::execute_unary",
        ] {
            assert_eq!(points[name].calls, 1);
            assert_eq!(points[name].outcomes[outcome], 1);
        }
        assert_eq!(
            points["ryo_operators::operator_catalog::collections::operators::words::item::run"]
                .calls,
            1
        );
    }
}
