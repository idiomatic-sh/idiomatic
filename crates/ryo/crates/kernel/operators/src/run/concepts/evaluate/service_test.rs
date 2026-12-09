//! Verify demanded node evaluation helpers and step counts.
use super::service::{cached_recipe, node_lifetime, output_rows, release_temporaries};
use crate::run::interface::Run as _;
use crate::run::service::counts;
use crate::run::types::{NodeTable, RunPhase};
use crate::test_operations::workload;
use crate::{OperatorName, StepScope};
use instrumentation::Off;

#[test]
fn evaluates_demanded_node_and_records_step_counts() {
    let mut work = workload(OperatorName::Project, 3, Off).expect("project workload");
    let bound = crate::prepare::service::bound_node(&work.plan, work.node);
    assert_eq!(
        node_lifetime(bound, &RunPhase::File(0.into())),
        bound.lifetime
    );
    assert_eq!(
        node_lifetime(
            bound,
            &RunPhase::AfterLastFile(crate::AdmittedSubjects(&[]))
        ),
        StepScope::CrossFile
    );
    let _recipe = cached_recipe(&mut work.worker, work.node, bound).expect("cached recipe lookup");
    assert_eq!(usize::from(output_rows(&work.worker, &NodeTable::Empty)), 0);
    release_temporaries(&mut work.worker, 0.into());
    work.driver
        .run(
            &work.plan,
            work.node,
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        )
        .expect("evaluation succeeds");
    let output = crate::run::service::table(&work.worker, work.node);
    assert!(matches!(output, NodeTable::Materialized(_)));
    assert_eq!(u64::from(counts(&work.worker).step_runs), 1);
}
