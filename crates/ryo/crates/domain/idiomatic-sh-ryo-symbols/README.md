# Ryo symbols

Ryo dictionaries assign dense IDs to byte strings. A frozen dictionary can be shared among workers.
A layer keeps the base IDs and its own additions. Reserving a spelling always allocates a distinct ID.

## Usage

```rust
use ryo_symbols::{FrozenDictionary, Intern, Lookup, TextBytes, TextLookup};
use ryo_symbols::intern::service::{freeze, layer};

let mut words = layer(&FrozenDictionary::default());
let name = TextBytes::from(&b"name"[..]);
let id = words.intern(name);
let base = freeze(words);
assert_eq!(base.find(name), TextLookup::Found(id));
assert_eq!(base.text(id), name);
```
