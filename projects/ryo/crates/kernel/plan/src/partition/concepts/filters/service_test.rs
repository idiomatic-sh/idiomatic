//! Unit tests for crossing column projection and literal-key filter extraction.

use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::calls;
use crate::lower::service_test::lower_fixture::single_pack;
use crate::partition::concepts::filters::service::CrossingFilters;
use instrumentation::Off;
use ryo_operators::{OperatorCatalogService, RuleOrdinal, StepNumber};
use ryo_relations::CatalogService;

#[test]
fn crossing_filters_extract_read_columns_and_symbol_keys() {
    let query = "let a = select id, text, file, span from \"syntax-tree\";\n\
                 let b = select id, text from \"syntax-tree\";\n\
                 let j = select a.id as id, a.file as file, a.span as span from a as a join b as b on a.text = b.text where a.text = \"target\";\n\
                 emit j subject \"file\" key(\"span\");";
    let pack = single_pack("r0", query);
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let expanded = crate::lower::service_test::lower_fixture::expansion(CatalogService, ops, Off)
        .expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
    let last = StepNumber::from(calls(&expanded.steps).len() - 1);
    let src = StepNumber::from(1_usize);
    let log = TestEventLog::default();
    let owner = CrossingFilters::new(log.clone());
    let result = owner.project_crossing(&expanded.steps, RuleOrdinal::from(0_u32), src, &[last]);
    let kept: Vec<_> = result.columns.0.iter().copied().map(u32::from).collect();
    assert_eq!(kept, vec![0, 1, 2, 3]);
    let [key] = result.keys.as_slice() else {
        panic!("expected one literal key")
    };
    assert_eq!(u32::from(key.column), 1);
    let text: &[u8] = crate::partition::service::bytes(&key.text).into();
    assert_eq!(text, b"target");
    let point = "ryo_plan::partition::concepts::filters::service::project_crossing";
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}
