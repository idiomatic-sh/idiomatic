# idiomatic-sh-ryo-language

Direct-tree language provider contract, grammar vocabulary helpers, and value-decoding utilities for Ryo.

## Canonical provider contract

Language providers implement the static, zero-copy tree walk ports exposed by this crate so Ryo's `DecisionDag` and structural matcher can evaluate RyoQL packs directly over each parser's native syntax tree:

- `walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort` and `SyntaxTreeSessionServicePort` declare a provider's static `WalkVocabulary`, `ProviderCapabilities`, reusable per-worker `Storage`, and per-file `open_tree` entry point.
- `walk::concepts::syntax_tree::interface::SyntaxTreeServicePort`, `PreorderWalkServicePort`, and `PreorderVisitorServicePort` expose native node facts, field/child navigation, token slices, lazy semantic facts, and `NodeInterest`-pruned preorder traversal directly to Ryo's `TreeConsumerServicePort`.
- Providers never materialize intermediate relational tables or numbered visits; all pattern screening, `DecisionDag` dispatch, and structural matching run in-place during the native walk.

## Usage example

```rust
use instrumentation::Off;
use ryo_language::author::concepts::decoded;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as _;
use ryo_language::author::concepts::decoded::types::{FloatBits, FloatBuffer};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};

let capabilities = ProviderCapabilities {
    supported_properties: SyntaxPropertyMask::EMPTY,
    token_properties: SyntaxPropertyMask::EMPTY,
    static_name_raw_bytes: RawNameNormalization::Normalized,
    string_decoded_source: StringDecodedSource::LocalSpan,
    multi_valued_fields: MultiValuedFields::EMPTY,
    escape_introducers: EscapeIntroducers::None,
    binding_target_source: BindingTargetSource::MayBeSynthetic,
    scoped_directives: DirectiveSupport::Unsupported,
    binding_root_axis: BindingRootSupport::Unsupported,
};
assert_eq!(capabilities.static_name_raw_bytes, RawNameNormalization::Normalized);
assert_eq!(<&[u8]>::from(ByteSlice::from(b"let x = 1;".as_slice())), b"let x = 1;");

let decoder = decoded::factory::new(Off);
let mut buffer = FloatBuffer::empty();
let text = decoder.binary64_text(FloatBits::from(1.5_f64.to_bits()), &mut buffer);
assert_eq!(<&str>::from(text), "1.5");
```
