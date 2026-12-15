# idiomatic-sh-ryo-symbols

Ryo interns byte strings in layered dictionaries so workers can compare compact IDs and add local spellings while preserving the IDs assigned by the shared dictionary.

## Usage example

```rust
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::{interface::LookupServicePort, types::FrozenDictionary};

let symbols = ryo_symbols::factory::new(instrumentation::Off);
let mut words = symbols.layer(&FrozenDictionary::default());
let name = b"parse".as_slice().into();
let id = symbols.intern(&mut words, name);
let base = symbols.freeze(words);

let mut worker = symbols.seeded(&base);
assert_eq!(symbols.intern(&mut worker, name), id);
assert_eq!(symbols.text(&base, id), name);
```
