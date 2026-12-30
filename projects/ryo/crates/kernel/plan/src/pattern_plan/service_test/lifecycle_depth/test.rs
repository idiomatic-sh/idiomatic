//! R3.13 stack-safety test: depth-3,000 pattern parse -> clone -> lower -> drop on a 512 KiB stack.

use super::super as parent;
use crate::pattern_plan::concepts::pattern_lowerer;
use crate::pattern_plan::factory;
use crate::pattern_plan::interface::PatternPlanServicePort as _;
use instrumentation::Off;
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::PatternLibrary;
use std::thread::Builder as ThreadBuilder;

#[test]
fn r3_13_depth_3000_pattern_parse_clone_lower_drop_on_512kib_stack() {
    const DEPTH: usize = 3_000;
    let handle = ThreadBuilder::new()
        .name(String::from("r3-13-plan-512k"))
        .stack_size(512 * 1024)
        .spawn(|| {
            let mut src = String::with_capacity(DEPTH * 16 + 32);
            src.push_str("match r: block");
            for _ in 0..DEPTH {
                src.push_str(" { child: block");
            }
            for _ in 0..DEPTH {
                src.push_str(" }");
            }
            src.push_str("; emit r;");

            let vocab = KindVocabulary {
                grammar: Vec::new(),
                roots: vec![KindWord::from("block".to_owned())],
                language: LanguageName::from("test".to_owned()),
                kinds: vec![
                    KindWord::from("unused".to_owned()),
                    KindWord::from("block".to_owned()),
                ],
                fields: vec![
                    FieldWord::from(String::new()),
                    FieldWord::from("child".to_owned()),
                ],
                fixed: Vec::new(),
            };
            let tokens = ryo_ryoql::query_tokens::factory::new(Off);
            let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
            let parsed = parser
                .parse_program(src.as_str().into())
                .expect("depth-3000 query parses iteratively");
            let cloned_ast = parsed.clone();
            drop(parsed);

            let tokens_plan = ryo_ryoql::query_tokens::factory::new(Off);
            let parser_plan = ryo_ryoql::factory::new(tokens_plan, PatternLibrary::empty(), Off);
            let lowerer =
                crate::pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
            let planner = factory::new(parser_plan, lowerer, Off);
            let plan = planner
                .lower_with_capabilities(
                    src.as_str().into(),
                    &vocab,
                    Count(8),
                    parent::sample_caps(),
                )
                .expect("depth-3000 query lowers iteratively");
            let cloned_plan = plan.clone();

            let mut depth = 0_usize;
            let mut cur = &cloned_plan.first.root;
            while let Some(edge) = cur.edges.first() {
                depth += 1;
                cur = &edge.target;
            }
            assert_eq!(depth, DEPTH, "lowered & cloned plan preserves depth 3,000");
            drop(cloned_plan);
            drop(plan);
            drop(cloned_ast);
        })
        .expect("spawn 512 KiB stack test thread");
    handle
        .join()
        .expect("depth-3000 parse -> clone -> lower -> drop must not overflow 512 KiB stack");
}
