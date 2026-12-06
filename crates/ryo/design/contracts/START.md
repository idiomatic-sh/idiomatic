# Ryo crate contracts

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

<table>
<tr>
<th>#</th>
<th>Folder</th>
<th>What it does</th>
<th>Decisions</th>
<th>Pages</th>
</tr>
<tr>
<td>1</td>
<td><code>domain/table</code></td>
<td>Says what a table is (columns, their kinds, rows, cells), in logical words only.</td>
<td>21 (0 open)</td>
<td><a href="domain/table/spec.md">spec</a> · <a href="domain/table/brief.md">brief</a></td>
</tr>
<tr>
<td>2</td>
<td><code>domain/tree</code></td>
<td>Holds the syntax tree of one file: its nodes and tokens in order, with their kinds, fields, spans, parents and
children, and the one-pass writer a language's parser fills it with.</td>
<td>13 (0 open)</td>
<td><a href="domain/tree/spec.md">spec</a> · <a href="domain/tree/brief.md">brief</a></td>
</tr>
<tr>
<td>3</td>
<td><code>domain/symbols</code></td>
<td>The run's dictionary: every distinct text (a name, a string) gets one small number, and a number gives its text
back.</td>
<td>9 (0 open)</td>
<td><a href="domain/symbols/spec.md">spec</a> · <a href="domain/symbols/brief.md">brief</a></td>
</tr>
<tr>
<td>4</td>
<td><code>domain/relations</code></td>
<td>The catalog of tables: which relations exist (78 of them), their columns, what each column holds, and how each
relation's rows come about.</td>
<td>14 (0 open)</td>
<td><a href="domain/relations/spec.md">spec</a> · <a href="domain/relations/brief.md">brief</a></td>
</tr>
<tr>
<td>5</td>
<td><code>domain/operators</code></td>
<td>Says what every query operator means (its name, arguments, output columns and the code that computes it), turns a
rule's program into a prepared plan once, and runs that plan's steps on one file when asked.</td>
<td>24 (0 open)</td>
<td><a href="domain/operators/spec.md">spec</a> · <a href="domain/operators/brief.md">brief</a></td>
</tr>
<tr>
<td>6</td>
<td><code>domain/ryoql</code></td>
<td>Reads RyoQL, the language rules are written in: turns query text into a checked program, or a refusal a person can
read with its place in the text.</td>
<td>15 (0 open)</td>
<td><a href="domain/ryoql/spec.md">spec</a> · <a href="domain/ryoql/brief.md">brief</a></td>
</tr>
<tr>
<td>7</td>
<td><code>domain/plan</code></td>
<td>Lowers each rule program to its own plan and decides up front what that plan needs: which steps run per file, what
crosses between files, and which kind words are unknown.</td>
<td>17 (0 open)</td>
<td><a href="domain/plan/spec.md">spec</a> · <a href="domain/plan/brief.md">brief</a></td>
</tr>
<tr>
<td>8</td>
<td><code>domain/programs</code></td>
<td>Loads rule text and retains each rule's lowered plan. Execute calls bind once per compatible load and language
target to merge the selected plans, freezes the result and shares it with workers.</td>
<td>16 (0 open)</td>
<td><a href="domain/programs/spec.md">spec</a> · <a href="domain/programs/brief.md">brief</a></td>
</tr>
<tr>
<td>9</td>
<td><code>application/screen</code></td>
<td>Before a file's rules run, decides for each one whether it can find anything in that file: no (skip it), maybe (run
it), only through inputs carried from other files, or "exactly these nodes" (no run needed).</td>
<td>16 (0 open)</td>
<td><a href="application/screen/spec.md">spec</a> · <a href="application/screen/brief.md">brief</a></td>
</tr>
<tr>
<td>10</td>
<td><code>application/execute</code></td>
<td>Takes one source file and the rules already prepared for it, runs the rules that could match, and hands back that
file's findings in one go.</td>
<td>33 (0 open)</td>
<td><a href="application/execute/spec.md">spec</a> · <a href="application/execute/brief.md">brief</a></td>
</tr>
<tr>
<td>11</td>
<td><code>application/project</code></td>
<td>Runs the rules that look across files.</td>
<td>24 (0 open)</td>
<td><a href="application/project/spec.md">spec</a> · <a href="application/project/brief.md">brief</a></td>
</tr>
<tr>
<td>12</td>
<td><code>outbound/language</code></td>
<td>The contract every language (python, go, rust and the other six) implements: recognise a file, walk it into a tree,
fill its relations when a rule asks, read the repository's manifests; plus the one value a linked language is.</td>
<td>20 (0 open)</td>
<td><a href="outbound/language/spec.md">spec</a> · <a href="outbound/language/brief.md">brief</a></td>
</tr>
<tr>
<td>13</td>
<td><code>outbound/store</code></td>
<td>Owns the tables during a run: how their cells sit in memory, where that memory comes from and where it goes back
to.</td>
<td>20 (0 open)</td>
<td><a href="outbound/store/spec.md">spec</a> · <a href="outbound/store/brief.md">brief</a></td>
</tr>
<tr>
<td>14</td>
<td><code>outbound/cache</code></td>
<td>Keeps what one run learned (each file's findings, filed under keys) so the next run can replay them instead of
checking unchanged files again.</td>
<td>15 (0 open)</td>
<td><a href="outbound/cache/spec.md">spec</a> · <a href="outbound/cache/brief.md">brief</a></td>
</tr>
<tr>
<td>15</td>
<td><code>outbound/corpus</code></td>
<td>Inventories files, reads their contents and observes physical paths.</td>
<td>13 (0 open)</td>
<td><a href="outbound/corpus/spec.md">spec</a> · <a href="outbound/corpus/brief.md">brief</a></td>
</tr>
<tr>
<td>16</td>
<td><code>outbound/scheduler</code></td>
<td>Runs a set of numbered jobs on a fixed number of worker threads.</td>
<td>11 (0 open)</td>
<td><a href="outbound/scheduler/spec.md">spec</a> · <a href="outbound/scheduler/brief.md">brief</a></td>
</tr>
<tr>
<td>17</td>
<td><code>inbound/lint</code></td>
<td>Selects rule paths through PathGlobsPort::select, runs requests and returns their reports in order.</td>
<td>17 (0 open)</td>
<td><a href="inbound/lint/spec.md">spec</a> · <a href="inbound/lint/brief.md">brief</a></td>
</tr>
<tr>
<td>18</td>
<td><code>inbound/validate</code></td>
<td>Takes one RyoQL query and says whether it is valid against ryo's relations, the host's relations and the linked
languages' kinds; when it is, it reports what the query uses (relations, operators, plan steps).</td>
<td>10 (0 open)</td>
<td><a href="inbound/validate/spec.md">spec</a> · <a href="inbound/validate/brief.md">brief</a></td>
</tr>
<tr>
<td>20</td>
<td><code>edges/sdk</code></td>
<td>The library a user of Ryo calls (Tastemaker, the benchmarks).</td>
<td>18 (0 open)</td>
<td><a href="edges/sdk/spec.md">spec</a> · <a href="edges/sdk/brief.md">brief</a></td>
</tr>
<tr>
<td>21</td>
<td><code>edges/cli</code></td>
<td>The <code>ryo</code> program.</td>
<td>18 (0 open)</td>
<td><a href="edges/cli/spec.md">spec</a> · <a href="edges/cli/brief.md">brief</a></td>
</tr>
<tr>
<td>22</td>
<td><code>languages</code></td>
<td>One crate per language (python, typescript, rust, go, html, css, markdown, json, toml).</td>
<td>12 (0 open)</td>
<td><a href="languages/spec.md">spec</a> · <a href="languages/brief.md">brief</a></td>
</tr>
<tr>
<td>23</td>
<td><code>benchmarks</code></td>
<td>Measures Ryo: rule-by-rule parity with Ruff, Oxlint and Clippy, and the speed, memory, start-up and warm figures of
every cell in the plan's bar table.</td>
<td>16 (0 open)</td>
<td><a href="benchmarks/spec.md">spec</a> · <a href="benchmarks/brief.md">brief</a></td>
</tr>
<tr>
<td>24</td>
<td><code>domain/measure</code></td>
<td>Measured crossings receive a generic Instruments. Product and bar images use InstrumentsOff including run counters.
Live clock fields are zero. Only measuring compositions emit the separate clocks record.</td>
<td>12 (0 open)</td>
<td><a href="domain/measure/spec.md">spec</a> · <a href="domain/measure/brief.md">brief</a></td>
</tr>
<tr>
<td>25</td>
<td><code>outbound/profile</code></td>
<td>Every real measuring tool, each one an adapter of <code>Instruments</code>, plus <code>InstrumentsOnAdapter</code>
(hardware, trace, counts, run counters and clock). An edge measures by passing one to <code>new</code>; no default build
links this crate.</td>
<td>11 (0 open)</td>
<td><a href="outbound/profile/spec.md">spec</a> · <a href="outbound/profile/brief.md">brief</a></td>
</tr>
</table>

Number 19 (`inbound/describe`) was dropped and stays unused.

## 6. Further reading

<table>
<tr>
<th>Page</th>
<th>What it holds</th>
</tr>
<tr>
<td><a href="DECISIONS.md">DECISIONS.md</a></td>
<td>Every decision on one page, with its state</td>
</tr>
<tr>
<td><a href="BUILD.md">BUILD.md</a></td>
<td>How the whole build runs: stubs, order, integration, gate</td>
</tr>
<tr>
<td><a href="upgrades.md">upgrades.md</a></td>
<td>Seven upgrades with measured baselines and targets, including candidate effects still to demonstrate</td>
</tr>
<tr>
<td><a href="PATTERN.md">PATTERN.md</a></td>
<td>The one pattern every crate follows, including the injection rule</td>
</tr>
<tr>
<td><a href="REVIEW-CHECKLIST.md">REVIEW-CHECKLIST.md</a></td>
<td>Every pass/fail check a crate is reviewed against</td>
</tr>
<tr>
<td><a href="templates/spec.md">templates/spec.md</a>, <a href="templates/brief.md">templates/brief.md</a></td>
<td>The two templates every crate's pages follow</td>
</tr>
<tr>
<td><a href="tm-entries.md">tm-entries.md</a></td>
<td>The Tastemaker rules that reach Ryo, the drafts' violations, and every entry the new tree needs</td>
</tr>
<tr>
<td><a href="gate-outcome.md">gate-outcome.md</a></td>
<td>The gate against build 139, and the measurements still open (section 8.9)</td>
</tr>
<tr>
<td><a href="checks/stub-workspace.py">checks/stub-workspace.py</a></td>
<td>Generates stubs and probes. BUILD.md section 3 gives the offline package checks. Each must exit 0 with zero
warnings.</td>
</tr>
</table>
