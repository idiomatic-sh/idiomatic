//! Heap allocation benchmark for `PatternLowerServicePort`.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_plan::pattern_lower::{factory as lower_factory, interface::PatternLowerServicePort as _};
use ryo_plan::pattern_plan::{
    concepts::pattern_lowerer::factory as lowerer_factory,
    types::{
        CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
        SlotNames, StructuralMatch, StructuralTest,
    },
};
use ryo_relations::description::types::{
    KindBits, KindVocabulary, KindWord, LanguageName, MultiValuedFields, WordText,
};
use ryo_relations::table::types::Count;
use std::hint;

/// Measure `PatternLowerServicePort::finalize_clause` with a fresh heap profiler.
fn measure_pattern_lower() -> Result<(), String> {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("unit")),
        kinds: vec![KindWord::from(String::from("root"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let lower = lower_factory::new(lowerer_factory::new(Off), Off);
    let template = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits::from(0_u16)],
            line_spatial: LineSpatialFilter::Any,
            tests: vec![StructuralTest::Source(WordText::from("abc"))],
            edges: Vec::new(),
            capture: CaptureMode::Project,
        },
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let names = SlotNames(vec![WordText::from("x")]);
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let finalized = hint::black_box(
            lower
                .finalize_clause(
                    hint::black_box(template),
                    hint::black_box(names),
                    &vocabulary,
                    Count(1),
                    MultiValuedFields::EMPTY,
                )
                .map_err(|error| format!("finalize_clause failed: {error:?}"))?,
        );
        assert_eq!(
            finalized.root.capture,
            CaptureMode::Project,
            "expected Project capture mode"
        );
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "pattern lower must retain zero live bytes"
    );
    ryo_replay::emit_allocation_sample(
        "pattern_lower/finalize_clause",
        after.max_bytes.saturating_sub(before.curr_bytes),
        after.total_blocks.saturating_sub(before.total_blocks),
        after.total_bytes.saturating_sub(before.total_bytes),
    );
    Ok(())
}

ryo_replay::allocation_cases! {
    fn finalizing_pattern_clause_retains_zero_bytes() {
        measure_pattern_lower();
    }
}
