# idiomatic-sh-ryo-programs

This crate prepares compatible rules together and binds them to each language. Workers inherit the same symbol dictionary so they can interpret values in shared plans consistently.

## Usage example

```rust
use ryo_programs::{absent_word, programs, symbols};
use ryo_symbols::{Dictionaries, DictionaryFactory, FrozenDictionary, Intern, freeze};

let factory = DictionaryFactory::new(instrumentation::Off);
let mut words = factory.layer(&FrozenDictionary::default());
let empty = b"".as_slice().into();
let absent = words.reserve(empty);
let loaded = programs(freeze(words), absent, vec![], vec![]);

let mut worker = factory.seeded(symbols(&loaded));
assert_ne!(worker.intern(empty), absent_word(&loaded));
```
