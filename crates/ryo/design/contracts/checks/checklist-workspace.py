"""Place and run the build-139 self-containment and public surface checks on the work-order workspace."""
from collections import Counter, defaultdict
import argparse
from source_checkout import REPO
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib

from checklist_inputs import ledger, manifest as brief_manifest, test_features
from checklist_symbols import symbol_facts
from contract_folders import ACTIVE
from sheet_lines import line_value

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "tm-assets"
LANGS = "css go html json markdown python rust toml typescript".split()


def package(short):
    return {"project": "idiomatic-sh-ryo-cross_file", "cli": "idiomatic-sh-ryo"}.get(short, "idiomatic-sh-ryo-" + short)


BENCHMARKS = {"idiomatic-sh-profile-tools", "idiomatic-sh-benchmark", "ryo-lint-images",
              "idiomatic-sh-benchmark-contracts"}


BENCHMARK_TARGETS = {"idiomatic-sh-ryo-python-ruff-benchmark", "idiomatic-sh-ryo-rust-clippy-benchmark",
                     "idiomatic-sh-ryo-typescript-oxlint-benchmark", "tm-project-session"}


def manifest_files(work):
    """Skip source fixtures that deliberately contain invalid manifests."""
    for path in sorted(work.rglob("Cargo.toml")):
        parts = path.relative_to(work).parts[:-1]
        if not set(parts).intersection({"target", ".git", "tests", "fixtures", "work-order"}):
            yield path


def packages(work):
    inventory = {}
    for path in manifest_files(work):
        data = tomllib.loads(path.read_text())
        name = data.get("package", {}).get("name")
        if name:
            inventory[name] = path.parent
    for folder in ACTIVE:
        members = LANGS if folder == "languages" else [folder.split("/")[-1]]
        imports = line_value((ROOT / folder / "sheet.md").read_text(), "IMPORTS").split("(")[0]
        names = {name.strip() for name in imports.split(",")} - {"none"}
        if "languages" in names:
            names = names.difference({"languages"}).union(LANGS)
        identities = [package(m) for m in members]
        if folder == "benchmarks":
            identities = ["benchmark-consumer"] if "benchmark-consumer" in inventory else sorted(BENCHMARKS | BENCHMARK_TARGETS)
        for name in identities:
            if name not in inventory:
                raise ValueError(f"missing workspace member {name}")
            path = inventory[name]
            yield folder, path, sorted(package(name) for name in names)


def place(work, generated=True):
    policy = work / "checklist-policy-d8"
    policy.mkdir(exist_ok=True)
    (policy / "package.toml").write_text('name = "idiomatic.ryo"\ndescription = "Build checklist."\n')
    rules = ASSETS / "crates/ryo/tastemaker/rules"
    updated = {"foreign-fixtures", "contract-fixture-surface", "contract-runner", "contract-case-functions"}
    for name in ("required-imports", "foreign-fixtures", "contract-fixture-surface",
                 "minimal-surface", "local-test-doubles", "contract-runner", "contract-case-functions"):
        version = "0.2.0" if name in updated else "0.1.0"
        if name == "foreign-fixtures":
            version = "0.3.0"
        shutil.copytree(rules / name / version, policy / "rules" / name / version, dirs_exist_ok=True)
    arch = work / "checklist-arch"
    arch.mkdir(exist_ok=True)
    (arch / "package.toml").write_text('name = "idiomatic.arch"\ndescription = "Cargo package identities."\n')
    name = "internal-package-allowlist"
    shutil.copytree(ASSETS / "tastemaker/rules" / name / "0.3.0", arch / "rules" / name / "0.3.0", dirs_exist_ok=True)
    pin = tomllib.loads((REPO / "crates/ryo/tastemaker.toml").read_text())["tastemaker"]
    text = [f'tastemaker = "{pin}"', 'workspace = { name = "checklist", dependencies = ['
            '{package="idiomatic.ryo",path="checklist-policy-d8"},{package="idiomatic.arch",path="checklist-arch"}] }']

    def select(rule, paths, params):
        text.extend(("[[rules]]", f'rule = "{rule}"', "include = " + json.dumps(paths)))
        for key, value in params.items():
            text.append("params." + key + " = " + value)

    citations = {}
    members = list(packages(work))
    internal = sorted(package(name) for name in set(LANGS) | {f.split("/")[-1] for f in ACTIVE}
                      if name not in {"languages", "benchmarks"})
    actual = list(manifest_files(work))
    configs = [p for p in actual if "workspace" in tomllib.loads(p.read_text())]
    for folder, path, imports in members:
        cargo = path / "Cargo.toml"
        own = tomllib.loads(cargo.read_text())["package"]["name"]
        manifest = [cargo.relative_to(work).as_posix()]
        if generated:
            brief = path / "work-order" / "Cargo.toml"
            brief.parent.mkdir(exist_ok=True)
            deps, features = brief_manifest((ROOT / folder / "brief.md").read_text(), folder)
            enabled = defaultdict(set)
            for _, dep, feature in features:
                enabled[package(dep)].add(feature)
            (brief.parent / "lib.rs").touch()
            lines = ["[workspace]", "[lib]", 'path = "lib.rs"', "[package]",
                     f'name = "{own}"', 'version = "0.0.0"', "[dependencies]"]
            for dep in sorted(({package(d) for d in deps} | set(enabled)) - {own}):
                fixture = ", features = " + json.dumps(sorted(enabled[dep])) if dep in enabled else ""
                lines.append(f'{dep} = {{ version = "0.0.0"{fixture} }}')
            brief.write_text("\n".join(lines) + "\n")
            brief_lines = (ROOT / folder / "brief.md").read_text().splitlines()
            start = next(n for n, line in enumerate(brief_lines, 1) if line.startswith("1. CREATE THE CRATE"))
            identifier = str(brief.relative_to(work))
            citations[identifier, 1] = f"{folder}/brief.md:{start}"
            for line_no, dep, _ in features:
                for n, line in enumerate(lines, 1):
                    if line.startswith(package(dep) + " = "):
                        citations[identifier, n] = f"{folder}/brief.md:{line_no}"
            manifest.append(brief.relative_to(work).as_posix())
            configs.append(brief)
        configs.append(cargo)
        select("idiomatic.arch/internal-package-allowlist", manifest, {
            "internal-packages": json.dumps(internal), "allowed-packages": json.dumps(imports), "dev-packages": "[]"})
        if imports and (generated or folder != "benchmarks"):
            required = ", ".join('{package=' + json.dumps(pkg) + '}' for pkg in imports)
            select("idiomatic.ryo/required-imports", manifest, {"required": "[" + required + "]", "group": "[]"})
    benchmark_paths = [p for p in actual if tomllib.loads(p.read_text()).get("package", {}).get("name") in BENCHMARKS | BENCHMARK_TARGETS]
    benchmark_imports = next(imports for folder, _, imports in members if folder == "benchmarks")
    if not generated:
        group = [str(path.relative_to(work)) for path in benchmark_paths]
        if not group:
            raise ValueError("missing benchmark manifests")
        required = ", ".join('{package=' + json.dumps(pkg) + '}' for pkg in benchmark_imports)
        select("idiomatic.ryo/required-imports", [group[0]], {"required": "[" + required + "]", "group": json.dumps(group)})
    for path in benchmark_paths:
        if not generated:
            continue
        select("idiomatic.arch/internal-package-allowlist", [path.relative_to(work).as_posix()], {
            "internal-packages": json.dumps(internal), "allowed-packages": json.dumps(benchmark_imports), "dev-packages": "[]"})
    configs.extend(actual if generated else benchmark_paths)
    designated = test_features(ASSETS, [tomllib.loads(p.read_text()) for p in actual])
    for path in sorted(set(configs)):
        features = sorted(designated)
        select("idiomatic.ryo/foreign-fixtures", [path.relative_to(work).as_posix()], {"features": json.dumps(features)})
    select("idiomatic.ryo/contract-fixture-surface", ["**/src/**/*.rs"], {})
    non_edge_layers = {"domain", "application", "inbound", "outbound", "languages"}
    local_tests = [
        (path.relative_to(work) / "checklist-evidence.toml").as_posix()
        for folder, path, _ in members if folder.split("/", 1)[0] in non_edge_layers
    ]
    select("idiomatic.ryo/local-test-doubles", local_tests, {})
    for name in ("minimal-surface", "contract-runner", "contract-case-functions"):
        select("idiomatic.ryo/" + name, ["**/checklist-evidence.toml"], {})
    (work / "tastemaker.toml").write_text("\n".join(text) + "\n")
    return citations


def generate(work):
    lock = work.parent / "Cargo.lock"
    lock.write_bytes(subprocess.check_output(["git", "-C", REPO,
                                              "show", "2a207464c:crates/ryo/Cargo.lock"]))
    subprocess.run([sys.executable, "-B", ROOT / "checks/stub-workspace.py", ROOT, work], check=True,
                   env={**os.environ, "STUB_LOCK": str(lock)})
    subprocess.run([sys.executable, "-B", ROOT / "benchmarks/probe-workspace.py", work], check=True)


def evidence(work, symbols, generated=True):
    facts = defaultdict(dict)
    def add(member, row, location=None):
        facts[member][tuple(row.items()), location] = None

    by_folder = defaultdict(list)
    for folder, path, _ in packages(work):
        by_folder[folder].append(path.relative_to(work))
    for folder, n, case, receiver in (ledger(ROOT) if generated else ()):
        for member in by_folder[folder]:
            if folder == "languages" and receiver.startswith("ryo_") and member.name != package(receiver[4:]):
                continue
            source = f"{folder}/tests.tsv:{n}"
            add(member, {"contract-run": case}, source)
    manifests = [(p, tomllib.loads(p.read_text())) for p in manifest_files(work)
                 if tomllib.loads(p.read_text()).get("package", {}).get("name") in
                 ({package(f.split("/")[-1]) for f in ACTIVE} | {package(n) for n in LANGS} | BENCHMARKS | BENCHMARK_TARGETS |
                  {"idiomatic-sh-ryo-probe", "benchmark-consumer"})]
    symbols(work, manifests, add)
    locations = {}
    for member, records in facts.items():
        lines = []
        file = member / "checklist-evidence.toml"
        for row, source in records:
            lines.append("[[fact]]")
            for key, value in row:
                lines.append(f"{key} = {json.dumps(value, ensure_ascii=False)}")
                if source:
                    locations[str(file), len(lines)] = source
        (work / file).write_text("\n".join(lines) + "\n")
    return locations


def tastemaker():
    """Build the workspace CLI that uses the Ryo revision pinned for these rules."""
    args = ["cargo", "build", "--locked", "--manifest-path", "crates/tastemaker/Cargo.toml",
            "--bin", "tm", "--message-format=json-render-diagnostics"]
    artifacts = subprocess.check_output(args, cwd=REPO, text=True)
    for line in artifacts.splitlines():
        artifact = json.loads(line)
        if artifact.get("executable") and artifact["target"]["name"] == "tm":
            return artifact["executable"]
    raise RuntimeError("cargo did not report the Tastemaker executable")


def run(work, symbols=symbol_facts, generated=True):
    if not any((p / ".git").exists() for p in (work, *work.parents)):
        subprocess.run(["git", "init", "--quiet", work], check=True)
    tm = tastemaker()
    citations = place(work, generated)
    try:
        locations = evidence(work, symbols, generated)
        paths = []
    except subprocess.CalledProcessError as error:
        print(f"Semantic checklist coverage unavailable: {error.cmd[0]} exited {error.returncode}", file=sys.stderr)
        locations = {}
        paths = [str(p.relative_to(work)) for p in work.rglob("Cargo.toml")]
        paths.extend(str(p.relative_to(work)) for p in work.rglob("src") if p.is_dir())
    if (work / "tastemaker.lock").exists():
        subprocess.run([tm, "update", "--quiet"], cwd=work, env={**os.environ, "CARGO_NET_OFFLINE": "true"}, check=True)
    check = subprocess.run([tm, "check", "--fix", "--format", "json", *paths], cwd=work, capture_output=True, text=True,
                           env={**os.environ, "CARGO_NET_OFFLINE": "true"})
    if check.returncode not in (0, 1) or not check.stdout:
        raise RuntimeError(check.stderr or check.stdout)
    data = json.loads(check.stdout)
    if "findings" not in data:
        raise RuntimeError(check.stdout)
    counts = Counter()
    members = {p.parent.relative_to(work): tomllib.loads(p.read_text())["package"]["name"]
               for p in manifest_files(work) if "package" in tomllib.loads(p.read_text())}
    for finding in data["findings"]:
        path, line = finding["path"], finding.get("line", 1)
        member = next((members[parent] for parent in Path(path).parents if parent in members), "workspace")
        counts[member] += 1
        source = locations.get((path, line), f"{path}:{line}")
        note = f" [{citations[path, line]}]" if (path, line) in citations else ""
        print(f"{source}: {finding['rule']} {finding['message']}{note}")
    print("Tastemaker findings by package: " + ", ".join(
        f"{name}={counts[name]}" for name in sorted(set(members.values()) | counts.keys())), file=sys.stderr)
    return 2 if paths else check.returncode


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--workspace", type=Path, help="an existing disposable generated workspace")
    parser.add_argument("--sources", type=Path, help="copy the assembled build's workspace and check its real Rust")
    args = parser.parse_args()
    if args.workspace:
        work = args.workspace.resolve(strict=True)
        if not (work / "idiomatic-sh-ryo-probe/src/lib.rs").is_file():
            parser.error("--workspace needs a disposable generated workspace, including its composition probe")
        sys.exit(run(work))
    with tempfile.TemporaryDirectory(prefix="fix4-tools-checklist-") as tmp:
        work = Path(tmp) / "stubs"
        if args.sources:
            shutil.copytree(args.sources.resolve(strict=True), work,
                            ignore=shutil.ignore_patterns(".git", "target", ".asymptote", ".tastemaker"))
            sys.exit(run(work, generated=False))
        generate(work)
        sys.exit(run(work))
