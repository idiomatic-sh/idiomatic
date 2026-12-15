## 0.2.2

Distinguish adapters implementing their own outbound port from duplicate records. A name alone does not establish behavior.

# mirrored-types 0.2.1

Exclude Form B constructor `*Parts` structs (alongside `*UseCaseImpl` and `*Ports`) when comparing field sets within a crate: a `*Parts<E>` constructor struct mirrors its `<Service><E>` collaborator fields by design.

# mirrored-types 0.2.0

A struct that declares a lifetime parameter is not compared: it is the borrowed view of data another struct owns (a record read in
place from encoded bytes beside the owned value it is converted to once), a second shape by ownership and not a copy of the concept.
Two owned structs of the same fields are reported as before.
