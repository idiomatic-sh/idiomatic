# collection 0.1.2

The collection's `interface.rs` may also import a concept's plain types and errors as the domain pattern places them, `<crate>::<concept>::types` and `<crate>::<concept>::errors` (PATTERN.md section 2: a domain crate has no `domain/` directory), as it already may a hex crate's `*::domain::*::types`: relations' `RelationsItem` names the table's `ryo_table::tables::types::{CellWord, CellKind}`, which 0.1.1 refused (stubs-specs.tsv, bead ryo-fmx3.1.13.23.4.138). Everything else is as in 0.1.1.

# collection 0.1.1

Places the corrected rules (`public-fields@0.2.0`, `constants-once@0.2.0`, `mirrored-types@0.2.0`, `no-json-in-process@0.4.0`) and the specs that place them at their corrected versions, where 0.1.0 named the earlier ones. Nothing else changes.

Edited in place: places `no-runtime-fixtures@0.2.0`, `public-fields@0.3.0`, where it named their earlier versions, so a product that places it locks one version of each rule: two versions of one rule share its id, and the earlier entries ran the later query.

Edited in place: places `unit-cases@0.2.0`, which reads a namespace `*_test.rs` with the tables of its groups.

Edited in place: the `unit-cases` entry reads `*_test/**/*.rs` beside its own files, the flat groups and the group directories of a namespace test, which the rule reads only when its entry includes them.
