#!/usr/bin/env python3
"""profiling.py static [FOLDER ...] | outputs DIR [--crate LIB] | plant: review checklist section N (REVIEW-CHECKLIST.md;
profiling.md sections 1 and 8; PATTERN.md section 9; bead ryo-fmx3.1.13.23.4.166). Owner, 29 Nov: "every single crate needs
to have profiling for every type of profiling set on it"; "that must be added to your pass/fail rubric. a line item for each";
"B"; "we should have a data structure which holds all of our tools and we inject that". Prints one line per failure and
nothing when every check holds (exit 1 on a failure, 0 when clean, 2 when an input is missing or unreadable).

static (default: every crate folder that is not DROPPED) prints `<FOLDER> <N-line> <what>`:
  N56 the work order's `<n>. PROFILE` item, its labels and its DONE WHEN commands, each with an expected result;
  N49 engine crates: every `..Service::new` / `..Impl::new` FACTORIES line takes the kit (`ryo_measure::..Instruments`, or
      `E::Instruments` with the environment's `Instruments` slot), never `dyn`;
  N50 engine crates with points: the `<Crate>Point` enum in a `types` module and its `From<<Crate>Point> for PointName`; no
      `PointName(` outside a `types` line;
  N55 each `(per step)` point has its landing-gate line;
  N42 engine crates with points: tests.tsv has `<crate>_enters_every_point`;
  N57 every crate that takes the kit names `measure` in IMPORTS and MAY IMPORT; a language reaches it through `ryo_language`'s
      re-export (RECHECK-SHARED 29 Nov: the rule as REVIEW-CHECKLIST N57 states it);
  N53 engine crates: no `profile_tools`, `idiomatic-sh-profile-tools`, `ryo_profile`, `ThreadCpuClock`, `GateKit` or `Kit::all_on` on the listing, the moves or the
      brief's MAY IMPORT;
  N58 every crate: no item of the withdrawn designs (the `Profile` ledger, `LedgerLines`, `LintRound`, `#[metered]`,
      `#[unmetered`, `ryo_measure::Meter`, `Timed<`, an Env `::Profile` slot) on the listing;
  N12 lint, sdk, cli: the `PRICE_BY_CRATE=1` command;
  measure: pure (no other `ryo_` library, IMPORTS none), and (SIMPLER 29 Nov, owner: "simplify it") the one trait `Instruments`
      with its one Off, `InstrumentsOff`, and no per-tool trait (`every-tool-has-off` is retired: one Off for the trait).
outputs DIR reads DIR/by-crate.json (and DIR/meter.txt, the METER rows of a metered run, when present) and prints
  `MISSING <measure> <lib>`, `MISSING METER <lib> <tool>`, `MISSING KEY <point> <tool> <key>`, `NONZERO <P29|P30> <lib>`.
plant (or --plant) runs every failure class once over planted inputs, in memory, and prints the classes it did not catch.

TABLE FORM 30 Nov (templates/brief.md item 6 and section 5): the PROFILE item's `DONE WHEN:` names check IDs (`I3, I4`)
instead of holding commands. N56 then holds when every ID is a row of section 5's `### Builder checks` or `### Integrator
checks` table with a command and a Passes when, and the named rows' commands (a `see <ID> below` row's fenced block
included) run the collector, build-profile, and the benchmark matrix join. A DONE WHEN holding commands is read in the old
form, each command with its expected result, so briefs not yet converted stay green."""
from collections import Counter, defaultdict
from pathlib import Path
import gzip, json, math, os, re, subprocess, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import done_when as done_table
import sheet_lines
from sheet_lines import line_value

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LAYERS = ("domain", "application", "outbound", "inbound", "edges")
COMPOSERS = {"edges/sdk", "edges/cli"}
TOOLS_FOLDER = "benchmarks"
MEASURE = "domain/measure"
# OPT-IN 29 Nov (owner: "they can turn it on if they want sure but the default must not be that"): every real tool lives in the
# published crate idiomatic-sh-ryo-profile (outbound/profile); like measure it is not an engine crate for N49/N50/N42/N53
PROFILE = "outbound/profile"
LABELS = ["TAKES INSTRUMENTS:", "POINTS:", "NOT MEASURED AT A POINT:", "SWAPPABLE PARTS:", "OWNS:", "BENCH:", "DONE WHEN:"]
RESULT = re.compile(r"\b(prints|exits|writes|passes)\b")
GATE_LINE = "+0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff"  # SIMPLER 29 Nov: was "with AllOff"
REAL_TOOL = re.compile(r"profile_tools|idiomatic-sh-profile-tools|ryo_profile|idiomatic-sh-ryo-profile|ThreadCpuClock|GateKit|Kit::all_on|InstrumentsOnService\b|InstrumentsPort\b|\bInstruments[A-Z][A-Za-z]*Adapter\b")  # LAYOUT 29 Nov: + the profile port, its adapters and its application service; ON-ADAPTER 29 Nov: the application service withdrawn (kept here, so a stray mention is still caught); `InstrumentsOnAdapter` is matched by the adapter pattern  # PRODUCT-ALLOFF 29 Nov: + GateKit, ThreadCpuClock (owner "wrong" on O8); OPT-IN 29 Nov: + ryo_profile
WITHDRAWN = re.compile(r"ryo_operators::Profile\b|profile::interface::Profile\b|\bLedgerLines\b|\bLintRound\b|#\[metered\]|"
                       r"#\[unmetered|ryo_measure::Meter\b|\bTimed<|Env::Profile\b")
LINT_PATH = {"inbound/lint", "edges/sdk", "edges/cli"}
CHECK_IDS = re.compile(r"^[BI]\d+\b")
PROFILE_COMMANDS = ["benchmark-collector profile", "benchmark-collector build-profile", "verify.py matrix"]  # what the PROFILE checks must run


def untagged(text):
    """text without its bracketed history tags (`[changed: ..]`, `[new: ..]`, `[superseded: ..]`), nested brackets included"""
    out, depth = [], 0
    i = 0
    while i < len(text):
        if depth == 0 and re.match(r"\[(changed|new|superseded|derives)\b", text[i:]):
            depth = 1; i += 1; continue
        if depth:
            depth += {"[": 1, "]": -1}.get(text[i], 0); i += 1; continue
        out.append(text[i]); i += 1
    return "".join(out)


def read(path):
    with open(path, errors="replace") as fh:
        return fh.read()


def folders(root):
    out = []
    for layer in LAYERS:
        base = os.path.join(root, layer)
        if not os.path.isdir(base):
            continue
        for name in sorted(os.listdir(base)):
            if os.path.isfile(os.path.join(base, name, "sheet.md")):
                out.append(f"{layer}/{name}")
    for name in ("languages", TOOLS_FOLDER):
        if os.path.isfile(os.path.join(root, name, "sheet.md")):
            out.append(name)
    return [f for f in out if not read(os.path.join(root, f, "sheet.md")).startswith("DROPPED")]


def listing(text):
    """[(section, item line without its tag)] above `# NO LONGER PUBLIC`."""
    out, section = [], ""
    for raw in text.split("\n"):
        if raw.startswith("# NO LONGER PUBLIC"):
            break
        m = re.match(r"^# (USE CASES|PORTS|FACTORIES)", raw)
        if m:
            section = m.group(1)
            continue
        if not raw.strip() or raw.startswith("#"):
            continue
        out.append((section, re.split(r"  \[|  -- |  @", raw, maxsplit=1)[0].rstrip()))
    return out


def profile_item(brief):
    """The lines of the brief's `<n>. PROFILE` item, or None."""
    lines = brief.split("\n")
    for i, l in enumerate(lines):
        if re.match(r"^\s*\d+\.\s+PROFILE\b", l):
            body = []
            for l2 in lines[i + 1:]:
                if re.match(r"^\s*\d+\.\s+[A-Z]{2,}", l2) or l2.startswith("DECIDED") or l2.strip().startswith("```"):
                    break
                body.append(l2)
            return body
    return None


def label_text(body, label):
    """The text after a label, with its deeper-indented continuation lines."""
    for i, l in enumerate(body):
        if l.strip().startswith(label):
            text = [l.strip()[len(label):].strip()]
            indent = len(l) - len(l.lstrip())
            for l2 in body[i + 1:]:
                if not l2.strip() or len(l2) - len(l2.lstrip()) <= indent:
                    break
                text.append(l2.strip())
            return " ".join(text)
    return None


def done_when(body):
    for i, l in enumerate(body):
        if l.strip().startswith("DONE WHEN:"):
            cmds, indent = [], None
            for l2 in body[i + 1:]:
                if not l2.strip():
                    break
                ind = len(l2) - len(l2.lstrip())
                if indent is None:
                    indent = ind
                if ind < indent:
                    break
                if ind == indent:
                    cmds.append(l2.strip())
                else:
                    cmds[-1] += " " + l2.strip()
            return cmds
    return []


def check_ids(body, brief, say):
    """N56 in the table form: the PROFILE item's DONE WHEN names check IDs of section 5 (templates/brief.md)."""
    text = label_text(body, "DONE WHEN:") or ""
    ids = [w for w in re.split(r"[,\s]+", text) if w and w != "and"]
    for w in ids:
        if not re.fullmatch(r"[BI]\d+", w):
            say("N56", f"PROFILE item's DONE WHEN names `{w}`, not a check ID of section 5")
    table = done_table.parse(brief)
    if table is None:
        say("N56", "PROFILE item's DONE WHEN names check IDs but section 5 has no `### ... checks` table")
        return
    rows = done_table.rows(table)
    run = []
    for w in ids:
        if w not in rows:
            if re.fullmatch(r"[BI]\d+", w):
                say("N56", f"PROFILE item's DONE WHEN names {w}, which is no row of section 5")
            continue
        r = rows[w][2]
        cmd = done_table.command_text(table, r)
        if len(r) != 4 or not cmd.strip():
            say("N56", f"check {w} has no command")
        if len(r) != 4 or not r[3]:
            say("N56", f"check {w} has no Passes when (its expected result)")
        run.append(cmd)
    for c in PROFILE_COMMANDS:
        if not any(c in x.replace('"', '').replace("'", "") for x in run):
            say("N56", f"no check the PROFILE item names runs `{c}`")


def imports_line(sheet):
    return line_value(sheet, "IMPORTS")


def may_import(brief):
    m = re.search(r"^\s*\d+\.\s+MAY IMPORT\b(.*(?:\n\s{4,}.*)*)", brief, re.M)
    item = m.group(1) if m else ""
    body = profile_item(brief) or []
    extra = " ".join(l for l in body if "MAY IMPORT" in l)
    return item + " " + extra


def check_static(folder, files, out):
    sheet, api, brief = files.get("sheet.md", ""), files.get("api.txt", ""), files.get("brief.md", "")
    tests, moves = files.get("tests.tsv", ""), files.get("moves.tsv", "")
    engine = folder not in COMPOSERS | {TOOLS_FOLDER, MEASURE, PROFILE}
    items = listing(api)
    say = lambda n, what: out.append(f"{folder} {n} {what}")
    body = profile_item(brief)
    points = ""
    if body is None:
        say("N56", "brief.md has no `<n>. PROFILE` item")
    else:
        for lab in LABELS:
            if not label_text(body, lab):
                say("N56", f"PROFILE item has no `{lab}` line")
        if CHECK_IDS.match(label_text(body, "DONE WHEN:") or ""):
            check_ids(body, brief, say)
        else:
            cmds = done_when(body)
            if not cmds:
                say("N56", "PROFILE item's DONE WHEN has no command")
            commands = " ".join(cmds).replace('"', "").replace("'", "")
            for required in PROFILE_COMMANDS:
                if required not in commands:
                    say("N56", f"legacy PROFILE commands omit `{required}`")
            for c in cmds:
                if not RESULT.search(c):
                    say("N56", f"DONE WHEN line has no expected result: {c[:100]}")
        points = label_text(body, "POINTS:") or ""
        for m in re.finditer(r"`?([A-Za-z][A-Za-z0-9_]*)`?[^,;]*?\(per step\)", points):
            gate = label_text(body, "LANDING GATE:") or ""
            gates = " ".join(l.strip() for l in body if "LANDING GATE" in l or GATE_LINE in l) + " " + gate
            if m.group(1) not in gates or GATE_LINE not in gates:
                say("N55", f"per-step point `{m.group(1)}` has no landing-gate line")
    has_points = bool(points) and not points.lower().startswith("none")
    if body:
        bench = label_text(body, "BENCH:") or ""
        targets = set(re.findall(r"benches/([\w-]+)\.rs", bench))
        if folder == "languages" and "benchmarks/provider/bench.rs" in bench and re.search(
                r'\[\[bench\]\]\s+name\s*=\s*"provider"', bench):
            targets.add("provider")
        if not targets or not re.search(r"4\s*[*×]?\s*N", bench, re.I):
            say("N35", "BENCH must name a target and its N and 4N growth case")
        for target in sorted(targets):
            if not re.search(r"--bench\s+" + re.escape(target) + r"\b", brief):
                say("N36", f"no invocation for bench target {target}")
        methods = {m[1] for _, item in items if (m := re.match(
            r"^pub fn [\w:]+(?:UseCase|Service)::(\w+)\b", item)) and m[1] != "new"}
        mapped = bench + " " + " ".join(line for line in brief.splitlines() if "--bench " in line)
        for method in sorted(methods):
            if not re.search(r"\b" + re.escape(method) + r"\b", mapped):
                say("N36", f"map public method {method} to its bench target and fixture invocation")
    if folder in {"edges/cli", "edges/sdk"}:
        before = api.partition("# NO LONGER PUBLIC")[0]
        composition = r"Linter::new`? composes" if folder.endswith("sdk") else r"main`? passes"
        factory = r"instrumentation::Off\(\)"
        if not re.search(composition + r" `?" + factory, before):
            say("N53", "default entry lacks its instrumentation::Off composition")
        if folder.endswith("sdk"):
            signature = next((line for _, line in items if "Linter::instrumented<" in line), "")
            kits = re.findall(r"(\w+): ryo_measure::(?:instruments::interface::)?Instruments\b", signature)
            reports = re.findall(r"(\w+): ryo_lint::SessionReportPort\b", signature)
            if not any(re.search(r", " + k + r", " + r + r"\) -> Self", signature) for k in kits for r in reports):
                say("N53", "instrumented must take its Instruments and SessionReportPort parameters")
        for _, decl in items:
            if REAL_TOOL.search(decl):
                say("N53", f"default edge exposes a real tool: {decl[:100]}")
    if engine:
        for section, line in items:
            m = re.match(r"^pub fn \S+?::(\w+(?:Service|Impl))::new\(", line)
            if section == "FACTORIES" and m:
                exempt_by_scope = m.group(1) in (label_text(body or [], "NOT MEASURED AT A POINT:") or "")  # settlement 3: named under NOT MEASURED AT A POINT (per element)
                envs_here = {e.group(1) for _, x in items for e in [re.match(r"^pub type \S*::(\w+Env)::Instruments:", x)] if e}
                kit = r"(?:ryo_measure::(?:instruments::interface::)?|ryo_language::)Instruments\b"
                args = line.partition("::new(")[2].partition(")")[0]
                # Form B passes a port record, sometimes through a closure that constructs another port record.
                record_params = args
                for _ in range(2):
                    for record in re.findall(r"\b([\w:]+Ports)<(\w+)>", record_params):
                        decl = next((item for _, item in items if item.startswith("pub struct " + record[0] + "<")), "")
                        record_params += " " + decl.partition("{")[2]
                env = re.search(r"\b(\w+)::Instruments\b", record_params)
                via_env = env and any(re.search(r"\b" + env[1] + r":\s*[\w:]*\b" + e + r"\b", line)
                                      for e in envs_here)
                if not via_env:
                    owner = line.split("::new(", 1)[0].removeprefix("pub fn ")
                    for _, decl in items:
                        bound = re.match(r"pub struct " + re.escape(owner) + r"<(\w+):\s*([\w:]+Env)\b", decl)
                        if not bound or bound[1] not in [a.strip() for a in args.split(",")]:
                            continue
                        env_path = re.escape(bound[2])
                        has_slot = any(re.match(r"pub type " + env_path + r"::Instruments:\s*" + kit, x)
                                       for _, x in items)
                        accessor = "pub fn " + bound[2] + "::instruments(&self) -> &Self::Instruments"
                        via_env = has_slot and any(x == accessor for _, x in items)
                bounded = re.findall(r"\b(\w+):\s*" + kit, line)
                via_param = any(re.search(r"\b" + param + r"\b", args) for param in bounded)
                direct = re.search(r"\bimpl\s+" + kit, args)
                if not (via_env or via_param or direct or exempt_by_scope):
                    say("N49", f"constructor does not take the kit: {line[:120]}")
        envs = {m.group(1) for _, l in items for m in [re.match(r"^pub trait \S*::(\w+Env)\b", l)] if m}
        for env in sorted(envs):
            if not any(re.match(rf"^pub type \S*::{env}::Instruments:\s*ryo_measure::(?:instruments::interface::)?Instruments\b", l) for _, l in items):
                say("N49", f"`{env}` has no `Instruments` slot bounded by the kit")
        if has_points:
            whole = [re.split(r"  \[", l, maxsplit=1)[0] for l in api.split("\n") if not l.startswith("#")]
            for stable, variant in re.findall(r"`([a-z][a-z_.<>]+)`\s*\(\s*`([A-Z]\w*)`", points):
                declared = re.search(r"^pub (?:enum )?[\w:]+Point::" + re.escape(variant) + r"\b[^\n]*", api, re.M)
                if not declared:
                    say("N50", f"point {stable} lacks listed variant {variant}")
                elif named := re.search(r'  -- "([a-z_][.\w<>]+)"', declared[0]):
                    if named[1] != stable:
                        say("N50", f"variant {variant} names {named[1]}, brief says {stable}")
            if not any(re.match(r"^pub enum ryo_\w+::(\w+::)*\w+Point\b(?!::)", l) for l in whole):
                say("N50", "no `<Crate>Point` enum on the listing (public, or under NO LONGER PUBLIC as `-- SURFACE private`)")
            if folder == "languages":
                for lib in COLUMNS["L9"]:
                    point = lib + "::" + lib[4:].capitalize() + "Point"
                    if not any(l == f"impl core::convert::From<{point}> for ryo_language::PointName" for _, l in items):
                        say("N50", f"missing {point} conversion to ryo_language::PointName")
            elif not any(re.match(r"^impl core::convert::From<\S+Point> for instrumentation::PointName", l) for l in whole):
                say("N50", "no `impl From<<Crate>Point> for instrumentation::PointName` on the listing")
            if not any(r.split("\t")[2:3] and r.split("\t")[2].endswith("_enters_every_point") for r in tests.split("\n")):
                say("N42", "tests.tsv has no `<crate>_enters_every_point` row")
        for _, l in items:
            if "PointName(" in l and "::types::" not in l.split("PointName(")[0]:
                say("N50", f"`PointName(` outside a types line: {l[:100]}")
        hits = [l for _, l in items if REAL_TOOL.search(l)]
        # PRODUCT-ALLOFF 29 Nov: a row's or MAY IMPORT's history tags (`[changed: ..]`, `[new: ..]`) record what left; only the text
        # outside them is the crate's dependency or file
        hits += [r for r in moves.split("\n") if REAL_TOOL.search(untagged(r))]
        if REAL_TOOL.search(untagged(may_import(brief))):
            hits.append("brief MAY IMPORT")
        for h in hits:
            say("N53", f"names a real tool: {h[:100]}")
    takes_kit = body is not None and not (label_text(body, "TAKES INSTRUMENTS:") or "").lower().startswith("none:") or folder in COMPOSERS
    # N57 (RECHECK-SHARED 29 Nov): every crate that takes the kit names `measure`; a language reaches it through `ryo_language`'s
    # re-export (`ryo_language::Instruments`; languages decision 8), so its IMPORTS line is `language`
    if folder not in (MEASURE, TOOLS_FOLDER, PROFILE, "languages") and takes_kit:
        if "measure" not in re.sub(r"\(.*?\)", "", imports_line(sheet)).replace("`", ""):
            say("N57", "the sheet's IMPORTS line does not name `measure`")
        if "measure" not in may_import(brief):
            say("N57", "the brief's MAY IMPORT does not name `measure`")
    for _, l in items:
        if WITHDRAWN.search(l):
            say("N58", f"an item of a withdrawn design: {l[:100]}")
    if folder in LINT_PATH and "PRICE_BY_CRATE=1" not in brief:
        say("N12", "the brief carries no `PRICE_BY_CRATE=1` command")
    if folder == MEASURE:
        for _, l in items:
            m = re.search(r"\bryo_(?!measure\b)[a-z_]+::", l)
            if m:
                say("N53", f"measure names another crate: {l[:100]}")
        if not re.match(r"\s*none\b", imports_line(sheet)):
            say("N53", "measure's IMPORTS line is not `none`")
        # SIMPLER 29 Nov (owner: "simplify it"): one trait, one Off; `every-tool-has-off` retired (was: each tool trait has its Off and slot)
        if not any(x.startswith("pub trait instrumentation::Instruments:") for _, x in items):
            say("one-off", "measure lists no `Instruments` trait")
        service = "instrumentation::InstrumentsService"
        declarations = {line for _, line in items}
        for required in (f"pub struct {service}", f"pub use {service} as InstrumentsOff"):
            if required not in declarations:
                say("one-off", f"measure lacks `{required}`")
        for _, l in items:
            m = re.match(r"^pub trait ryo_measure::(\w+)::interface::(\w+)\b", l)
            if m and m.group(2) != "Instruments":
                say("one-off", f"a per-tool trait is back: `{m.group(2)}`")


def static(root, wanted):
    out = []
    for folder in wanted or folders(root):
        d = os.path.join(root, folder)
        if not os.path.isdir(d):
            print(f"{folder}: no such folder", file=sys.stderr)
            sys.exit(2)
        files = {n: read(os.path.join(d, n)) for n in ("sheet.md", "api.txt", "brief.md", "tests.tsv", "moves.tsv")
                 if os.path.exists(os.path.join(d, n))}
        check_static(folder, files, out)
    return out


# ---------------------------------------------------------------- outputs
COLUMNS = {"tab": ["ryo_table"], "tree": ["ryo_tree"], "sym": ["ryo_symbols"], "rel": ["ryo_relations"],
           "ops": ["ryo_operators"], "rql": ["ryo_ryoql"], "plan": ["ryo_plan"], "prog": ["ryo_programs"],
           "scr": ["ryo_screen"], "exe": ["ryo_execute"], "proj": ["ryo_cross_file"], "lang": ["ryo_language"],
           "store": ["ryo_store"], "cache": ["ryo_cache"], "corp": ["ryo_corpus"], "sched": ["ryo_scheduler"],
           "L9": ["ryo_python", "ryo_typescript", "ryo_rust", "ryo_go", "ryo_html", "ryo_css", "ryo_markdown", "ryo_json",
                  "ryo_toml"],
           "lint": ["ryo_lint"], "val": ["ryo_validate"], "sdk": ["ryo"], "cli": ["ryo_cli"], "prof": ["ryo_profile"],
           "bm": ["benchmark", "benchmark_contracts", "profile_tools"], "meas": ["ryo_measure"]}
PER_CRATE = ["P1", "P2", "P6", "P11", "P12", "P13", "P14", "P15", "P16", "P17", "P18", "P19", "P20", "P21", "P22", "P26", "P27",
             "P28", "P29", "P30", "P39", "P40"]
# Names spelled out by the checklist and benchmark matrix writer.
KIND = {word.split("-")[0]: word for word in (
    "P1-wall P2-cpu P6-samples P11-utilisation P12-startup-ir P13-instructions P14-inclusive "
    "P15-cache-misses P16-branch-misses P17-hardware P26-faults P27-switches P28-migrations P18-peak-rss P19-peak-heap P20-heap-at-peak P21-alloc-calls "
    "P22-alloc-bytes P29-syscalls P30-io-bytes P39-binary-bytes P40-compile-s").split()}
UNITS = {
    "P1": "s", "P2": "CPU-s", "P6": "samples", "P11": "ratio", "P12": "Ir", "P13": "Ir", "P14": "Ir",
    "P15": "misses", "P16": "mispredicts", "P17": "cycles", "P18": "MiB", "P19": "bytes", "P20": "bytes",
    "P21": "calls", "P22": "bytes", "P26": "faults", "P27": "count", "P28": "count", "P29": "calls",
    "P30": "bytes", "P39": "bytes", "P40": "s",
}
COMPONENTS = {
    "P15": ("I1", "D1", "LL"), "P16": ("conditional", "indirect"),
    "P17": ("cycles", "instructions", "cache_misses", "branch_misses"),
    "P26": ("minor", "major"), "P27": ("voluntary", "involuntary"), "P30": ("read", "written"),
}
NO_SYSCALLS = {"ryo_table", "ryo_tree", "ryo_symbols", "ryo_relations", "ryo_operators", "ryo_ryoql", "ryo_plan", "ryo_programs",
         "ryo_screen", "ryo_execute", "ryo_cross_file", "ryo_measure"}
NO_FILE_BYTES = NO_SYSCALLS | {"ryo_store", "ryo_scheduler", "ryo_validate"}
ZERO_LIBS = {"P29": NO_SYSCALLS, "P30": NO_FILE_BYTES}
KEYS = {"clock": ["calls", "cpu_ns", "self_cpu_ns", "wall_ns", "off_cpu_ns", "p50_ns", "p90_ns", "p99_ns", "max_ns"],
        "allocations": ["calls", "allocs", "alloc_bytes"], "counts": ["calls"],
        "trace": ["calls"], "instructions": ["calls"], "samples": ["calls"],
        "heap": ["calls", "live_bytes", "live_blocks", "peak_bytes", "peak_growth_bytes"],
        "hardware": ["calls", "cycles", "instructions", "cache_misses", "branch_misses"],
        "run_counters": ["calls", "cpu_ns"]}
POINT_FREE = {"ryo_relations", "ryo_symbols", "ryo_measure", "ryo_profile", "ryo_cli",
              "benchmark", "benchmark_contracts", "profile_tools"}
TWIN_TOOLS = {"clock", "counts", "trace", "hardware", "run_counters"}


def matrix(root):
    """{(measure, lib): cell} from profiling.md section 3."""
    cells, head = {}, None
    for l in read(os.path.join(root, "profiling.md")).split("\n"):
        if l.startswith("| Id | tab |"):
            head = [c.strip() for c in l.strip("|").split("|")]
            if len(head) != len(COLUMNS) + 1 or set(head[1:]) != COLUMNS.keys():
                raise ValueError(f"profiling.md: invalid matrix columns {head[1:]}")
            continue
        if head and l.startswith("| P"):
            row = [c.strip() for c in l.strip("|").split("|")]
            if len(row) != len(head) or (row[0], "ryo_table") in cells:
                raise ValueError(f"profiling.md: invalid or repeated matrix row {row[0]}")
            for col, cell in zip(head[1:], row[1:]):
                if not re.fullmatch(r"[Dn](?:/[Dn])?" if col == "L9" else r"[Dn]", cell):
                    raise ValueError(f"profiling.md: invalid matrix cell {row[0]} {col}: {cell}")
                for k, lib in enumerate(COLUMNS[col]):
                    part = cell.split("/")[1 if col == "L9" and k >= 3 and "/" in cell else 0]
                    cells[(row[0], lib)] = part
        elif head and not l.startswith("|"):
            if cells:
                break
    expected = {f"P{i}" for i in range(1, 41) if i != 10}
    if {p for p, _ in cells} != expected:
        raise ValueError("profiling.md: missing or unexpected active measure in matrix")
    return cells


def dimensions(measure, value, parts):
    """Validate the breakdowns whose fields depend on the observed method, syscall or worker."""
    if not isinstance(parts, dict):
        return False
    count = lambda x: type(x) is int and x >= 0
    seconds = lambda x: type(x) in (int, float) and math.isfinite(x) and x >= 0
    if measure == "P14":
        return bool(parts) and all("::" in method and isinstance(row, dict) and count(row.get("calls"))
                                   and count(row.get("inclusive_ir")) for method, row in parts.items())
    if measure == "P29":
        return bool(parts) and all(name and count(n) for name, n in parts.items()) and sum(parts.values()) == value
    if measure == "P11":
        workers = parts.get("actual_workers")
        if any(tid not in {"actual_workers", "elapsed_wall_s"} and not re.fullmatch(r"[1-9]\d*", tid) for tid in parts):
            return False
        samples = [row for tid, row in parts.items() if tid.isdigit()]
        if not count(workers) or not workers or len(samples) != workers:
            return False
        if not all(isinstance(row, dict) and seconds(row.get("busy_cpu_s")) and seconds(row.get("elapsed_wall_s"))
                   and 0 <= row["busy_cpu_s"] <= row["elapsed_wall_s"] and row["elapsed_wall_s"] > 0 for row in samples):
            return False
        intervals = {row["elapsed_wall_s"] for row in samples}
        elapsed = parts.get("elapsed_wall_s", next(iter(intervals)) if len(intervals) == 1 else None)
        if not seconds(elapsed) or elapsed <= 0:
            return False
        actual = sum(row["busy_cpu_s"] for row in samples) / (workers * elapsed)
        return seconds(value) and value <= 1 and math.isclose(actual, value, rel_tol=1e-6)
    if measure in {"P26", "P27", "P30"}:
        readings = [parts.get(name) for name in COMPONENTS[measure]]
        return all(count(n) for n in readings) and sum(readings) == value
    return True


def check_outputs(data, meter, cells, only, out, meter_hardware=None):
    if not isinstance(data, dict) or not isinstance(data.get("kinds"), dict):
        out.append("INVALID by-crate.json: missing measure inventory")
        return
    target = data.get("target", "")
    if not isinstance(target, str):
        target = ""
    if not target.startswith(("image:", "crate:")):
        out.append("INVALID by-crate.json: missing collection target")
    if only and target.startswith("crate:") and target != "crate:" + only:
        out.append(f"WRONG TARGET {target} for {only}")
    if target.endswith("_metered") and meter is None:
        out.append(f"MISSING METER {target}")
    if meter is not None and target in {"image:vec", "image:vec_ts", "image:vec_rust", "image:tm", "image:ryo"}:
        out.append(f"UNEXPECTED METER {target}")
    kinds = data["kinds"]
    libs = [only] if only else sorted({lib for _, lib in cells} | {"ryo_measure"})
    for p in PER_CRATE:
        kind = KIND[p]
        for lib in libs:
            if (p == "P11" and lib != "ryo_scheduler") or cells.get((p, lib), "").startswith("n"):
                continue
            entries = kinds.get(kind)
            entry = entries.get(lib) if isinstance(entries, dict) else None
            value = entry.get("value") if isinstance(entry, dict) else None
            if isinstance(entry, dict):
                if entry.get("unit") != UNITS[p]:
                    out.append(f"INVALID UNIT {kind} {lib}, expected {UNITS[p]}")
                components = entry.get("components", {})
                if not dimensions(p, value, components):
                    out.append(f"INVALID BREAKDOWN {kind} {lib}")
                for field in COMPONENTS.get(p, ()):
                    reading = components.get(field) if isinstance(components, dict) else None
                    if type(reading) is not int or reading < 0:
                        if p == "P17" and reading == "unsupported" and entry.get("refusal"):
                            continue
                        out.append(f"INVALID COMPONENT {kind} {lib} {field}")
                if p == "P17" and isinstance(components, dict) and value != components.get("cycles"):
                    out.append(f"INVALID HARDWARE TOTAL {lib}")
                if p == "P17" and value == "unsupported" and entry.get("refusal"):
                    continue
            if type(value) not in (int, float) or not math.isfinite(value) or value < 0 or (p == "P6" and value == 0):
                out.append(f"MISSING {p} {lib}")
            elif lib in ZERO_LIBS.get(p, ()) and value != 0:
                out.append(f"NONZERO {p} {lib}")
    if meter is None:
        return
    rows = [r.split("\t") for r in meter.split("\n") if r.startswith("METER\t")]
    if not rows:
        out.append("MISSING METER: empty metered capture")
    twin = target.endswith("_metered")
    emitted = {r[2] for r in rows if len(r) >= 5}
    known = {lib for _, lib in cells}
    if any(len(r) < 5 for r in rows) or emitted - known:
        out.append("INVALID METER: malformed row or unknown library")
    for lib in sorted(emitted & POINT_FREE):
        out.append(f"UNEXPECTED METER {lib}: the work order declares no points")
    oracle = data.get("expected_points")
    if twin:
        if not isinstance(oracle, dict) or not all(isinstance(group, dict) for group in oracle.values()):
            out.append("MISSING fixture point inventory")
            oracle = {}
        expected = {(lib, point, tool) for lib, group in oracle.items() for point in group for tool in TWIN_TOOLS}
        observed = {(r[2], r[1], r[3]) for r in rows if len(r) >= 5}
        if expected != observed:
            out.append("INVALID METER inventory against fixture")

    required = (set(libs) if only or not twin else emitted.copy()) - POINT_FREE
    provider = None
    if twin:
        provider = {"image:vec_metered": "ryo_python", "image:vec_ts_metered": "ryo_typescript",
                    "image:vec_rust_metered": "ryo_rust"}.get(target)
        if provider:
            required.update(("ryo", provider))
    for lib in sorted(required | emitted):
        mine = [r for r in rows if len(r) > 3 and r[2] == lib]
        if not mine:
            out.append(f"MISSING METER {lib}")
            continue
        seen = set()
        call_counts = {}
        points = {r[1] for r in mine}
        if lib == provider and provider.removeprefix("ryo_") + ".walk.finished" not in points:
            out.append(f"MISSING POINT {lib} {provider.removeprefix('ryo_')}.walk.finished")
        if twin and lib == "ryo":
            for point in {"sdk.linter.new", "sdk.linter.lint"} - points:
                out.append(f"MISSING POINT {lib} {point}")
        for r in mine:
            point, tool = r[1], r[3]
            prefix = "sdk" if lib == "ryo" else lib.removeprefix("ryo_")
            if not point.startswith(prefix + "."):
                out.append(f"WRONG POINT OWNER {lib} {point}")
            pair = (point, tool)
            if twin and tool not in TWIN_TOOLS:
                out.append(f"UNEXPECTED TWIN TOOL {lib} {point} {tool}")
            if pair in seen or tool not in KEYS or not re.fullmatch(r"[a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+", point):
                out.append(f"INVALID METER {lib} {point} {tool}")
            seen.add(pair)
            values = {}
            for entry in r[4:]:
                key, eq, value = entry.partition("=")
                if not eq or not value or key in values:
                    out.append(f"INVALID KEY {point} {tool} {key}")
                values[key] = value
            if twin and tool == "counts" and point in oracle.get(lib, {}):
                expected_counts = oracle[lib][point]
                if (not isinstance(expected_counts, dict) or "calls" not in expected_counts
                        or set(values) != set(expected_counts)
                        or any(type(n) is not int or n < 0 or values.get(key) != str(n)
                               for key, n in expected_counts.items())):
                    out.append(f"INVALID fixture counts {lib} {point}")
            for key in KEYS.get(tool, []):
                if key not in values:
                    out.append(f"MISSING KEY {point} {tool} {key}")
                elif tool == "hardware" and key != "calls" and values[key] == "unsupported":
                    events = kinds.get(KIND["P17"], {}) if meter_hardware is None else meter_hardware
                    event = events.get(lib, {})
                    if not event.get("refusal") or event.get("components", {}).get(key) != "unsupported":
                        out.append(f"UNSUPPORTED without matching PMU refusal {lib} {point} {key}")
                elif not values[key].isascii() or not values[key].isdigit() or (key == "calls" and not int(values[key])):
                    out.append(f"INVALID VALUE {point} {tool} {key}")
            if values.get("calls", "").isascii() and values["calls"].isdigit():
                calls = int(values["calls"])
                if call_counts.setdefault(point, calls) != calls:
                    out.append(f"INCONSISTENT CALLS {point} {tool}")
            for key, value in values.items():
                if tool == "counts" and (not value.isascii() or not value.isdigit()):
                    out.append(f"INVALID COUNTER {point} {key}")
                elif key.startswith("outcome.") and (not value.isascii() or not value.isdigit()):
                    out.append(f"INVALID OUTCOME {point} {key}")
            if tool == "clock" and all(values.get(k, "").isdigit() for k in ("p50_ns", "p90_ns", "p99_ns", "max_ns")):
                times = [int(values[k]) for k in ("p50_ns", "p90_ns", "p99_ns", "max_ns")]
                if times != sorted(times):
                    out.append(f"INVALID clock quantiles {point}")
        for point in sorted(points):
            for tool in TWIN_TOOLS:
                if (point, tool) not in seen:
                    out.append(f"MISSING METER {lib} {point} {tool}")



def check_trace(events, meter):
    """Reconcile the point inventory and the trace call counts with the closed Chrome event stream."""
    if isinstance(events, dict):
        events = events.get("traceEvents")
    if not isinstance(events, list):
        raise ValueError("expected a Chrome event array")
    stacks = defaultdict(list)
    completed = Counter()
    for event in events:
        if event.get("ph") not in ("B", "E"):
            continue
        stack = stacks[event["pid"], event["tid"]]
        ts = event["ts"]
        if type(ts) not in (int, float) or not math.isfinite(ts):
            raise ValueError("invalid event timestamp")
        if event["ph"] == "B":
            stack.append((event["name"], ts))
        else:
            if not stack:
                raise ValueError("unmatched trace end")
            name, start = stack.pop()
            if event.get("name", name) != name or ts < start:
                raise ValueError("unmatched trace span")
            completed[name] += 1
    reported = Counter()
    for line in meter.splitlines():
        fields = line.split("\t")
        if fields[:1] == ["METER"] and fields[3:4] == ["trace"]:
            calls = dict(field.split("=", 1) for field in fields[4:])["calls"]
            reported[fields[1]] += int(calls)
    if any(stacks.values()) or not completed or reported != completed:
        raise ValueError("Chrome spans differ from METER trace calls")


def callgrind_methods(path, components):
    """Sum incoming calls and Ir for each qualified method in the original Callgrind event stream."""
    names = {}
    calls = Counter()
    cost = Counter()
    callee = None
    pending = None
    ir = None
    positions = 1
    with (gzip.open if path.suffix == ".gz" else open)(path, "rt", errors="replace") as trace:
        for line in trace:
            if line.startswith("events:"):
                events = line.split()[1:]
                ir = events.index("Ir") if "Ir" in events else None
            elif line.startswith("positions:"):
                positions = len(line.split()) - 1
            elif line.startswith(("cfn=", "fn=")):
                name = line.partition("=")[2].strip()
                ref = re.fullmatch(r"\((\d+)\)(?: (.*))?", name)
                if ref:
                    if ref[2]:
                        names[ref[1]] = ref[2]
                    name = names.get(ref[1], "")
                if line.startswith("cfn="):
                    callee = re.sub(r"'\d+$", "", name)
            elif line.startswith("calls="):
                pending = int(line[6:].split()[0])
            elif pending is not None and re.match(r"[0-9*+-]", line):
                if ir is None:
                    raise ValueError("Callgrind trace lacks Ir")
                counts = line.split()[positions:]
                calls[callee] += pending
                cost[callee] += int(counts[ir]) if ir < len(counts) else 0
                pending = None
    if ir is None or pending is not None:
        raise ValueError("incomplete Callgrind trace")
    for method, record in components.items():
        if method not in calls or (record["calls"], record["inclusive_ir"]) != (calls[method], cost[method]):
            raise ValueError(f"Callgrind incoming calls/Ir differ for {method}")


def check_artifact(directory, measure, lib, row):
    """Read the collector's original observer file, relative to its capture directory."""
    artifact = row.get("artifact")
    if not isinstance(artifact, str) or not artifact:
        raise ValueError("missing artifact path")
    root = Path(directory).resolve()
    path = (root / artifact).resolve()
    if not path.is_relative_to(root) or path.name in {"by-crate.json", "meter.txt"}:
        raise ValueError("expected an original observer file in the capture")
    if not path.is_file() or not path.stat().st_size:
        raise ValueError(f"missing or empty {artifact}")
    if measure == "P11":
        threads = json.loads(path.read_bytes())
        workers = {tid: counts for tid, counts in row["components"].items() if tid.isdigit()}
        if not workers or set(threads) != set(workers):
            raise ValueError("worker sample inventory differs")
        for tid, counts in workers.items():
            pair = threads[tid]
            for start, end, field in (("start_cpu_s", "last_live_cpu_s", "busy_cpu_s"),
                                      ("start_time_s", "last_live_time_s", "elapsed_wall_s")):
                first, last = pair[start], pair[end]
                if not all(type(v) in (int, float) and math.isfinite(v) and v >= 0 for v in (first, last)):
                    raise ValueError(f"invalid live sample for TID {tid}")
                if last < first or not math.isclose(last - first, counts[field], abs_tol=1e-9):
                    raise ValueError(f"live samples differ for TID {tid} {field}")
    if measure == "P29":
        # Attribute each raw stack once, at its first mapped frame in native return order.
        frame_map = json.loads((root / "frame-map.json").read_bytes())
        owners = {}
        for library, symbols in frame_map.items():
            for symbol in symbols:
                if not symbol or (symbol in owners and owners[symbol] != library):
                    raise ValueError("ambiguous observer frame map")
                owners[symbol] = library
        if lib not in frame_map:
            raise ValueError(f"missing frame map for {lib}")
        calls = Counter()
        for line in path.read_text().splitlines():
            if line.split("\t")[:3] == ["kind", "count", "bytes"]:
                continue
            kind, count, size, stack = line.split("\t", 3)
            if not kind or not count.isdecimal() or not size.isdecimal():
                raise ValueError("invalid raw syscall row")
            frames = stack.split()
            attribution = next((owners[frame] for frame in frames if frame in owners), None)
            if attribution is None:
                raise ValueError("unmapped native syscall stack")
            if attribution == lib:
                calls[kind] += int(count)
        if calls != Counter(row["components"]):
            raise ValueError(f"attributed syscall kinds differ for {lib}")
    if measure == "P14":
        callgrind_methods(path, row["components"])
    if measure == "P6" and lib == "ryo_measure":
        # The emitter-free crate must still have a sampled frame on the exercising workload.
        with path.open("rb") as stream:
            binary = stream.read(8) in (b"PERFILE2", b"2ELIFREP")
        if binary:
            perf = subprocess.run(["perf", "script", "-i", str(path)], capture_output=True, text=True)
            if perf.returncode:
                raise ValueError("perf could not decode the sampling artifact")
            attributed = re.search(r"(?m)^\s*[0-9a-fA-F]+\s+.*\bryo_measure::", perf.stdout)
        else:
            with path.open(errors="replace") as stream:
                attributed = any(re.search(r"^\s*[0-9a-fA-F]+\s+.*\bryo_measure::", line) for line in stream)
        if not attributed:
            raise ValueError("no attributable ryo_measure frame in the original perf samples")
    if measure == "P17":
        fields = row.get("components", {})
        unavailable = [event for event in COMPONENTS[measure] if fields.get(event) == "unsupported"]
        if unavailable:
            refusal = row.get("refusal")
            raw = path.read_text(errors="replace")
            if (not isinstance(refusal, str) or refusal not in raw or not re.search(
                    r"not (?:supported|counted|permitted)|permission|denied|unavailable|unsupported", refusal, re.I)):
                raise ValueError("PMU refusal missing from observer output")
            for event in unavailable:
                perf_event = event.replace("_", "-")
                if re.search(r"^\s*[0-9][0-9,.]*\s+" + re.escape(perf_event) + r"\b", raw, re.M):
                    raise ValueError(f"perf stat counted {event} marked unsupported for {lib}")


def outputs(root, args):
    if not args:
        print("usage: profiling.py outputs DIR [--crate LIB]", file=sys.stderr)
        sys.exit(2)
    d = args[0]
    selectors = args[1:]
    if selectors and (selectors[::2] != ["--crate"] * len(selectors[1::2]) or not selectors[1::2]):
        return ["usage: profiling.py outputs DIR [--crate LIB]..."]
    libraries = selectors[1::2] or [None]
    try:
        data = json.loads(read(os.path.join(d, "by-crate.json")))
    except (OSError, ValueError) as e:
        print(f"{d}/by-crate.json: {e}", file=sys.stderr)
        sys.exit(2)
    meter_path = os.path.join(d, "meter.txt")
    meter = read(meter_path) if os.path.exists(meter_path) else None
    out = []
    cells = matrix(root)
    for lib in libraries:
        if lib is not None and ("P6", lib) not in cells:
            out.append(f"UNKNOWN LIBRARY {lib}")
        else:
            check_outputs(data, meter, cells, lib, out)
    if isinstance(data, dict) and isinstance(data.get("kinds"), dict):
        for measure in PER_CRATE:
            entries = data["kinds"].get(KIND[measure], {})
            for lib in libraries if libraries != [None] else sorted({lib for _, lib in cells}):
                row = entries.get(lib) if isinstance(entries, dict) else None
                if isinstance(row, dict) and not cells.get((measure, lib), "n").startswith("n"):
                    try:
                        check_artifact(d, measure, lib, row)
                    except (ValueError, OSError, AttributeError, KeyError, TypeError, IndexError) as exc:
                        out.append(f"INVALID ARTIFACT {measure} {lib}: {exc}")
    if meter and isinstance(data, dict) and str(data.get("target")).endswith("_metered"):
        try:
            check_trace(json.loads(read(os.path.join(d, "trace.json"))), meter)
        except (OSError, ValueError, KeyError, TypeError, AttributeError) as exc:
            out.append(f"INVALID TRACE {exc}")
    return out


# ---------------------------------------------------------------- plant
def plant(root):
    missed = []
    cells = matrix(root)
    full = {"target": "crate:ryo_table", "kinds": {}}
    for p in PER_CRATE:
        entries = {}
        for lib in {lib for _, lib in cells} | {"ryo_measure"}:
            value = 0 if lib in ZERO_LIBS.get(p, ()) else 8
            entries[lib] = {"value": value, "unit": UNITS[p],
                            "components": {key: value for key in COMPONENTS.get(p, ())}}
            if p == "P11":
                entries[lib].update(value=0.5, components={"actual_workers": 1, "101": {"busy_cpu_s": 1, "elapsed_wall_s": 2}})
            if p == "P14":
                entries[lib]["components"] = {lib + "::exercise": {"calls": 2, "inclusive_ir": value}}
            if p == "P29":
                entries[lib]["components"] = {"futex" if lib in NO_FILE_BYTES else "read": value}
            if p in {"P26", "P27", "P30"}:
                fields = COMPONENTS[p]
                entries[lib]["components"] = {fields[0]: value, fields[1]: 0}
        full["kinds"][KIND[p]] = entries
    out = []
    check_outputs(full, None, cells, None, out)
    if out:
        missed.append(f"a complete by-crate.json prints {len(out)} lines")
    for lib in ("ryo_store", "ryo_scheduler", "ryo_validate"):
        # The full capture contains eight measured syscalls and zero file bytes for each of these libraries.
        entry = full["kinds"][KIND["P30"]][lib]
        for direction in ("read", "written"):
            entry["value"] = entry["components"][direction] = 1
            errors = []
            check_outputs(full, None, cells, None, errors)
            if errors != [f"NONZERO P30 {lib}"]:
                missed.append(f"positive {direction} bytes for {lib}: {errors}")
            entry["value"] = entry["components"][direction] = 0
    for name, changed in [
        ("invented kind", dict(full, kinds={name + "-fake": value for name, value in full["kinds"].items()})),
        ("wrong workload", dict(full, target="crate:ryo_other")),
        ("missing diagnostic capture", dict(full, target="image:vec_metered")),
    ]:
        errors = []
        check_outputs(changed, None, cells, "ryo_table", errors)
        if not errors:
            missed.append(name)
    for name, meter in [("empty capture", ""), ("wrong library", "METER\tx.step\tryo_other\tcounts\tcalls=1"),
                        ("partial point", "METER\tx.step\tryo_table\tclock\tcalls=0")]:
        errors = []
        check_outputs(full, meter, cells, "ryo_table", errors)
        if not errors:
            missed.append(name)
    workers = full["kinds"][KIND["P11"]]["ryo_scheduler"]["components"]
    workers["bogus"] = {}
    errors = []
    check_outputs(full, None, cells, None, errors)
    if errors != ["INVALID BREAKDOWN P11-utilisation ryo_scheduler"]:
        missed.append("unidentified worker component")
    del workers["bogus"]
    trace_rows = "METER\tsdk.linter.new\tryo\ttrace\tcalls=1"
    begin = {"pid": 1, "tid": 2, "ts": 0, "ph": "B", "name": "sdk.linter.new"}
    end = dict(begin, ph="E", ts=1)
    check_trace([begin, end], trace_rows)
    for events in ([begin], [end], [begin, dict(end, tid=3)], [begin, end, begin, end]):
        try:
            check_trace(events, trace_rows)
        except ValueError:
            continue
        missed.append(f"unmatched trace total or event: {events}")
    # A checked library may have no points. The measured workload still has a complete SDK/provider capture.
    rows = []
    for lib, point in (("ryo", "sdk.linter.new"), ("ryo", "sdk.linter.lint"), ("ryo_python", "python.walk.finished")):
        for tool in sorted(TWIN_TOOLS):
            rows.append("\t".join(["METER", point, lib, tool, *(key + "=1" for key in KEYS[tool])]))
    fixture = {"ryo": {"sdk.linter.new": {"calls": 1}, "sdk.linter.lint": {"calls": 1}},
               "ryo_python": {"python.walk.finished": {"calls": 1}}}
    for index, row in enumerate(rows):
        if row.startswith("METER\tsdk.linter.lint\tryo\tcounts\t"):
            rows[index] += "\tfiles_scanned=17\tfiles_skipped=0"
    fixture["ryo"]["sdk.linter.lint"].update(files_scanned=17, files_skipped=0)
    twin = dict(full, target="image:vec_metered", expected_points=fixture)
    def measure_errors(records):
        errors = []
        check_outputs(twin, "\n".join(records), cells, "ryo_measure", errors)
        return errors
    if measure_errors(rows):
        missed.append("complete emitter rows while checking the point-free measure library")
    for name, records in (
        ("unexercised point", rows + [row.replace("sdk.linter.new", "sdk.linter.extra")
                                       for row in rows if "sdk.linter.new" in row]),
        ("wrong fixture calls", [row.replace("calls=1", "calls=2") for row in rows]),
        ("missing named counter", [r.replace("\tfiles_skipped=0", "") for r in rows]),
        ("changed named counter", [r.replace("files_scanned=17", "files_scanned=18") for r in rows]),
        ("unexpected named counter", [r.replace("files_skipped=0", "files_skipped=0\tunknown=0") for r in rows]),
        ("noninteger named counter", [r.replace("files_scanned=17", "files_scanned=text") for r in rows]),
        ("missing provider", [row for row in rows if "ryo_python" not in row]),
        ("false measure emitter", rows + [rows[0].replace("\tryo\t", "\tryo_measure\t")]),
        ("unsupported measured counter", [r.replace("cycles=1", "cycles=unsupported") for r in rows]),
    ):
        if not measure_errors(records):
            missed.append(name)
    del full["kinds"]["P13-instructions"]["ryo_table"]
    out = []
    check_outputs(full, None, cells, None, out)
    if out != ["MISSING P13 ryo_table"]:
        missed.append("a crate removed from one kind")
    base = {n: read(os.path.join(root, "domain/measure", n)) for n in ("sheet.md", "api.txt", "brief.md", "tests.tsv", "moves.tsv")}
    out = []
    check_static("domain/measure", dict(base, **{"brief.md": base["brief.md"].replace(". PROFILE", ". PROFILES")}), out)
    if not any(" N56 " in l for l in out):
        missed.append("a brief without its PROFILE item (N56)")
    # TABLE FORM 30 Nov: the template filled with a sample names I3, I4; each fault below must print an N56 line
    sample = done_table.sample_brief()
    n56 = lambda brief: [l for l in (lambda o: (check_static("domain/table", dict(base, **{"brief.md": brief}), o), o)[1])([])
                         if " N56 " in l]
    # Fill the example output-only I4 block with the separate build and join required of an actual work order.
    verifier = done_table.parse(sample).blocks["I4"][1][0]
    sample = sample.replace(verifier, verifier + '\nbenchmark-collector build-profile --out /tmp/build-profile'
                            + '\npython3 "$C/benchmarks/verify.py" matrix /tmp/ryo_table-profile /tmp/build-profile ryo_table')
    if n56(sample):
        missed.append(f"the filled template prints N56: {n56(sample)}")
    table = done_table.parse(sample)
    collector = table.blocks["I3"][1][0]
    i3 = done_table.rows(table)["I3"][2]
    row = sample.splitlines()[done_table.rows(table)["I3"][1] - 1]
    for what, brief in {
        "a PROFILE ID that is no row of section 5 (N56)": sample.replace("DONE WHEN: I3, I4", "DONE WHEN: I3, I4, I99"),
        "a PROFILE ID whose row has no Passes when (N56)": sample.replace(row, row.replace(i3[3], "")),
        "a PROFILE ID whose row has no command (N56)": sample.replace(collector, ""),
        "PROFILE rows without `benchmark-collector profile` (N56)": sample.replace(
            collector, "`cargo bench -p pkg --bench performance`"),
        "PROFILE rows without the matrix join (N56)": sample.replace("DONE WHEN: I3, I4", "DONE WHEN: I3"),
        "a PROFILE DONE WHEN naming prose after an ID (N56)": sample.replace("DONE WHEN: I3, I4", "DONE WHEN: I3, the rest"),
        "PROFILE IDs with no section 5 table (N56)": sample.replace("### Builder checks", "### Builder").replace(
            "### Integrator checks", "### Integrator"),
    }.items():
        if not n56(brief):
            missed.append(what)
    eng = {"sheet.md": "IMPORTS: measure\n", "brief.md": "", "tests.tsv": "", "moves.tsv": "",
           "api.txt": "# FACTORIES\npub fn ryo_x::y::service::YService::new() -> Self  [new]\n"}
    out = []
    check_static("domain/x", eng, out)
    if not any(" N49 " in l for l in out):
        missed.append("a service `new` without the kit (N49)")
    eng["api.txt"] = "# USE CASES\npub struct ryo_lint::LintRound { pub reports: Vec<ryo_lint::LintReport> }  [new]\n"
    out = []
    check_static("domain/x", eng, out)
    if not any(" N58 " in l for l in out):
        missed.append("a `LintRound` line (N58)")
    # a wrapped IMPORTS line (sheet_lines.py): `measure` on its second line is read; without it, N57 fires
    eng["api.txt"] = ""
    for imports, want in (("IMPORTS: table,\n  lint\n", True), ("IMPORTS: table,\n  measure\n", False)):
        eng["sheet.md"] = imports
        out = []
        check_static("edges/cli", eng, out)
        if any("sheet's IMPORTS line does not name `measure`" in l for l in out) != want:
            missed.append("a wrapped IMPORTS line " + ("without `measure` (N57)" if want else "naming `measure` on its second line, read as absent (N57)"))
    return [f"plant not caught: {m}" for m in missed] + sheet_lines.plant()


def main():
    args = sys.argv[1:]
    if args and args[0] == "--plant":
        args[0] = "plant"
    if not args or args[0] not in ("static", "outputs", "plant"):
        args = ["static"] + args
    mode, rest = args[0], args[1:]
    if mode == "static":
        out = static(ROOT, rest)
    elif mode == "outputs":
        out = outputs(ROOT, rest)
    else:
        out = plant(ROOT)
    for line in out:
        print(line)
    return 1 if out else 0


if __name__ == "__main__":
    sys.exit(main())
