# idiomatic-sh-ryo-symbols

Ryo interns byte strings in layered dictionaries so workers can compare compact IDs and add local spellings while preserving the IDs assigned by the shared dictionary.

## Usage example

```rust
use ryo_symbols::{Dictionaries, DictionaryFactory, FrozenDictionary, Intern, Lookup, freeze};

let factory = DictionaryFactory::new(instrumentation::Off);
let mut words = factory.layer(&FrozenDictionary::default());
let name = b"parse".as_slice().into();
let id = words.intern(name);
let base = freeze(words);

let mut worker = factory.seeded(&base);
assert_eq!(worker.intern(name), id);
assert_eq!(base.text(id), name);
```
