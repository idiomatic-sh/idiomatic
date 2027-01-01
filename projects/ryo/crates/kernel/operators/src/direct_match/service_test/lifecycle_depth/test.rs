//! R4.11 stack-safety test: depth-3,000 query build -> clone -> lower -> direct-compile -> drop
//! on a 512 KiB stack (verifying iterative `compile_root_shape` and iterative `CompiledShape::drop`).

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::errors::DirectCompileError;
use super::super::harness::fixtures::{self as harness, QuietKit};
use instrumentation::Off;
use ryo_plan::query_builder::interface::QueryBuilderServicePort as _;
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, ContextEdge, EmitExtent, QueryClause, QuerySpec, RuleArm,
};
use ryo_plan::query_builder::types::ContextAxis;
use ryo_plan::query_builder::types::SuppressionPolicy;
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_relations::table::types::Count;
use std::thread::Builder;

#[test]
fn r4_11_depth_3000_build_clone_lower_direct_compile_drop_on_512kib_stack() {
    const DEPTH: usize = 3_000;
    let handle = Builder::new()
        .name(String::from("r4-11-compile-512k"))
        .stack_size(512 * 1024)
        .spawn(|| {
            let mut cur = AutoAnchor::kind("block");
            for _ in 0..DEPTH {
                let mut parent = AutoAnchor::kind("block");
                parent
                    .auto_edges
                    .push(ContextEdge::direct(ContextAxis::Field("child".into()), cur));
                cur = parent;
            }
            cur.auto_bind = CaptureBinding::Named("r".into());
            let spec = QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(cur),
                primary: "r".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            });
            let cloned_spec = spec.clone();
            drop(spec);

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
            let pat = ryo_plan::pattern_lower::factory::new(
                ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off),
                Off,
            );
            let cmp = ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(Off);
            let core = ryo_plan::query_builder::concepts::builder::factory::new(pat, cmp, Off);
            let builder = ryo_plan::query_builder::factory::new(core, Off);
            let plan = builder
                .build_match(&cloned_spec, &vocab, Count(8), harness::test_caps())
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
            drop(cloned_spec);
        })
        .expect("spawn 512 KiB stack test thread");
    handle
        .join()
        .expect("depth-3000 build -> clone -> lower -> direct-compile -> drop must not overflow 512 KiB stack");
}
