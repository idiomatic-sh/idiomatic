//! Unit proofs for `prepare::concepts::prefix::service` CSR compilation and deduplication.
#![cfg(test)]

use super::interface::PrefixServicePort as _;
use super::types::{
    MatcherPlan, PrefixCondition, PrefixDispatchOffset, PrefixMatcher, PrefixMatcherId,
};
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix_anchors::service::build_kind_dispatch;
use crate::prepare::types::BoundGraph;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::types::Presence;

#[test]
fn empty_graph_compiles_empty_program_and_csr_dispatch_indexes_kinds() {
    let dict = ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let kit = instrumentation::Off;
    let owner = crate::PrepareService::new(
        crate::KernelsService::new(
            &crate::OperatorCatalogService::new(crate::OperatorItems::all(), kit),
            crate::CompareService::new(crate::FunctionItems::all(), kit),
            ryo_symbols::factory::new(kit),
            kit,
        ),
        ryo_symbols::factory::new(kit),
        kit,
    );
    let empty = owner.compile_program(&BoundGraph::default(), &[], &dict);
    assert!(empty.matchers.is_empty());
    assert!(empty.kind_offsets.is_empty());

    let matchers = [
        PrefixMatcher {
            relation: 0.into(),
            edges_relation: None,
            plan: MatcherPlan::SingleNode {
                required_kinds: Box::from([LiteralWord(10)]),
                condition: PrefixCondition::Always,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
            },
        },
        PrefixMatcher {
            relation: 0.into(),
            edges_relation: None,
            plan: MatcherPlan::SingleNode {
                required_kinds: Box::from([LiteralWord(10), LiteralWord(20)]),
                condition: PrefixCondition::Always,
                reads_base_text: Presence::Absent,
                needs_text: Presence::Absent,
                needs_span: Presence::Absent,
            },
        },
    ];
    let kind_words = [CellWord::from(10_u64), CellWord::from(20_u64)];
    let mut offsets: Vec<PrefixDispatchOffset> = Vec::new();
    let mut entries: Vec<PrefixMatcherId> = Vec::new();
    build_kind_dispatch(&matchers, &kind_words, &mut offsets, &mut entries);
    assert_eq!(
        offsets,
        vec![
            PrefixDispatchOffset(0),
            PrefixDispatchOffset(2),
            PrefixDispatchOffset(3)
        ]
    );
    assert_eq!(
        entries,
        vec![PrefixMatcherId(0), PrefixMatcherId(1), PrefixMatcherId(1)]
    );
}
