# no-std-hasher 0.1.0

Forbid `std::collections::{HashMap, HashSet}` imports and qualified paths in production Rust in favor of `rustc_hash::{FxHashMap, FxHashSet}` or `BTreeMap`/`BTreeSet`.
