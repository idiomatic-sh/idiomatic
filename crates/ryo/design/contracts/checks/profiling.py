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
included) run `benchmark-collector profile` and `profiling.py outputs`. A DONE WHEN holding commands is read in the old
form, each command with its expected result, so briefs not yet converted stay green."""
import json, os, re, sys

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
PROFILE_COMMANDS = ["benchmark-collector profile", "profiling.py outputs"]  # what the PROFILE checks must run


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
        if not any(c in x for x in run):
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
            if label_text(body, lab) is None:
                say("N56", f"PROFILE item has no `{lab}` line")
        if CHECK_IDS.match(label_text(body, "DONE WHEN:") or ""):
            check_ids(body, brief, say)
        else:
            cmds = done_when(body)
            if not cmds:
                say("N56", "PROFILE item's DONE WHEN has no command")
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
    if engine:
        for section, line in items:
            m = re.match(r"^pub fn \S+?::(\w+(?:Service|Impl))::new\(", line)
            if section == "FACTORIES" and m:
                exempt_by_scope = m.group(1) in (label_text(body or [], "NOT MEASURED AT A POINT:") or "")  # settlement 3: named under NOT MEASURED AT A POINT (per element)
                envs_here = {e.group(1) for _, x in items for e in [re.match(r"^pub type \S*::(\w+Env)::Instruments:", x)] if e}
                if "dyn ryo_measure" in line or not ("ryo_measure::" in line or "E::Instruments" in line or any(e in line for e in envs_here)) and not exempt_by_scope:
                    say("N49", f"constructor does not take the kit: {line[:120]}")
        envs = {m.group(1) for _, l in items for m in [re.match(r"^pub trait \S*::(\w+Env)\b", l)] if m}
        for env in sorted(envs):
            if not any(re.match(rf"^pub type \S*::{env}::Instruments:.*ryo_measure::", l) for _, l in items):
                say("N49", f"`{env}` has no `Instruments` slot bounded by the kit")
        if has_points:
            whole = [re.split(r"  \[", l, maxsplit=1)[0] for l in api.split("\n") if not l.startswith("#")]
            if not any(re.match(r"^pub enum ryo_\w+::(\w+::)*\w+Point\b(?!::)", l) for l in whole):
                say("N50", "no `<Crate>Point` enum on the listing (public, or under NO LONGER PUBLIC as `-- SURFACE private`)")
            if not any(re.match(r"^impl core::convert::From<\S+Point> for ryo_measure::instruments::types::PointName", l) for l in whole):
                say("N50", "no `impl From<<Crate>Point> for ryo_measure::instruments::types::PointName` on the listing")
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
        if not any(x.startswith("pub trait ryo_measure::instruments::interface::Instruments:") for _, x in items):
            say("one-off", "measure lists no `Instruments` trait")
        service = "ryo_measure::instruments::service::InstrumentsService"
        declarations = {line for _, line in items}
        for required in (f"pub struct {service}", f"pub use {service} as InstrumentsOff",
                         f"pub use ryo_measure::instruments::service::InstrumentsOff = {service}"):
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
           "bm": ["benchmark", "benchmark_contracts", "profile_tools"]}
PER_CRATE = ["P1", "P2", "P6", "P12", "P13", "P14", "P15", "P16", "P17", "P18", "P19", "P20", "P21", "P22", "P26", "P27",
             "P28", "P29", "P30", "P39", "P40"]
NO_IO = {"ryo_table", "ryo_tree", "ryo_symbols", "ryo_relations", "ryo_operators", "ryo_ryoql", "ryo_plan", "ryo_programs",
         "ryo_screen", "ryo_execute", "ryo_cross_file", "ryo_measure"}
KEYS = {"clock": ["calls", "cpu_ns", "self_cpu_ns", "wall_ns", "off_cpu_ns", "p50_ns", "p90_ns", "p99_ns", "max_ns"],
        "allocations": ["allocs", "alloc_bytes"], "counts": ["calls", "rows_in", "rows_out"]}
TOOLS = ["clock", "allocations", "counts", "trace", "instructions", "samples", "heap", "hardware", "run_counters"]


def matrix(root):
    """{(measure, lib): cell} from profiling.md section 3."""
    cells, head = {}, None
    for l in read(os.path.join(root, "profiling.md")).split("\n"):
        if l.startswith("| Id | tab |"):
            head = [c.strip() for c in l.strip("|").split("|")]
            continue
        if head and l.startswith("| P"):
            row = [c.strip() for c in l.strip("|").split("|")]
            if len(row) != len(head):
                continue
            for col, cell in zip(head[1:], row[1:]):
                for k, lib in enumerate(COLUMNS.get(col, [])):
                    part = cell.split("/")[1 if col == "L9" and k >= 3 and "/" in cell else 0]
                    cells[(row[0], lib)] = part
        elif head and not l.startswith("|"):
            if cells:
                break
    return cells


def check_outputs(data, meter, cells, only, out):
    kinds = data.get("kinds", {})
    libs = [only] if only else sorted({lib for _, lib in cells} | {"ryo_measure"})
    for p in PER_CRATE:
        kind = next((k for k in kinds if k.split("-")[0] == p), None)
        for lib in libs:
            if cells.get((p, lib), "").startswith("n"):
                continue
            entry = (kinds.get(kind) or {}).get(lib) if kind else None
            value = entry.get("value") if isinstance(entry, dict) else None
            if p == "P17" and value == "unsupported":
                continue
            if not isinstance(value, (int, float)):
                out.append(f"MISSING {p} {lib}")
            elif p in ("P29", "P30") and lib in NO_IO and value != 0:
                out.append(f"NONZERO {p} {lib}")
    if meter is None:
        return
    rows = [r.split("\t") for r in meter.split("\n") if r.startswith("METER\t")]
    for lib in libs:
        mine = [r for r in rows if len(r) > 3 and r[2] == lib]
        if not mine:
            continue
        for tool in TOOLS:
            if not any(r[3] == tool for r in mine):
                out.append(f"MISSING METER {lib} {tool}")
        for r in mine:
            have = {kv.split("=", 1)[0] for kv in r[4:]}
            for key in KEYS.get(r[3], []):
                if key not in have:
                    out.append(f"MISSING KEY {r[1]} {r[3]} {key}")


def outputs(root, args):
    if not args:
        print("usage: profiling.py outputs DIR [--crate LIB]", file=sys.stderr)
        sys.exit(2)
    d = args[0]
    only = args[args.index("--crate") + 1] if "--crate" in args else None
    try:
        data = json.loads(read(os.path.join(d, "by-crate.json")))
    except (OSError, ValueError) as e:
        print(f"{d}/by-crate.json: {e}", file=sys.stderr)
        sys.exit(2)
    meter_path = os.path.join(d, "meter.txt")
    meter = read(meter_path) if os.path.exists(meter_path) else None
    out = []
    check_outputs(data, meter, matrix(root), only, out)
    return out


# ---------------------------------------------------------------- plant
def plant(root):
    missed = []
    cells = matrix(root)
    full = {"kinds": {f"{p}-x": {lib: {"value": 0} for _, lib in cells} | {"ryo_measure": {"value": 0}} for p in PER_CRATE}}
    out = []
    check_outputs(full, None, cells, None, out)
    if out:
        missed.append(f"a complete by-crate.json prints {len(out)} lines")
    del full["kinds"]["P13-x"]["ryo_table"]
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
    with open(os.path.join(root, "templates", "brief.md")) as fh:
        sample = done_table.sample_brief(fh.read())
    n56 = lambda brief: [l for l in (lambda o: (check_static("domain/table", dict(base, **{"brief.md": brief}), o), o)[1])([])
                         if " N56 " in l]
    if n56(sample):
        missed.append(f"the filled template prints N56: {n56(sample)}")
    collector = "`benchmark-collector profile crate:ryo_table --by-crate --observers all --out /tmp/ryo_table-profile`"
    for what, brief in {
        "a PROFILE ID that is no row of section 5 (N56)": sample.replace("DONE WHEN: I3, I4", "DONE WHEN: I3, I4, I9"),
        "a PROFILE ID whose row has no Passes when (N56)": sample.replace(
            "| exits 0 and writes by-crate.json |", "|  |"),
        "a PROFILE ID whose row has no command (N56)": sample.replace(collector, ""),
        "PROFILE rows without `benchmark-collector profile` (N56)": sample.replace(
            collector, "`cargo bench -p pkg --bench performance`"),
        "PROFILE rows without `profiling.py outputs` (N56)": sample.replace("DONE WHEN: I3, I4", "DONE WHEN: I3"),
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
