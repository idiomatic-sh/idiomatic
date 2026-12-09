# 0.5.0

- Upgrade `src/domain/{concept}` from `idiomatic.arch/concept@0.2.3` to `idiomatic.arch/concept@0.3.2` + `idiomatic.arch/subconcept@0.1.0` (`src/domain/<concept>/concepts/<subconcept>/`), eliminating legacy `<value>/value.rs` mixed-tier folders and `CASES` boilerplate inside domain concepts.
- Replace `concept-module` with `idiomatic.arch/part-module@0.1.0` checked by `test-group-namespace`.
- Add `role-filenames` over `src/**` directly (`filesystem.file`), unbypassable by manual `[[templates]]`.
