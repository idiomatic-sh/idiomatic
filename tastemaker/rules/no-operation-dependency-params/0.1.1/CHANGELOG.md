# no-operation-dependency-params

## 0.1.1

Check methods in wiring files while allowing free composition functions and constructors. Recognize inherited behavior, dynamic contracts and mutable or boxed generic implementations even without role suffixes.

Check function pointers, callable bounds and mutable borrows of opaque or dynamic trait implementations as per-call behavior. Follow aliases, supertraits (including where Self bounds) and associated types across files in a source root. Inspect standard collections while keeping nominal data buffers eligible.

Treat receiverless methods that take an existing owner as operations. Exclude test-only items guarded by compound cfg predicates.

## 0.1.0

Check configured dependency parameters on trait declarations, implementations and module helpers.
