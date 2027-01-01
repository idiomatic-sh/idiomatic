//! Unit proofs for `TokenRootsService`.

use super::factory;
use super::interface::TokenRootsServicePort;
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::vm_fused::schema::ChunkPrefilter;
use instrumentation::Off;
use ryo_language::KindBits;
use ryo_plan::pattern_plan::types::{
    CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
    MatchPlan, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};

const fn test_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    }
}

fn check(subject: &impl TokenRootsServicePort) {
    let mut scratch = subject.new_scratch();
    subject.reset_file(&mut scratch);
}

#[test]
fn token_roots_service_initializes_empty_program_cleanly() {
    let service = factory::new(Off);
    check(&service);
    let comp = compiler::factory::new(Off);
    let program = comp
        .compile_with_capabilities(&[], test_caps(), &[])
        .expect("empty program compiles");
    assert!(program.body.node_token_dispatch.is_empty());
    assert!(program.body.node_any_token_dispatch.exact.map.is_empty());
    assert!(program.body.node_any_token_dispatch.regex_chunks.is_empty());
    assert!(
        program
            .body
            .node_any_token_dispatch
            .min_len
            .entries
            .is_empty()
    );
    assert!(
        program
            .body
            .node_any_token_dispatch
            .exclude_prefixes
            .entries
            .is_empty()
    );
    assert!(
        program
            .body
            .node_any_token_dispatch
            .exact_line
            .map
            .is_empty()
    );
    assert!(
        program
            .body
            .node_any_token_dispatch
            .owner_kind
            .map
            .is_empty()
    );
    assert!(program.body.node_any_token_dispatch.kind_only.is_empty());
}

#[test]
fn fused_bucket_preserves_unicode_case_fold_kelvin_and_long_s() {
    let make_plan = |pat: &str| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(1)],
                tests: vec![StructuralTest::Matches(WordText::from(pat.to_owned()))],
                edges: vec![],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![],
            or_groups: vec![],
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![],
    };

    let comp = compiler::factory::new(Off);
    let program = comp
        .compile_with_capabilities(
            &[],
            test_caps(),
            &[make_plan(r"(?i)\bclick\b"), make_plan(r"(?i)\bpass\b")],
        )
        .expect("compile fused bucket");
    let bucket = program
        .body
        .flat_token_dispatch
        .get(1)
        .expect("kind 1 flat token bucket");
    let chunks = &bucket.regex_chunks;
    assert!(
        !chunks.is_empty(),
        "case-insensitive k/s rules must compile into fused regex chunks"
    );
    assert!(
        chunks
            .iter()
            .all(|chunk| matches!(chunk.prefilter, ChunkPrefilter::AsciiCaseInsensitive(_))),
        "case-insensitive k/s rules must use SIMD AhoCorasick prefilter with Unicode fold sentinels"
    );
    let kelvin_hay = "clic\u{212a}".as_bytes();
    let long_s_hay = "pa\u{017f}s".as_bytes();
    let miss_hay = "unrelated".as_bytes();
    let matches_any = |hay: &[u8]| {
        chunks.iter().any(|chunk| {
            let pre_ok = match &chunk.prefilter {
                ChunkPrefilter::None => true,
                ChunkPrefilter::AsciiCaseInsensitive(ac) => ac.0.is_match(hay),
            };
            pre_ok && chunk.set.0.is_match(hay)
        })
    };
    assert!(
        matches_any(kelvin_hay),
        "U+212A Kelvin sign must match (?i)click"
    );
    assert!(matches_any(long_s_hay), "U+017F long-s must match (?i)pass");
    assert!(!matches_any(miss_hay), "unrelated text must not match");
}
