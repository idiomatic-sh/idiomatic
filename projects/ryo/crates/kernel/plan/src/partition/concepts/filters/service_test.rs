//! Unit tests for crossing column projection and literal-key filter extraction.

use super::types::CrossingProjection;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::partition::concepts::filters::interface::FiltersServicePort;
use crate::partition::types::{CrossingKey, KeyBytes};
use instrumentation::Off;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;

use ryo_table::table::schema::ColumnNumber;

#[test]
fn crossing_filters_extract_read_columns_and_symbol_keys() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::filters::service::project_crossing";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(
        setup::columns(log.clone()),
        log.clone(),
    ));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

fn check(service: &impl FiltersServicePort) {
    let query = "let a = select id, text, file, span from \"syntax-tree\";\n\
                 let b = select id, text from \"syntax-tree\";\n\
                 let j = select a.id as id, a.file as file, a.span as span from a as a join b as b on a.text = b.text where a.text = \"target\";\n\
                 emit j subject \"file\" key(\"span\");";
    let pack = lower_fixture::single_pack("r0", query);
    let ops = setup::operators(Off);
    let expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let last = StepNumber::from(expanded.steps[..].len() - 1);
    let src = StepNumber::from(1_usize);
    let expected = CrossingProjection {
        columns: ColumnSet([0_u32, 1, 2, 3].map(ColumnNumber::from).into()),
        keys: vec![CrossingKey {
            column: ColumnNumber::from(1_u32),
            text: KeyBytes::from(ryo_symbols::lookup::types::TextBytes::from(
                b"target".as_slice(),
            )),
        }],
    };
    assert_eq!(
        service.project_crossing(&expanded.steps, RuleOrdinal::from(0_u32), src, &[last]),
        expected
    );
}
