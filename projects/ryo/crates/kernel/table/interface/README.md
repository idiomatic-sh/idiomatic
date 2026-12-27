# idiomatic-sh-ryo-table

Primitive counts, byte offsets, spans, positions, and borrowed names shared across Ryo's kernel and language contracts.

## Usage example

```rust
use ryo_table::table::types::{ByteSpan, Count, NameText, Offset};

let span = ByteSpan {
    start: Offset::from(4_u32),
    end: Offset::from(10_u32),
};
assert_eq!(u32::from(span.start), 4_u32);
assert_eq!(u32::from(span.end), 10_u32);
assert_eq!(usize::from(Count::from(3_usize)), 3_usize);
assert_eq!(<&str>::from(NameText::from("ident")), "ident");
```
