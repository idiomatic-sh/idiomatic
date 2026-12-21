# env-beside-struct

## 0.2.0

Support adapters and limit generic witnesses to two type parameters on declarations and implementations. Reject tuple and nested generic targets. Limit each environment to six associated types by default.

## 0.1.1

- Replace RyoQL `in [...]` list membership with `glob_any` for published tm 0.1.4 compatibility.

## 0.1.0

New. A trait whose name ends in `Env` sits in a `use_case.rs` or `service.rs` (a), at most one per file (b), named `<Stem>Env` for the file's `<Stem>Service` or `<Stem>UseCaseImpl`, bounded by `Send + Sync`, holding associated types only (c), and that struct takes exactly one type parameter, lifetimes and consts not counted (d). Scenarios: `service-environment`, `use-case-environment` (pass); `environment-in-types`, `two-environments`, `environment-with-a-method`, `environment-not-shared`, `environment-misnamed`, `struct-with-a-second-parameter` (refused).

Draft changes (bead ryo-fmx3.1.13.23.4.127, against tm-entries.md 5d):
- The entry includes every Rust file of the crate (`src/**/*.rs`), not only `use_case.rs` and `service.rs`: arm (a), an environment declared anywhere else, can only fire on a file the entry reads.
- Arm (d) no longer asks every `impl` of the struct to bound its parameter by the environment. The drafted stubs (programs `LoadService`, ryoql `CheckService`, execute `ScanUseCaseImpl`, lint `LintUseCaseImpl`) bound it at the trait impl but write the constructor as `impl<E> X<E> { pub fn new(..) where E: XEnv }`, and lint has an unbounded `impl<E> Debug`; both are sound, and the compiler already demands the bound wherever an associated type of the environment is used.
