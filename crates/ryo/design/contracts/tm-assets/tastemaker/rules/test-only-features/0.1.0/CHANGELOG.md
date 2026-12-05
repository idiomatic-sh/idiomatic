# test-only-features

## 0.1.0

New. A test-only feature (`features`, each `<package>/<feature>`) is enabled only under `[dev-dependencies]`: a finding for each item of a `features` array of a normal or build dependency (`[dependencies]`, `[build-dependencies]`, `[target.<cfg>.dependencies]`, `[workspace.dependencies]`; the dependency named by its key or its `package`) that names one, and for each item of a `[features]` key (`default` included) that names one (an own feature `crossings`, another package's `dep/feature` or `dep?/feature`), unless that key is itself one of `features`. Scenarios: `dev-dependency`, `other-features` (pass); `normal-dependency`, `renamed-dependency`, `target-dependency`, `own-default`, `feature-of-a-dependency` (refused).

Draft change (bead ryo-fmx3.1.13.23.4.127, against tm-entries.md 6c): arm (b)'s two exceptions are one: a `[features]` key that is itself a listed feature may list the others (the store's `crossings = ["idiomatic-sh-ryo-table/fixtures"]`); the store's `default = ["crossings"]` is still refused, so "except in the package that entry names" is not an exception of its own.
