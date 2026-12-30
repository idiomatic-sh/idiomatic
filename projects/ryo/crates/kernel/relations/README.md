# idiomatic-sh-ryo-relations

Shared structural grammar vocabularies, syntax element codes, provider capabilities, control-flow operators, and scalar values for Ryo.

## Usage example

```rust
use ryo_relations::cells::types::{Flag, Integer};
use ryo_relations::description::types::{
    FieldCode, FieldMultiplicity, MultiValuedFields, PropertySupport, SyntaxProperty,
    SyntaxPropertyMask,
};

let mask = SyntaxPropertyMask::EMPTY | SyntaxProperty::StaticName;
assert_eq!(
    mask[SyntaxProperty::StaticName],
    PropertySupport::Supported
);
let fields = MultiValuedFields::EMPTY | FieldCode::from(2_u16);
assert_eq!(
    fields[FieldCode::from(2_u16)],
    FieldMultiplicity::Multiple
);
assert_eq!(i64::from(Integer::from(7_i64)), 7_i64);
assert_eq!(Flag::Raised.to_string(), "true");
```
