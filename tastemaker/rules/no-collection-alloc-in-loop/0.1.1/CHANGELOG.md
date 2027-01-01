# no-collection-alloc-in-loop 0.1.1

Also forbid `::from` collection constructors (`Vec::from`, `HashMap::from`, `HashSet::from`, `BTreeMap::from`, `BTreeSet::from`, `FxHashMap::from`, `FxHashSet::from`), type-anchored constructors (`<Vec<T>>::from`, `<Vec<_>>::new`, `<HashSet<T> as Default>::default`, etc.), `FxHashMap`/`FxHashSet`/`HashMap`/`HashSet` `with_hasher`/`with_capacity_and_hasher`/`new`/`with_capacity`, and `vec![...]` (including raw-identifier `r#vec![...]`) macro invocations inside production loops, while properly excluding calls directly annotated with `#[cfg(test)]`.

# no-collection-alloc-in-loop 0.1.0

Initial release forbidding fresh `Vec`, `HashMap`, `HashSet`, `BTreeMap`, `BTreeSet`, `FxHashMap`, and `FxHashSet` allocations inside production loops.
