# One pattern for every crate

STATUS: drafted 28 Nov 2026, bead ryo-fmx3.1.13.23.4.107 phase A; not reviewed. Owner, 28 Nov: "i want us to have a pattern
everywhere"; "file names are design primitives"; "sitting the logic behind an interface (trait) IS a good idea".
Applied per crate in `domain-interfaces.md`; the spec that enforces it is drafted in `tm-entries.md` section 5.

## 1. The rule in four lines
1. Logic is a **concept**: a directory holding one interface (`interface.rs`) and its implementation (`service.rs`).
2. Every file is named by its **primitive** (the table below). Concepts, values and items are **directories**; no file carries a concept's name except Rust's module file `<dir>.rs` beside its directory, which holds only `mod` lines.
3. Callers take an interface as a **generic parameter** (`impl Trait`, `T: Trait`), never `dyn` on a hot path, so the interface costs nothing at run time; fixtures implement the same trait for tests.
4. A domain crate is only concepts. Application, outbound and inbound crates are the same concepts plus use cases, ports and adapters (nu-hex), because they touch the outside.

## 2. The primitives (files)
| file | DDD name | may hold | real example (path under `crates/domain/`) |
|---|---|---|---|
| `interface.rs` | the concept's contract (a domain service's interface; in hex terms an in-process port) | exactly one `pub trait`, named the UpperCamelCase of its directory, a plain noun or verb (no `UseCase`, `Port`, `Item`, `Interface` suffix); its handles (traits its associated types, supertraits or method bounds name); no default bodies, no free function | `idiomatic-sh-ryo-symbols/src/intern/interface.rs`: `pub trait Intern: Lookup { fn intern(&mut self, text: TextBytes<'_>) -> TextId; fn reserve(&mut self, text: TextBytes<'_>) -> TextId; }` |
| `service.rs` | domain service (the implementation) | the `impl <Interface> for X` blocks, X being the concept's `<Dir>Service` struct (declared here; stateless, or holding its collaborators as generic type parameters) or a value of the concept; private free functions; the `macro_rules!` that expand the concept's collection. No I/O, no `pub fn` outside an impl, no trait, no enum | `idiomatic-sh-ryo-ryoql/src/syntax/service.rs`: `pub struct SyntaxService;` and `impl Syntax for SyntaxService` (the winnow grammar) |
| `types.rs` | plain data (the published language of the concept) | structs with public fields, enums, newtypes; derives and trait impls (`From`, `Display`); no inherent `impl`, no `Option`, no bare `bool`/integer/`str`/tuple | `idiomatic-sh-ryo-table/src/tables/types.rs`: `pub struct ShapeColumn { pub name: ColumnName, pub kind: CellKind }` |
| `value.rs` | value object, or aggregate root when it guards invariants over parts it owns | one struct with private fields and its inherent methods: its own behaviour and its checked construction (`TryFrom`, `try_new`); it lives in a value directory `<concept>/<value>/value.rs` | `idiomatic-sh-ryo-symbols/src/intern/dictionary/value.rs`: `pub struct Dictionary { .. }` with `base`, `clear`, `freeze` |
| `constants.rs` | named constants | `pub const` items with typed values; no literal sits in code | `idiomatic-sh-ryo-tree/src/tree_read/constants.rs`: `pub const KIND_LIMIT: Count = Count(1024);` |
| `errors.rs` | the concept's failure | exactly one enum `<Name>Error` and its `Display`/`From` impls; a value directory may have one for its checked construction | `idiomatic-sh-ryo-table/src/tables/errors.rs`: `pub enum TableError { NoSuchColumn { name: ColumnName } }` |
| `item.rs` | one member of a collection (a strategy: one of N implementations of one shape) | the item's struct and its `impl <Collection>Item for` it (or the trait of another crate the collection names) | `idiomatic-sh-ryo-relations/src/catalog/collections/relations/syntax_child/item.rs`: `impl RelationsItem for SyntaxChild` |
| `<dir>.rs` | Rust's module declaration | only `mod`/`pub mod` lines and the `cfg` on them | `idiomatic-sh-ryo-symbols/src/intern.rs`: `pub mod interface; pub mod service; pub mod dictionary; #[cfg(test)] mod service_test;` |

Companions, not primitives: `<primitive>_test.rs` beside the file it proves (`service_test.rs`, `value_test.rs`, `item_test.rs`);
`fixtures.rs` and `fixtures/` (under the `fixtures` feature): a fixture implementing the concept's interface, and for a
contract `fixtures/contract.rs`, the cases every implementer runs. `src/lib.rs` holds the concept `mod` lines and the flat
`pub use` of what the listing names. DDD's other two blocks: a **factory** is a value's checked construction or a service's
`new`; a **repository** is an outbound port, so it never appears in a domain crate.

## 3. Directories
- **Concept** `src/<concept>/` (snake_case noun or verb; the interface's name in snake_case): `interface.rs` + `service.rs`
  required; `types.rs`, `constants.rs`, `errors.rs`, values, `collections.rs` + `collections/` optional.
- **Contract concept**: a concept whose interface another crate implements (the store implements `ryo_table::Tables`; a
  language implements `ryo_relations::RowWriter`). `interface.rs` + `fixtures/contract.rs`; no `service.rs`.
- **Value** `src/<concept>/<value>/`: `value.rs` + `value_test.rs`, optional `errors.rs`; its module file `<value>.rs` beside it.
- **Collection** `src/<concept>/collections/<collection>/`: `interface.rs` with `<Collection>Item` (absent when the items
  implement another crate's trait), optional `types.rs`, `errors.rs`, `fixtures/contract.rs`; one item directory each.
- **Item** `.../collections/<collection>/<item>/`: `item.rs` + `item_test.rs`, optional `constants.rs`.
- **Never** in a domain crate: `inbound/`, `outbound/`, `application/`, `adapters/`, `use_cases/`, `domain/`, `factory.rs`,
  `use_case.rs`, `adapter.rs`, `schemas.rs`, and no catch-all name (`common`, `utils`, `shared`, `helpers`).

```
crates/domain/idiomatic-sh-ryo-symbols/src/
├── lib.rs
├── lookup.rs
├── lookup/
│   ├── interface.rs        # pub trait Lookup { count, find, text }
│   ├── service.rs          # impl Lookup for FrozenDictionary; impl Lookup for Dictionary
│   ├── service_test.rs
│   ├── types.rs            # TextId, TextBytes, TextCount, TextLookup, BodyMatch
│   ├── frozen_dictionary.rs
│   └── frozen_dictionary/{value.rs, value_test.rs}
├── intern.rs
└── intern/
    ├── interface.rs        # pub trait Intern: Lookup { intern, reserve }
    ├── service.rs          # impl Intern for Dictionary
    ├── service_test.rs
    ├── dictionary.rs
    └── dictionary/{value.rs, value_test.rs}
```

## 4. Which namespace uses which crate spec
| namespace | crate spec | inside |
|---|---|---|
| `crates/domain/*` (table, tree, symbols, relations, operators, ryoql, plan, programs) | `idiomatic.arch/domain@0.1.0` (new) | concepts only (`idiomatic.arch/concept@0.2.0`, which places collection and item); imports only other domain crates |
| `crates/application/*`, `crates/outbound/*`, `crates/inbound/*` | `idiomatic.arch/nu-hex` | the same concepts under `src/domain/`, plus `src/inbound/use_cases/`, `src/outbound/<port>/` with adapters, and `src/application/<operation>/` (application-service is a part there, not a crate spec) |
| `crates/languages/*` | `idiomatic.ryo/language@0.5.0` | its walk and project contracts of `ryo_language`, its collections, its syntax adapter |
| `crates/edges/idiomatic-sh-ryo-sdk` | `idiomatic.arch/sdk` | resources re-exporting the inbound crates' surface |
| `crates/edges/idiomatic-sh-ryo` | `idiomatic.arch/cli` | the command tree and the compositions |
Every crate also carries `idiomatic.arch/crate` and its `internal-package-allowlist`.

## 5. The five interface tests (each interface's "why this shape" line answers all five)
1. **Callers.** It offers what its drafted callers ask for, listed by name, and nothing more.
2. **Crossing.** It is crossed once per set, file, step or request, never per cell, except a per-cell read that static
   dispatch inlines (`TableRead::cell`, `ColumnRead::at`, `TreeRead::kind_of`), measured by the table spike.
3. **Fixture.** A caller's test gets one in a few lines: a fixture implementing the trait, or the real value built by a
   few calls when it is pure and cheap.
4. **Second backend.** A named, plausible second implementation could replace the first without changing a caller
   (a columnar or a packed table; a frozen or a layered dictionary; a winnow or a hand-written parser).
5. **Words.** No `Option`, no bare primitive, no layout word (`cols`, `cells`, `Vec<Vec<u64>>`) in any signature.

## 6. Generic, never `dyn` on a hot path
- A caller holds an interface as a type parameter: `fn run<S: Tables>(.., buffers: &mut FileBuffers<S>, inputs: &mut impl PlanInputs, ..)`;
  a service holds its collaborators the same way: `pub struct LowerService<C: Compare, R: Catalog, O: OperatorCatalog>`.
- `dyn` only where a sheet records the crossing as per column or per request and names it: `&mut dyn TableFill`, one call per
  filled column, at the language boundary. Everything else is static; a `dyn` reader cost +0.7% on dagster (table spike).
- No interface method has a default body, so adding a method breaks every implementer until it answers (`no-default-trait-methods`).
