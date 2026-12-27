# idiomatic-sh-ryo-operators

Zero-copy file-walk operators for Ryo covering pre-parse file screening, fused `DispatchTrie` node dispatch, structural axis matching with seal quantification, and single-pass predicate and flow-reachability evaluation.

## Usage example

```rust
use instrumentation::Off;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_operators::direct_match::concepts::compiler;
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;

let compiler = compiler::factory::new(Off);
let caps = ProviderCapabilities {
    supported_properties: SyntaxPropertyMask::ALL,
    token_properties: SyntaxPropertyMask::ALL,
    static_name_raw_bytes: RawNameNormalization::Normalized,
    string_decoded_source: StringDecodedSource::LocalSpan,
    multi_valued_fields: MultiValuedFields::EMPTY,
    escape_introducers: EscapeIntroducers::Backslash,
    binding_target_source: BindingTargetSource::Verbatim,
    scoped_directives: DirectiveSupport::Unsupported,
    binding_root_axis: BindingRootSupport::Unsupported,
};
let program = compiler.compile_with_capabilities(&[], caps, &[]).unwrap();
assert_eq!(program.profile.rules.0, 0);
```
