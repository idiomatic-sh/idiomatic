//! Unit tests for statement and memoized fragment lowering.

use crate::cases::{pack_rule, parse_modules};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::expansion::types::ExpansionAccess;
use crate::lower::types::PackPrograms;
use instrumentation::Off;
use ryo_operators::OperatorCatalogService;
use ryo_relations::CatalogService;

#[test]
fn lowering_inlines_and_memoizes_imported_fragment_calls() {
    let fragment = "input src: relation<id: node, file: file, span: span>;\n\
                    output relation<id: node, file: file, span: span>;\n\
                    let kept = select id, file, span from src;\n\
                    return kept;";
    let rule = "import f from \"frag\";\n\
                let base = select id, file, span from \"syntax-tree\";\n\
                let a = f(src=base);\n\
                let b = f(src=base);\n\
                let both = union(left=a, right=b);\n\
                emit both subject \"file\" key(\"span\");";
    let pack = PackPrograms {
        rules: vec![pack_rule(0, "r0", rule)],
        fragments: parse_modules(&[("frag", fragment)]),
    };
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
    assert!(expanded.unplanned.is_empty());
    assert!(calls(&expanded.steps).len() >= 3);
}
