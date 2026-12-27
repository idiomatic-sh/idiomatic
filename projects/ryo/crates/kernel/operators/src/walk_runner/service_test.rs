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
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};

/// Shared contract proof exercised by unit and suite tests.
fn check(subject: &impl WalkRunnerServicePort) {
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
                escape_introducers: EscapeIntroducers::Backslash,
                binding_target_source: BindingTargetSource::Verbatim,
                scoped_directives: DirectiveSupport::Unsupported,
                binding_root_axis: BindingRootSupport::Unsupported,
            },
            &[],
        )
        .expect("compile empty pack");
    let mut scratch = subject.new_scratch();
    let admitted = subject.screen_file(
        &mut scratch,
        &program,
        FileContext::from("empty.rs"),
        SourceBytes(b""),
    );
    assert_eq!(admitted, Flag::Lowered);
    let flags = subject.file_flags(&scratch);
    assert_eq!(flags.needs_tokens, Flag::Lowered);
    assert_eq!(flags.needs_cfg, Flag::Lowered);
}

#[test]
fn walk_runner_screens_empty_program_without_demands() {
    let sc_eval = evaluator_factory::new(flow_factory::new(Off), Off);
    let eval = evaluator_factory::new(flow_factory::new(Off), Off);
    let pass = walk_pass_factory::new(
        screener_factory::new(sc_eval, Off),
        token_roots_factory::new(Off),
        Off,
    );
    let runner = factory::new(
        pass,
        matcher_factory::new(Off),
        trie_dispatch_factory::new(Off),
        eval,
        Off,
    );
    check(&runner);
}
