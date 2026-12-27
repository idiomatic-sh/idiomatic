//! Unit proof for `WalkPassServicePort`.

use super::factory;
use super::interface::WalkPassServicePort;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::{
    compiler, evaluator, flow_reachability, screener, token_roots,
};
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

struct NoopPolicy;

impl PolicyServicePort for NoopPolicy {
    type Facts = ();

    fn prepare(&self, _source: ByteSlice<'_>, _annotations: &[ScopedAnnotation], _facts: &mut ()) {}

    fn decide(&self, _facts: &Self::Facts, _request: SuppressionRequest<'_>) -> Disposition {
        Disposition::Publish
    }
}

fn check(mut subject: impl WalkPassServicePort) {
    let comp = compiler::factory::new(Off);
    let program = comp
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
        .expect("empty program compiles");
    assert_eq!(
        subject.screen_file(&program, FileContext::from("a.rs"), SourceBytes(b"")),
        Flag::Lowered
    );
    assert_eq!(subject.file_flags().needs_tokens, Flag::Lowered);
    assert_eq!(
        subject.mark_hit_rules_with_spans(&program, &[]),
        Flag::Lowered
    );
}

#[test]
fn walk_pass_screens_empty_program_and_reports_flags() {
    let policy = NoopPolicy;
    let eval = evaluator::factory::new(&policy, flow_reachability::factory::new(Off), Off);
    let sc = screener::factory::new(eval, Off);
    let tr = token_roots::factory::new(Off);
    check(factory::new(sc, tr, Off));
}
