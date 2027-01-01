# no-loop-calling-heavy-helper 0.1.1

Also treat helpers performing `::new`/`::default`/`::from`/`::with_hasher`/`::with_capacity_and_hasher` collection construction (`Vec::default`/`from`, `BTreeMap`/`BTreeSet` `new`/`default`/`from`, `HashMap`/`HashSet`/`FxHashMap`/`FxHashSet` constructors), type-anchored constructors and UFCS `<T as Clone>::clone`/`<T as ToOwned>::to_owned`, `vec![...]` / `r#vec![...]` / `r#format![...]` macro allocations, `.to_owned()` / `ToOwned::to_owned(..)`, or `Cow::Owned(..)` construction as heavy helpers when called directly or transitively (including via typed local-receiver and struct-field method calls) from production loops, while excluding `#[cfg(test)]` test-only descendants before deriving heavy helpers, call-graph edges, and fast-collection bindings.

# no-loop-calling-heavy-helper 0.1.0

Initial release forbidding loops from calling helpers that sort, linearly scan, or perform `Vec`/`String`/`format!`/`.to_vec()`/`.clone()` allocations.
