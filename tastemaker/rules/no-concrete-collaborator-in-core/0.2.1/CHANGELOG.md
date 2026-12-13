# no-concrete-collaborator-in-core

## 0.2.1

Clarify dependency inversion (DIP), constructor injection (DI) and composition root ownership.

## 0.2.0

Reject configured concrete collaborators in generic defaults on structs, enums and type aliases. A caller that omits a type argument must not silently select a recorder or a store. Other data defaults are unaffected.

## 0.1.0

New. Parameterized by `concrete-implementers: set<string>`, inspects `static-import`, `reference`, and `static-call` across production core source to forbid importing, referencing, or constructing concrete collaborator/adapter implementations outside composition roots, factories, adapters, and tests, while allowing type-level default generic parameters (`struct Foo<M = concrete::Off>`) on `struct`, `enum`, and `type` alias declarations.
