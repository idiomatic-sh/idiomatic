# idiomatic-sh-ryo-language

Pure language provider interface defining `SyntaxTreeProviderServicePort`, `SyntaxTreeServicePort`, `LexicalScopeServicePort`, and shared syntax vocabulary types for Ryo.

## Usage example

```rust
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::author::types::ByteSlice;
use ryo_language::{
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
assert_eq!(u64::from(FloatBits::from(1.5_f64.to_bits())), 1.5_f64.to_bits());
```
