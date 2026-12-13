//! Unit tests for statement and memoized fragment lowering.

use crate::cases::{TestEventLog, count_enters, count_leaves, pack_rule, parse_modules};
use crate::expansion::concepts::state::types::ModuleRef;
use crate::expansion::concepts::statements::service::lookup_fragment;
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::lower::types::PackPrograms;
use instrumentation::Off;
use ryo_operators::OperatorCatalogService;
use ryo_relations::CatalogService;
use ryo_ryoql::parse::service::fragments as parsed_fragments;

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
    let fragments = parse_modules(&[("frag", fragment)]);
    let _found =
        lookup_fragment(parsed_fragments(&fragments), ModuleRef("frag")).expect("frag present");

    let pack = PackPrograms {
        rules: vec![pack_rule(0, "r0", rule)],
        fragments,
    };
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let log = TestEventLog::default();
    let owner = ExpansionService::new(CatalogService, ops, log.clone());
    let point = "ryo_plan::expansion::concepts::statements::service::build_fragment_scope";
    assert_eq!(count_enters(&log.events(), point), 0);
    let expanded = owner.expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert_eq!(
        count_enters(&log.events(), point),
        1,
        "the repeated invocation must hit the memoized step"
    );
    assert_eq!(count_leaves(&log.events(), point), 1);
    assert!(expanded.unplanned.is_empty());
    assert!(calls(&expanded.steps).len() >= 3);
}
