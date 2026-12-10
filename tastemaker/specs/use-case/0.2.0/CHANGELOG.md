# use-case 0.2.0

- Plain `#[test]` functions (drops `CASES`/`Word` test-table rules and `src/cases.rs` dependency).
- Static generic DI (`*Env`, `*UseCase`, `*Port`, `Instruments`, and `domain-libraries`) admitted first-class in `use-case-ports`.
- Makes BDD acceptance files optional (`count = { min = 0 }`) so single-use-case cores choose plain tests or Cucumber cleanly.
