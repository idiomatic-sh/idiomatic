//! Contract proofs for `WalkRunnerServicePort`.

use super::concepts::walk_pass::factory as walk_pass_factory;
use super::factory;
use super::interface::WalkRunnerServicePort;
use crate::direct_match::concepts::compiler::factory as compiler_factory;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator::factory as evaluator_factory;
use crate::direct_match::concepts::flow_reachability::factory as flow_factory;
use crate::direct_match::concepts::matcher::factory as matcher_factory;
use crate::direct_match::concepts::screener::factory as screener_factory;
use crate::direct_match::concepts::token_roots::factory as token_roots_factory;
use crate::direct_match::concepts::trie_dispatch::factory as trie_dispatch_factory;
use crate::direct_match::schema::{FileContext, SourceBytes};
use instrumentation::Off;
use ryo_language::Flag;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, ScopedAnnotation, SuppressionRequest,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};

struct QuietPolicy;

impl PolicyServicePort for QuietPolicy {
    type Facts = usize;

    fn prepare(&self, source: ByteSlice<'_>, annotations: &[ScopedAnnotation], facts: &mut usize) {
        let raw: &[u8] = source.into();
        *facts = raw.len() + annotations.len();
    }

    fn decide(&self, facts: &usize, request: SuppressionRequest<'_>) -> Disposition {
        let total = *facts + usize::try_from(request.span.end.0).unwrap_or(0);
        if total == usize::MAX {
            Disposition::Suppress
        } else {
            Disposition::Publish
        }
    }
}

/// Shared contract proof exercised by unit and suite tests.
fn check(subject: &mut impl WalkRunnerServicePort) {
    let compiler = compiler_factory::new(Off);
    let program = compiler
        .compile_with_capabilities(
            &[],
            ProviderCapabilities {
                supported_properties: SyntaxPropertyMask::ALL,
                token_properties: SyntaxPropertyMask::ALL,
                static_name_raw_bytes: RawNameNormalization::Normalized,
                string_decoded_source: StringDecodedSource::LocalSpan,
                multi_valued_fields: MultiValuedFields::EMPTY,
            },
            &[],
        )
        .expect("compile empty pack");
    let admitted = subject.screen_file(&program, FileContext::from("empty.rs"), SourceBytes(b""));
    assert_eq!(admitted, Flag::Lowered);
    let flags = subject.file_flags();
    assert_eq!(flags.needs_tokens, Flag::Lowered);
    assert_eq!(flags.needs_cfg, Flag::Lowered);
}

#[test]
fn walk_runner_screens_empty_program_without_demands() {
    let policy = QuietPolicy;
    let sc_eval = evaluator_factory::new(&policy, flow_factory::new(Off), Off);
    let eval = evaluator_factory::new(&policy, flow_factory::new(Off), Off);
    let pass = walk_pass_factory::new(
        screener_factory::new(sc_eval, Off),
        token_roots_factory::new(Off),
        Off,
    );
    let mut runner = factory::new(
        pass,
        matcher_factory::new(Off),
        trie_dispatch_factory::new(Off),
        eval,
        Off,
    );
    check(&mut runner);
}
