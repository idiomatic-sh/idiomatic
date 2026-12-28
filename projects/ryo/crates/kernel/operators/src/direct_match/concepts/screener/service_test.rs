//! Unit proofs for `ScreenerService`.

mod token_and_tables;

use super::factory;
use super::interface::ScreenerServicePort;
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::flow_reachability;
use crate::direct_match::schema::SourceBytes;
use crate::direct_match::schema::internal::{LiteralScreen, RegexScreen, RegexScreenEntry};
use instrumentation::Off;
use ryo_language::{Flag, KindBits};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
    MatchPlan, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_ryoql::query_tokens::types::WordText;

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

fn check(subject: &impl ScreenerServicePort) {
    let comp = compiler::factory::new(Off);
    let program = comp
        .compile_with_capabilities(&[], test_caps(), &[])
        .expect("empty program compiles");
    let mut scratch = subject.new_scratch();
    let admitted = subject.screen_file(
        &mut scratch,
        &program,
        "sample.rs".into(),
        SourceBytes(b"fn main() {}"),
    );
    assert_eq!(admitted, Flag::Lowered);
    let flags = subject.file_flags(&scratch);
    assert_eq!(flags.needs_tokens, Flag::Lowered);
    assert_eq!(flags.needs_cfg, Flag::Lowered);
    assert_eq!(subject.active_view(&scratch).admitted, &[]);
    assert_eq!(
        subject.mark_hit_rules_with_spans(&mut scratch, &program, &[]),
        Flag::Lowered
    );
}

#[test]
fn screener_rejects_empty_program_and_reports_flags() {
    let reach = flow_reachability::factory::new(Off);
    let eval = evaluator::factory::new(reach, Off);
    let svc = factory::new(eval, Off);
    check(&svc);
}

#[test]
fn unicode_char_class_screen_matches_adjacent_multibyte_utf8_at_every_swar_alignment() {
    let comp = compiler::factory::new(Off);
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Line,
                kinds: Vec::new(),
                tests: vec![StructuralTest::Matches(WordText::from("[一-丁]"))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let program = comp
        .compile_with_capabilities(&[], test_caps(), &[plan])
        .expect("compile unicode char-class plan");
    assert!(
        matches!(
            &program.body.regex_screen,
            RegexScreen::Patterns { entries, .. }
                if entries
                    .iter()
                    .any(|entry| matches!(entry, RegexScreenEntry::CharClass { .. }))
        ),
        "expected [一-丁] to lower into RegexScreenEntry::CharClass"
    );

    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener = factory::new(eval, Off);
    let mut scratch = screener.new_scratch();

    for offset in 0_usize..16_usize {
        let pad = "a".repeat(offset);
        let adjacent = format!("{pad}一中");
        assert_eq!(
            screener.screen_file(
                &mut scratch,
                &program,
                "sample.py".into(),
                SourceBytes(adjacent.as_bytes())
            ),
            Flag::Raised,
            "adjacent multibyte UTF-8 \"一中\" must match [一-丁] at byte offset {offset}"
        );
        let two_then_three = format!("{pad}é一中");
        assert_eq!(
            screener.screen_file(
                &mut scratch,
                &program,
                "sample.py".into(),
                SourceBytes(two_then_three.as_bytes()),
            ),
            Flag::Raised,
            "2-byte + 3-byte UTF-8 \"é一中\" must match [一-丁] at byte offset {offset}"
        );
        let four_then_three = format!("{pad}😀一中");
        assert_eq!(
            screener.screen_file(
                &mut scratch,
                &program,
                "sample.py".into(),
                SourceBytes(four_then_three.as_bytes()),
            ),
            Flag::Raised,
            "4-byte + 3-byte UTF-8 \"😀一中\" must match [一-丁] at byte offset {offset}"
        );
        let non_matching = format!("{pad}中中");
        assert_eq!(
            screener.screen_file(
                &mut scratch,
                &program,
                "sample.py".into(),
                SourceBytes(non_matching.as_bytes()),
            ),
            Flag::Lowered,
            "non-matching UTF-8 \"中中\" must not match [一-丁] at byte offset {offset}"
        );
    }
}

fn source_literal_plan(word: String) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![StructuralTest::Source(WordText::from(word))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn literal_chunk_overlapping_scan_is_linear_and_exact_on_overlapping_needles() {
    let comp = compiler::factory::new(Off);
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener = factory::new(eval, Off);
    let mut scratch = screener.new_scratch();

    // 1. Long repetitive needle ("a" * 2000) + absent "bbbbbb" on "a" * 4000 must compile and
    // scan linearly in a single forward pass with zero O(M^2) rewind or prefix-set blowup.
    let long_a = "a".repeat(2_000);
    let plans = vec![
        source_literal_plan(long_a),
        source_literal_plan("bbbbbb".to_owned()),
    ];
    let prog = comp
        .compile_with_capabilities(&[], test_caps(), &plans)
        .expect("compile long repetitive literal screen");
    assert!(
        matches!(
            &prog.body.literal_screen,
            LiteralScreen::Automaton { chunks, .. } if !chunks.is_empty()
        ),
        "long repetitive needles must compile into Aho-Corasick LiteralChunk"
    );

    let hay_4000 = "a".repeat(4_000);
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &prog,
            "rep.rs".into(),
            SourceBytes(hay_4000.as_bytes())
        ),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view(&scratch).admitted,
        &[Flag::Raised, Flag::Lowered]
    );

    let hay_1999 = "a".repeat(1_999);
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &prog,
            "rep.rs".into(),
            SourceBytes(hay_1999.as_bytes())
        ),
        Flag::Lowered
    );
    assert_eq!(
        screener.active_view(&scratch).admitted,
        &[Flag::Lowered, Flag::Lowered]
    );

    assert_eq!(
        screener.screen_file(&mut scratch, &prog, "rep.rs".into(), SourceBytes(b"bbbbbb")),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view(&scratch).admitted,
        &[Flag::Lowered, Flag::Raised]
    );
}

#[test]
fn literal_chunk_overlapping_scan_preserves_substring_parity() {
    let comp = compiler::factory::new(Off);
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener = factory::new(eval, Off);
    let mut scratch = screener.new_scratch();

    let overlap_plans = vec![
        source_literal_plan("abcdef".to_owned()),
        source_literal_plan("cdefgh".to_owned()),
        source_literal_plan("defg".to_owned()),
        source_literal_plan("bcde".to_owned()),
    ];
    let overlap_prog = comp
        .compile_with_capabilities(&[], test_caps(), &overlap_plans)
        .expect("compile overlapping literal screen");
    assert!(
        matches!(
            &overlap_prog.body.literal_screen,
            LiteralScreen::Automaton { chunks, .. } if !chunks.is_empty()
        ),
        "overlapping needles must compile into Aho-Corasick LiteralChunk"
    );

    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &overlap_prog,
            "ov.rs".into(),
            SourceBytes(b"abcdefgh")
        ),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view(&scratch).admitted,
        &[Flag::Raised, Flag::Raised, Flag::Raised, Flag::Raised]
    );

    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &overlap_prog,
            "ov.rs".into(),
            SourceBytes(b"abcdef")
        ),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view(&scratch).admitted,
        &[Flag::Raised, Flag::Lowered, Flag::Lowered, Flag::Raised]
    );

    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &overlap_prog,
            "ov.rs".into(),
            SourceBytes(b"acdefgh")
        ),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view(&scratch).admitted,
        &[Flag::Lowered, Flag::Raised, Flag::Raised, Flag::Lowered]
    );
}

fn line_regex_plan(pattern: &str) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Line,
                kinds: Vec::new(),
                tests: vec![StructuralTest::Matches(WordText::from(pattern))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn general_regex_chunks_batch_and_match_independently_across_files() {
    let comp = compiler::factory::new(Off);
    let plans = vec![
        line_regex_plan(r"ab\d{2}[a-z]{2}"),
        line_regex_plan(r"cd\d{3}:\d{3}"),
        line_regex_plan("xy[A-Z]{2}:[0-9]{2}"),
        line_regex_plan("ef[a-f]{2}:[0-9]{2}"),
    ];
    let prog = comp
        .compile_with_capabilities(&[], test_caps(), &plans)
        .expect("compile general regex plans");
    assert!(
        matches!(
            &prog.body.regex_screen,
            RegexScreen::Patterns { entries, .. }
                if entries.iter().any(|entry| matches!(entry, RegexScreenEntry::General(_)))
        ),
        "general regex screen entries must preserve individual prefiltered regexes"
    );

    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener = factory::new(eval, Off);
    let mut scratch = screener.new_scratch();

    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &prog,
            "a.py".into(),
            SourceBytes(b"nothing matches here")
        ),
        Flag::Lowered
    );
    assert_eq!(
        screener.active_view(&scratch).admitted,
        &[Flag::Lowered, Flag::Lowered, Flag::Lowered, Flag::Lowered]
    );

    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &prog,
            "b.py".into(),
            SourceBytes(b"x = ab42cd\ny = efae:99\n"),
        ),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view(&scratch).admitted,
        &[Flag::Raised, Flag::Lowered, Flag::Lowered, Flag::Raised]
    );

    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &prog,
            "c.py".into(),
            SourceBytes(b"cd123:456 and xyAB:07"),
        ),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view(&scratch).admitted,
        &[Flag::Lowered, Flag::Raised, Flag::Raised, Flag::Lowered]
    );
}

#[test]
fn literal_free_unanchored_regex_patterns_skip_whole_file_general_nfa_screen() {
    let comp = compiler::factory::new(Off);
    let plans = vec![
        line_regex_plan(r"^(?:[-+]?\.[0-9]+|[-+]?[0-9]+\.[0-9]+)$"),
        line_regex_plan("^0o?[0-7]+$"),
        line_regex_plan(r"[^\r\n]+\r?\n(?:\r?\n){2,}(\r?\n)"),
        line_regex_plan(r"[a-z]{2}\d{2}[a-z]{2}"),
    ];
    let prog = comp
        .compile_with_capabilities(&[], test_caps(), &plans)
        .expect("compile literal-free regex plans");
    assert!(
        !matches!(
            &prog.body.regex_screen,
            RegexScreen::Patterns { entries, .. }
                if entries.iter().any(|entry| matches!(entry, RegexScreenEntry::General(_)))
        ),
        "literal-free unanchored regex patterns must never emit slow whole-file General NFA screens"
    );
}
