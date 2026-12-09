//! Unit tests for crossing column projection and literal-key filter extraction.

use crate::cases::single_pack;
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::expansion::types::ExpansionAccess;
use crate::partition::concepts::filters::service::{crossing_columns, crossing_keys};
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
    let expanded = ExpansionService::new(Off).expand(ExpandRequest {
        pack: &pack,
        context: &ExpansionAccess {
            catalog: &CatalogService,
            operators: &OperatorCatalogService::new(Off),
        },
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let last = StepNumber::from(calls(&expanded.steps).len() - 1);
    let src = StepNumber::from(1_usize);
    let cols = crossing_columns(&expanded.steps, RuleOrdinal::from(0_u32), src, &[last]);
    assert!(!cols.0.is_empty());
    let keys = crossing_keys(&expanded.steps, RuleOrdinal::from(0_u32), src, &[last]);
    assert_eq!(keys.len(), 1);
}
