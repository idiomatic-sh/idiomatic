# <crate>: Technical Requirements

<!-- TEMPLATE: spec.md. One per active START.md folder, beside brief.md. What the crate is.
     Rules for every section:
     - State what is true now, once. No history or change tags. Date only required decision evidence.
       Bead ids go only in section 0.
     - Contracts as Rust snippets taken from api.txt, EVERY trait, method, type, field and variant with a `///` line
       explaining what it does and why. Lint checks adjacency and selected boilerplate. Review judges the explanation.
     - Behaviour as Gherkin. Processes as numbered lists. Enumerations as tables. File lists as `tree` prints them,
       every entry with a `# what and why` comment.
     - Keep every section heading below, in this order, even when a section is short ("None." is a valid body).
     - Leak rule: REVIEW-CHECKLIST.md L1–L4 applies to snippets too. Keep language concepts in their language,
       which declares named relations (including indent-region and mention) through the language contract. Engine crates
       contain no benchmark rules. Keep packs, cases and references in tools/ or languages/*/benchmarks/.
     Delete these comments when filling the template. -->

<!-- Domain dossiers and the execute pilot start with the exact crate directory structure. Domain ownership
and suite migration details belong within that section. Execute includes its test placement audit there and its
component replay and whole-program proof in 9.1 and 9.2. -->

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-<id> | the spec work for this crate (drafting, review, owner audit) | open / closed |
| ryo-<id> | the crate's build | open / closed |

## 1. Purpose

One paragraph: what the crate owns, and why it exists as its own crate.

## 2. Scope

| In | Out |
|---|---|
| what this crate does | what it deliberately does not do, and which crate does |

## 3. Definitions

| Term | Meaning |
|---|---|
| every term a newcomer would not know | one sentence |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| Copy sheet IMPORTS, including none | Exact manifest versions | Named listing callers | Actual cadence |

Each crate's tests and tests/fit.rs probe cover only itself. Create test inputs locally and mock other crates' traits
locally. Test each implementation in its own crate. The probe checks that the crate's own listing composes and
asserts nothing about another crate's behaviour. No crate exports test code or has a Cargo feature for tests,
including `fixtures`. No crate uses another crate's test code or test inputs.

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// What the crate offers its callers: <one sentence on the capability>.
pub trait ExampleUseCase {
    /// <What it does, in one sentence>. Takes <input and what it holds>; returns <what the report holds>,
    /// or <ExampleError> when <the condition>. Called once per <request/file/step> by <caller>.
    fn example(&self, input: ExampleInput) -> Result<ExampleReport, ExampleError>;
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// What this crate needs from outside: <one sentence>. Implemented by <crate or adapter>.
pub trait ExamplePort {
    /// <What the call answers or does>; <what each argument means>; <what comes back>.
    fn fetch(&self, key: ExampleKey) -> ExampleAnswer;
}
```

### 5.3 Factories (how an edge builds it)

```rust
/// Accepts the caller's adapters so the service can run with local mocks.
impl<P: ExamplePort, I: Instruments> ExampleService<P, I> {
    /// Builds the service from what it is handed: `port` <what it is for>, `instruments` the measuring kit
    /// (`InstrumentsOff` in default builds). Called once by the edge that composes the crate.
    pub fn new(port: P, instruments: I) -> Self;
}
```

### 5.4 Key types

```rust
/// <What the value stands for>, <its unit or range>. Named newtype: no Option, no bare primitive.
pub struct ExampleInput(/* ... */);

/// <What the enum decides>.
pub enum ExampleAnswer {
    /// <When this variant is returned and what it carries>.
    Found(ExampleValue),
    /// <When this variant is returned>.
    Absent,
}
```

## 6. Requirements

<!-- Numbered promises. tests.tsv cites them as [promise N], so numbering is stable: append, never renumber. -->

| ID | Requirement | Verified by |
|---|---|---|
| REQ-<CRATE>-01 | The crate MUST ... | test `name` / check / bench |
| REQ-<CRATE>-02 | The crate MUST NOT ... | ... |

## 7. Behaviour

```gherkin
Feature: <use case>

  Scenario: <the normal case>
    Given <state>
    When <call>
    Then <observable result>

  Scenario: <a refusal>
    Given <state>
    When <call>
    Then <the error variant>
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| Shared preparation | PrepareService | Workers borrow one PreparedProgram per compatible load and target. |

Before dispatch the owner seeds each group dictionary from its load's symbols and freezes it after binding.
Keep graphs and screens separate across incompatible loads, including loads with the same target.
The owner thread prepares node shapes, matcher-free selects and kernel recipes, static file tests and compiled literal
patterns. Regex selects and remaining D1 records bind at first ask in each worker's FileBuffers (upgrades.md 4).
List each assigned upgrade with its move ranges and listing replacements before implementation and B2.

| Mechanism it must not change | Why |
|---|---|
| M<n>: <name> | the measured gain it carries |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1, five workloads | Three pinned passes per arm | TOTAL and non-std crates ≥1% of baseline TOTAL within +0.2% Ir. |

Count smaller crates and std inside TOTAL. Copy each assigned gate-outcome.md 8.7 row or state “none of its own”.
Give baseline, target, workload, metric, cell noise floor, command and owner. Compare paired same-window three-pass
medians, using an additive floor for store bytes. Preserve the real Root join gain of 7.3% and the three parity suites.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `ExampleService::new` | `P: ExamplePort`, `I: Instruments` | sdk, cli |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store, a clock, a scheduler, another crate's service, a global | through `new` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| `VEC_*` env switch / cargo feature / mode argument | adapter passed through `new` |

| Owning point enum variant and PointName conversion | Entry / leave site | Existing row counts in / out | Outcomes |
|---|---|---|---|
| <stable name or POINTS: none with out-of-process coverage> | <method or phase> | <count sources> | <named outcomes> |

Name the local recorder test covering enter and leave for every approved point and each counted outcome. List each
replaceable part for the brief. Identify the composing root and adapter (PATTERN.md 6.9). Product and gate images pass
InstrumentsOff. The metered main passes factory::on(TraceFile(..)) and reads RunClocksPort; the SDK instrumented call
retains its fifth report argument. Name the CHECK_SESSION live keys (clock placeholders zero), the metered
readings from `CHECK_SESSION clocks`, and the other stderr keys, node events and fields this crate supplies. Require
evidence from the corresponding image and G4–G6. All engine measurement goes through the injected kit.

Places with deliberately no point (per cell, row, element or token): list them.

## 10. Decisions

<!-- One row per decision. checks/decisions.py reads the State word:
     one of Accepted, Made, Settled, Measured, Precondition or Open. Mirror each sheet section 10 decision number.
     Made records structure or the code's way. Cite owner words and date or measured source for a changed mechanism,
     or cite a mechanisms.md fate other than REVERT. Apply upgrades.md section 4 to the specific records superseding D1.
     Resolve Open decisions before releasing the work order. -->

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | ... | ... | Accepted | ... |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| None. | | |

## QA checklist

- [ ] Which caller needs each public operation? [Interface ownership](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Tastemaker placements](../tm-entries.md#55-package-placements)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](../QA-DOCS.md#current-review-evidence)

[How to record this review](../REVIEW-CHECKLIST.md#accepted-feedback-review).
