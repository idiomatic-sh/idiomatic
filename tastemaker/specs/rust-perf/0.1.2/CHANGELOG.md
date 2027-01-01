# rust-perf 0.1.2

Add `idiomatic.arch/exhaustive-buffer-reset@0.1.0`:

- Require inherent `reset`, `clear`, `reset_all`, `clear_all`, `reset_bounded`, and `clear_bounded` methods on structs that clear reusable buffers to exhaustively clear or reset every direct heap-collection field (`Vec`, `VecDeque`, `String`, `HashMap`, `HashSet`, `FxHashMap`, `FxHashSet`, `BTreeMap`, `BTreeSet`, `BinaryHeap`, `IndexMap`, `IndexSet`, `SmallVec`, `ThinVec`), preventing silent cross-file state leakage when new scratch fields are added.

# rust-perf 0.1.1

Tighten loop and heavy-helper allocation gates:

- `no-collection-alloc-in-loop@0.1.1`: also forbid `::from` collection constructors (`Vec`/`HashMap`/`HashSet`/`BTreeMap`/`BTreeSet`/`FxHashMap`/`FxHashSet`), type-anchored constructors (`<Vec<T>>::from`, `<Vec<_>>::new`, `<HashSet<T> as Default>::default`, etc.), `FxHashMap`/`FxHashSet`/`HashMap`/`HashSet` `with_hasher`/`with_capacity_and_hasher`/`new`/`with_capacity`, and `vec![...]` (including raw-identifier `r#vec![...]`) inside loops, while excluding directly `#[cfg(test)]`-tagged calls.
- `no-clone-in-loop@0.1.1`: also forbid `Cow::Owned(..)` (including type-anchored), `ToOwned::to_owned(..)`, UFCS `<T as Clone>::clone(..)` / `<T as ToOwned>::to_owned(..)`, and raw-identifier `.r#clone()` inside loops, while excluding directly `#[cfg(test)]`-tagged calls.
- `no-loop-calling-heavy-helper@0.1.1`: also flag helpers performing `Vec::default`/`from`, `BTreeMap`/`BTreeSet` `new`/`default`/`from`, `HashMap`/`HashSet`/`FxHashMap`/`FxHashSet` constructors, type-anchored constructors and UFCS `Clone::clone`/`ToOwned::to_owned`, `vec![...]`/`r#vec![...]`/`r#format![...]`, `.to_owned()`, or `Cow::Owned(..)` — including via typed local-receiver and struct-field method calls — while excluding `#[cfg(test)]` descendants before deriving heavy helpers, call-graph edges, and fast-collection bindings.

# rust-perf 0.1.0

Initial release bundling all 27 general, default-on production Rust performance, static-dispatch, and memory rules:

- `no-nested-loops`
- `no-linear-scan-in-loop`
- `no-vec-shift-or-sort-in-loop`
- `no-indexed-child-in-loop`
- `no-tree-traversal-in-loop`
- `no-runtime-automaton-compile`
- `no-loop-heap-serialization`
- `no-string-alloc-in-loop`
- `no-collection-alloc-in-loop`
- `bounded-buffer-clear`
- `no-duplicate-lexer-parser-pass`
- `no-clone-in-loop`
- `no-uncapped-file-read`
- `no-self-recursion`
- `no-dynamic-dispatch`
- `no-nested-iterator-closure-scan`
- `no-std-hasher`
- `no-sort-without-unstable`
- `no-prefix-slice-copy-in-loop`
- `no-whole-collection-clone`
- `no-intermediate-collect`
- `no-mutex-lock-in-loop`
- `no-unbounded-batch-retain`
- `no-allocating-case-fold`
- `no-chars-nth-or-count`
- `no-format-outside-diagnostics`
- `no-collect-to-count-or-check`
