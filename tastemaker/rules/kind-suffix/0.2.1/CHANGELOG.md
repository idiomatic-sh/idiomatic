# kind-suffix

## 0.2.1

Require the OutboundPort suffix for unexposed outbound contracts. Match a domain concept's executable interface to its directory with the ServicePort suffix. Keep plain names for markers and associated data.

## 0.2.0

A fourth kind, `concept`, for a domain concept's `interface.rs` (`idiomatic.arch/concept@0.2.0`): exactly one `pub` trait that is not a handle, named for its directory in PascalCase (`store_factory/` declares `StoreFactory`, compared with `pascal` of the directory) and ending in none of `UseCase`, `Port`, `Item`, `Interface`.

A handle, for every kind, is a trait that another trait of the file names anywhere in its declaration: a method's return or parameter (`&mut impl Sink`), an associated type's bound (`type Reader<'t>: TableRead + Copy`), a supertrait (`trait RowWriter: Rows<A> + Rows<B>`), a generic bound (`fn term<T: Term>`). 0.1.0 counted only a trait a method returns, so the table's `Tables` beside `TableRead`, `ColumnRead`, `TableWrite` and `TableFill`, and the relations' `RowWriter` beside `Rows`, read as several interfaces. The other kinds keep their suffixes and scenarios. Scenarios `concept-named-for-its-directory` (passes), `concept-suffixed`, `concept-interface-suffix`, `concept-misnamed`, `concept-two-roots` (refused).

Draft change (bead ryo-fmx3.1.13.23.4.127, against tm-entries.md 5b): the draft named only the suffixes a concept must not carry; the stem is now checked too, because RyoQL has `pascal` (0.1.0's text says the stem could not be compared and left it to the template) and every drafted concept interface is already named for its directory.
