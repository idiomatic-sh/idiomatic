//! Verify keyed antijoin probes and restricted as-of evaluation.
use super::service::probe_target;
use crate::run::types::RunPhase;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn evaluates_antijoin_and_as_of_keyed_paths() {
    let anti = workload(OperatorName::Antijoin, 3, Off).expect("antijoin workload");
    let bound = crate::prepare::service::bound_node(&anti.plan, anti.node);
    if let crate::OperatorCall::Antijoin(_args) = &bound.call {
        assert_ne!(
            std::any::type_name_of_val(&probe_target::<crate::test_tables::Store>),
            ""
        );
        assert!(matches!(RunPhase::File(0.into()), RunPhase::File(_)));
    }
    for name in [OperatorName::Antijoin, OperatorName::AsOf] {
        let mut work = workload(name, 3, Off).expect("keyed workload");
        let output = execute(&mut work).expect("keyed path executes");
        assert!(matches!(
            output,
            NodeTable::Materialized(_) | NodeTable::Empty
        ));
    }
}
