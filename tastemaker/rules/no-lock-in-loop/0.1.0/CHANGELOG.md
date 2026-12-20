# no-lock-in-loop 0.1.0

Report zero-argument lock, read and write methods, their try variants and written `Mutex` and `RwLock`
associated calls in loop bodies and repeated `while` conditions. Include closures and exclude nested
function declarations, one-time `for` iterables and test scopes, including `tests.rs` and mandatory test predicates.

Matching is syntactic. A raw pointer's `read()` also matches. Iterator adapters such as `for_each` alone,
macro arguments and associated calls through renamed lock types are outside the check.

Recognize type anchors, generic arguments and parenthesized associated functions. Classify a disjunction as test-only
when every branch requires a test build. A mixed production and test disjunction remains checked.
