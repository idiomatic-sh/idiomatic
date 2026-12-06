"""Editorial sources for the generated contract indexes."""
DECISION_HEADER = """# Every decision, and its state

**Purpose.** One page that lists every crate's decisions with their state, so the owner can see at a glance what is
settled and what is still open. Each crate's section is copied from its `spec.md` section 10.

**Scope.** In: every decision of every crate, numbered `<crate>.<N>`, with its state. The reasoning behind each pick
is on the crate's `spec.md` and `sheet.md` section 10.

D8 applies to every decision. Each crate tests only itself and mocks foreign traits locally. Implementers test their
own implementations. No crate exports test code or has a fixtures feature. Tests and probes cover only their own crate
with local mocks and inputs. They never use another crate’s test code or test inputs.

BUILD.md stages the language contract before its nine providers within wave 5. They land at the same wave gate.
Each provider measures the complete read_tree traversal with a discard writer on the same sample. Python includes
configured parsing, ordered diagnostics, annotation visits and boxing in its reference measurement.

**Definitions.**

| Term | Meaning |
|---|---|
| `<crate>.<N>` | Decision `N` of the crate numbered `<crate>` in START.md's table; `N` is its number in the crate's sheet section 10. |
| Pick | The recommended answer, shown in bold. |
| [accepted] | The owner accepted the pick ("accept all picks for now", and later "sure whatever those look fine"); the pages adopt it. D4 distinguishes the owner's direction from the PM's applications. |
| [made] | Structure or a sourced reading of the code. D1 and D3 are PM readings. |
| [settled] | Fixed by the shared pattern or another decision; not a choice. |
| [measured] | A check on the built code at the gate, not a choice. |
| [precondition] | A condition the build must meet, not a pick. |
| [open] | Still waiting for the owner. |

**Requirements.**

| Id | Requirement | Verified by |
|---|---|---|
| REQ-DEC-1 | Each crate's sheet section 10 MUST be numbered 1..n, and its spec section 10 MUST agree in number, state and outcome. | Generator checks numbers and states in the spec. Review both texts for meaning. |
| REQ-DEC-2 | Every `BLOCKED ON OWNER` line in a brief.md, moves.tsv or tests.tsv MUST cite an open `DECISIONS.md <crate>.<N>` that exists, naming the other crate when it is not its own. | `python3 checks/decisions.py` |
| REQ-DEC-3 | Every `DECIDED: DECISIONS.md <crate>.<N>` line MUST cite a decision that exists and is not open. | `python3 checks/decisions.py` |

```gherkin
Feature: decisions stay in step
  Scenario: a work order waits on a settled decision
    Given a brief.md line reads "BLOCKED ON OWNER: DECISIONS.md 1.2"
    And decision 1.2 is accepted
    When python3 checks/decisions.py runs
    Then it prints "BLOCKED ON OWNER cites 1.2, which is accepted"
    And exits non-zero
```

To change a pick, edit both section 10 entries. Review their outcomes, states, attribution and work-order citations.
In a writable contracts root run `python3 checks/decisions.py`. Success writes both indexes and exits 0 silently.
Validation errors print the affected entry and exit nonzero before either index is written. The state summary and
numbered rows are generated. Parenthesized section notes are preserved. Adoption in these papers records a decision.
Implementation and measurements require their own evidence.

"""
START_HEADER = """# Ryo crate contracts

Start with the numbered contract folder for the part you are building. Use the dependency waves in BUILD.md section 3
to order the work. Use the [crate PR landing gate](BUILD.md#22-landing-a-crate-pr) for each implementation and its affected migrated
consumers before stacking the next dependent PR. The stable numbers below identify decisions.

## 1. Purpose

This index covers all 24 active contract folders. Languages covers nine packages. Benchmarks covers several packages.

## 2. Definitions

Use cases and ports are contracts. Factories are public wiring. The public listing also includes reachable vocabulary,
builders and readers. Test code stays private to the crate under test. Each folder's `api.txt` gives the public surface
its packages must match.

Build 139 (`2a207464c`) supplies the comparison answers and measurements. Compare bar cells against their same-window
noise floors. G1 limits the total and each non-std crate with at least 1% of baseline instructions to +0.2% Ir.
Smaller shares count in the total. D7 separately requires each named upgrade to deliver its target.

## 3. Requirements

- REQ-START-01. Every active contract folder has one row with its stable ID, folder, purpose, decisions and pages.
- REQ-START-02. Each row gives the total decisions and the number open.
- REQ-START-03. The generator rejects missing, repeated or reassigned IDs and folders, including retired ID 19.

```gherkin
Feature: The index counts decisions
  Scenario: An open decision is added
    Given a writable contracts fixture with seven matching closed decisions in both domain/table section 10s
    And its work orders cite only those decisions
    When matching eighth rows are added to the sheet and spec with state Open
    And python3 checks/decisions.py runs from the fixture root
    Then it exits 0 silently and the table row reads "8 (1 open)"
```

## 4. How to read

1. Read the crate's spec for its contract, requirements and decisions.
2. Build from its brief, moves.tsv, tests.tsv, api.txt and tests/fit.rs together with the applicable upgrades.md sections.
   Apply the listed upgrades from the start. Their named mechanisms take precedence. Resolve conflicts under BUILD.md
   section 6.
3. Read DECISIONS.md for outcomes and their provenance.

## 5. Contract folders in decision-number order

"""
START_FOOTER = """Number 19 (`inbound/describe`) was dropped and stays unused.

## 6. Further reading

| Page | What it holds |
|---|---|
| [DECISIONS.md](DECISIONS.md) | Every decision on one page, with its state |
| [BUILD.md](BUILD.md) | How the whole build runs: stubs, order, integration, gate |
| [upgrades.md](upgrades.md) | Seven upgrades with measured baselines and targets, including candidate effects still to demonstrate |
| [PATTERN.md](PATTERN.md) | The one pattern every crate follows, including the injection rule |
| [REVIEW-CHECKLIST.md](REVIEW-CHECKLIST.md) | Every pass/fail check a crate is reviewed against |
| [templates/spec.md](templates/spec.md), [templates/brief.md](templates/brief.md) | The two templates every crate's pages follow |
| [tm-entries.md](tm-entries.md) | The Tastemaker rules that reach Ryo, the drafts' violations, and every entry the new tree needs |
| [gate-outcome.md](gate-outcome.md) | The gate against build 139, and the measurements still open (section 8.9) |
| [checks/stub-workspace.py](checks/stub-workspace.py) | Generates stubs and probes. BUILD.md section 3 gives the offline package checks. Each must exit 0 with zero warnings. |
"""
SUMMARIES = {
    "domain/table": (
        'Says what a table is (columns, their kinds, rows, cells), in logical words only.'
    ),
    "domain/tree": (
        'Holds the syntax tree of one file: its nodes and tokens in order, with their kinds, fields, spans, '
        "parents and children, and the one-pass writer a language's parser fills it with."
    ),
    "domain/symbols": (
        "The run's dictionary: every distinct text (a name, a string) gets one small number, and a number "
        'gives its text back.'
    ),
    "domain/relations": (
        'The catalog of tables: which relations exist (78 of them), their columns, what each column holds, '
        "and how each relation's rows come about."
    ),
    "domain/operators": (
        'Says what every query operator means (its name, arguments, output columns and the code that computes '
        "it), turns a rule's program into a prepared plan once, and runs that plan's steps on one file when "
        'asked.'
    ),
    "domain/ryoql": (
        'Reads RyoQL, the language rules are written in: turns query text into a checked program, or a '
        'refusal a person can read with its place in the text.'
    ),
    "domain/plan": (
        'Lowers each rule program to its own plan and decides '
        'up front what that plan needs: which steps run per file, what crosses between files, and which kind '
        'words are unknown.'
    ),
    "domain/programs": (
        "Loads rule text and retains each rule's lowered plan. Execute calls bind once per compatible load and "
        "language target to merge the selected plans, freezes the result and shares it with workers."
    ),
    "application/screen": (
        "Before a file's rules run, decides for each one whether it can find anything in that file: no (skip "
        'it), maybe (run it), only through inputs carried from other files, or "exactly these nodes" (no run '
        'needed).'
    ),
    "application/execute": (
        'Takes one source file and the rules already prepared for it, runs the rules that could match, and '
        "hands back that file's findings in one go."
    ),
    "application/project": (
        'Runs the rules that look across files.'
    ),
    "outbound/language": (
        'The contract every language (python, go, rust and the other six) implements: recognise a file, walk '
        "it into a tree, fill its relations when a rule asks, read the repository's manifests; plus the one "
        'value a linked language is.'
    ),
    "outbound/store": (
        'Owns the tables during a run: how their cells sit in memory, where that memory comes from and where '
        'it goes back to.'
    ),
    "outbound/cache": (
        "Keeps what one run learned (each file's findings, filed under keys) so the next run can replay them "
        'instead of checking unchanged files again.'
    ),
    "outbound/corpus": (
        'Inventories files, reads their contents and observes physical paths.'
    ),
    "outbound/scheduler": (
        'Runs a set of numbered jobs on a fixed number of worker threads.'
    ),
    "inbound/lint": (
        'Selects rule paths through PathGlobsPort::select, runs requests and returns their reports in order.'
    ),
    "inbound/validate": (
        "Takes one RyoQL query and says whether it is valid against ryo's relations, the host's relations and "
        "the linked languages' kinds; when it is, it reports what the query uses (relations, operators, plan "
        'steps).'
    ),
    "edges/sdk": (
        'The library a user of Ryo calls (Tastemaker, the benchmarks).'
    ),
    "edges/cli": (
        'The `ryo` program.'
    ),
    "languages": (
        'One crate per language (python, typescript, rust, go, html, css, markdown, json, toml).'
    ),
    "benchmarks": (
        'Measures Ryo: rule-by-rule parity with Ruff, Oxlint and Clippy, and the speed, memory, start-up and '
        "warm figures of every cell in the plan's bar table."
    ),
    "domain/measure": (
        'Measured crossings receive a generic Instruments. Product and bar images use InstrumentsOff '
        'including run counters. Live clock fields are zero. Only measuring compositions emit the separate '
        'clocks record.'
    ),
}


def wrap_tables(text):
    """Render index tables as HTML so each cell can span several source lines."""
    import html
    import re
    import textwrap

    def render(match):
        lines = match[0].splitlines()
        result = ["<table>"]
        for i, line in enumerate(lines):
            if i == 1:
                continue
            tag = "th" if i == 0 else "td"
            result.append("<tr>")
            for raw in line.strip("|").split("|"):
                cell = html.escape(raw.strip(), quote=False)
                cell = re.sub(r"`([^`]+)`", r"<code>\1</code>", cell)
                cell = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", r'<a href="\2">\1</a>', cell)
                result.extend(textwrap.wrap(f"<{tag}>{cell}</{tag}>", width=120, break_long_words=False,
                                            break_on_hyphens=False))
            result.append("</tr>")
        return "\n".join(result + ["</table>"]) + "\n"

    return re.sub(r"(?m)(?:^\|[^\n]*\|\n){2,}", render, text)
