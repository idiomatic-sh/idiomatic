//! R4.11 stack-safety test: depth-3,000 pattern parse -> clone -> plan -> direct-compile -> drop
//! on a 512 KiB stack (verifying iterative `compile_root_shape` and iterative `CompiledShape::drop`).

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::errors::DirectCompileError;
use super::super::harness::fixtures::{self as harness, QuietKit};
use instrumentation::Off;
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::PatternLibrary;
use std::thread::Builder;

#[test]
fn r4_11_depth_3000_parse_clone_plan_direct_compile_drop_on_512kib_stack() {
    const DEPTH: usize = 3_000;
    let handle = Builder::new()
        .name(String::from("r4-11-compile-512k"))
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
            let planner = ryo_plan::factory::new(
                parser_plan,
                ryo_plan::pattern_lower::factory::new(
                    ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                    Off,
                ),
                Off,
            );
            let plan = planner
                .lower_with_capabilities(
                    src.as_str().into(),
                    &vocab,
                    Count(8),
                    harness::test_caps(),
                )
                .expect("depth-3000 query lowers iteratively");
            let cloned_plan = plan.clone();

            // Direct compilation MUST run `compile_root_shape` across all 3,000 levels iteratively,
            // reject cleanly at the VM register guard (`MAX_VM_REGS`) instead of overflowing 512 KiB,
            // and drop the depth-3,000 `CompiledShape` iteratively without stack overflow.
            let comp = compiler::factory::new(QuietKit);
            let compile_err = comp
                .compile_with_capabilities(&[], harness::test_caps(), &[cloned_plan])
                .expect_err("depth-3000 shape exceeds MAX_VM_REGS cleanly without stack overflow");
            assert_eq!(compile_err, DirectCompileError::InvalidCapture);

            drop(plan);
            drop(cloned_ast);
        })
        .expect("spawn 512 KiB stack test thread");
    handle
        .join()
        .expect("depth-3000 parse -> clone -> plan -> direct-compile -> drop must not overflow 512 KiB stack");
}
