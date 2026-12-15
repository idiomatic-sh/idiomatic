# idiomatic-sh-ryo-programs

This crate prepares compatible rules together and binds them to each language. Workers inherit the same symbol dictionary so they can interpret values in shared plans consistently.

## Usage example

```rust
use ryo_programs::{absent_word, programs, symbols};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;

let dictionaries = ryo_symbols::factory::new(instrumentation::Off);
let mut words = dictionaries.layer(&FrozenDictionary::default());
let empty = b"".as_slice().into();
let absent = dictionaries.reserve(&mut words, empty);
let loaded = programs(dictionaries.freeze(words), absent, vec![], vec![]);

let mut worker = dictionaries.seeded(symbols(&loaded));
assert_ne!(dictionaries.intern(&mut worker, empty), absent_word(&loaded));
```
