"""Translate work-order manifests and tests.tsv contract invocations into placement inputs."""
from collections import defaultdict
import re
import tomllib

from contract_folders import ACTIVE

LANGS = set("css go html json markdown python rust toml typescript".split())
NAMES = {f.split("/")[-1] for f in ACTIVE} | LANGS | {"cross_file"}
PATH = r"(?:\w+::)*\w+"
NAME = re.compile(r"(?<![\w-])(?:idiomatic-sh-ryo-([\w-]+)|ryo_(\w+)|("
                  + "|".join(sorted(NAMES)) + r"))(?![\w-])")
HEADER = re.compile(r"\[(?:target\.[^\]\n]+\.)?(dev-dependencies|dependencies|features)\]"
                    r"|\[\[?(?:lints|test|bench|bin|lib|package|workspace)\b|\bDev dependencies\b", re.I)


def canonical(name):
    return {"cross_file": "project", "ryo": "sdk", "ryo_cli": "cli"}.get(name, name)


def names(text):
    text = re.sub(r"\bidiomatic-sh-ryo(?![-\w])", "cli", text)
    return {canonical(next(g for g in match.groups() if g)) for match in NAME.finditer(text)}


def manifest(brief, folder):
    """Read item 1 including wrapped prose, grouped packages and references to the brief's dependency table."""
    m = re.search(r"(?m)^1\. CREATE THE CRATES?\b", brief)
    if not m:
        raise ValueError("missing item 1 manifest")
    end = re.search(r"(?m)^\s*```text\s*\n\s*(?!\s*\[)\S+/$|^2\. |^\s*(?:Source tree|The (?:src )?tree)", brief[m.end():])
    body = brief[m.end():m.end()+end.start()] if end else brief[m.end():]
    line = brief.count("\n", 0, m.end()) + 1
    blocks = []
    if folder == "benchmarks" and "Manifests:" in body:
        for entry in re.finditer(r"(?ms)^   - ([^\n]*Cargo\.toml[^\n]*(?:\n(?!   - |\s*$)[^\n]+)*)", body):
            blocks.append((line + body.count("\n", 0, entry.start()), entry[1].split("Cargo.toml", 1)[1], "dependencies"))
    headers = list(HEADER.finditer(body))
    for i, marker in enumerate(headers):
        kind = marker[1] or ("dev-dependencies" if marker[0].lower().startswith("dev ") else "")
        if kind:
            tail = body[marker.end():headers[i+1].start() if i+1 < len(headers) else None]
            blocks.append((line + body.count("\n", 0, marker.start()), tail, kind.lower()))
    for more in re.finditer(r"(?im)^\s*(Dev-enable [^.]+)", body):
        blocks.append((line + body.count("\n", 0, more.start(1)), more[1], "dev-dependencies"))
    if re.search(r"(?:five Ryo crates|Ryo crates of section 1|section 1's Dev row)", body):
        for row in re.finditer(r"(?im)^[^\n]*?Ryo crates imported[^\n]*(?<=,)\n[^\n]+|^[^\n]*?Ryo crates imported[^\n]*|^\| (?:Language crates|Dev) \|[^\n]+", brief[:m.start()]):
            blocks.append((brief.count("\n", 0, row.start())+1, re.sub(r"(?is)^.*?Ryo crates imported", "Ryo crates imported", row[0]), "dependencies"))
    if not any(kind.endswith("dependencies") for _, _, kind in blocks):
        raise ValueError("missing dependency declaration")
    deps, features = set(), set()
    for n, text, kind in blocks:
        text = text.replace("`", "")
        # Parenthetical explanations and explicit exclusions are not dependency declarations.
        text = re.sub(r"\([^()]*\)", "; ", text)
        text = re.sub(r"(?is)\b(?:no (?!feature\b)|never |nothing else|python drops|drops features).*?(?=[.;|]|$)", "", text)
        text = re.split(r"\.\s+(?=[A-Z])", text, maxsplit=1)[0]
        text = re.sub(r"\bryo_\w+ goes\b", "", text)
        text = re.sub(r"idiomatic-sh-ryo-\{([^}]+)\}", lambda m: m[1], text)
        text = text.replace("nine languages", ", ".join(sorted(LANGS)))
        text = re.sub(r'([\w-]+)\s*=\s*\{([^{}]*?package\s*=\s*"([^"]+)"[^{}]*)\}',
                      lambda m: m[3] + " = {" + m[2] + "}", text)
        if kind != "features":
            deps.update(names(text))
        for match in re.finditer(r"([\w-]+)\??/([\w-]+)\b", text):
            if match[2] != "fixtures" and kind != "features":
                continue
            for dep in names(match[1]) | ({"sdk"} if match[1] == "ryo" else set()):
                features.add((n, dep, match[2]))
        if kind == "features":
            continue
        for table in re.finditer(r"([\w-]+)\s*=\s*\{([^{}]*)\}", text):
            enabled = re.search(r"\bfeatures\s*=\s*\[([^\]]*)\]", table[2])
            if enabled:
                for dep in names(table[1]):
                    for feature in re.findall(r"""["']([\w-]+)["']""", enabled[1]):
                        features.add((n, dep, feature))
        # A suffix can apply to an entire comma/and list ("screen, table ... with features").
        for clause in re.split(r";|\bthe crate itself\b|\bthis crate\b", text):
            for match in re.finditer(r"\benable\s+fixtures\s+on\s+(.+)", clause, re.I | re.S):
                features.update((n, d, "fixtures") for d in names(match[1]))
            for match in re.finditer(r"(?:\bwith\s+(?:features?\s*(?:=\s*)?)?\[?[\"']?fixtures\b"
                                     r"|['’]s fixture\b|\bfeatures\s*=\s*\[[^\]]*[\"']fixtures[\"'])", clause, re.I):
                prefix = clause[:match.start()]
                # For a Cargo inline table only its own dependency owns the feature list.
                if "{" in prefix and prefix.rfind("{") > prefix.rfind("}"):
                    alias = re.search(r"([\w-]+)\s*=\s*\{([^{}]*)$", prefix)
                    package = re.search(r'package\s*=\s*"([^"]+)"', alias[2]) if alias else None
                    deps_here = names(package[1] if package else alias[1]) if alias else set()
                else:
                    group = re.search(r"([\w-]+(?:(?:\s*,\s*|\s+and\s+)-?[\w-]+)*)\s*$", prefix)
                    deps_here = names(group[1].replace(", -", ", ").replace("and -", "and ")) if group else set()
                features.update((n, d, "fixtures") for d in deps_here)
    return deps, features


def live_lines(text):
    for n, raw in enumerate(text.splitlines(), 1):
        if raw.startswith("# NO LONGER PUBLIC"):
            break
        if "  -- " not in raw or "  -- SURFACE private" in raw:
            yield n, re.split(r"  -- |  \[", raw, maxsplit=1)[0].strip(), raw


def ledger(root):
    """Yield contract obligations in test rows that have no generated Rust body."""
    cases, rows = {}, {}
    for folder in ACTIVE:
        directory = root / folder
        rows[folder] = (directory / "tests.tsv").read_text().splitlines()
        for _, line, _ in live_lines((directory / "api.txt").read_text()):
            decl = re.match(rf"pub (?:unsafe |const |async )*fn ({PATH})", line)
            if decl and "::contract::" in decl[1]:
                cases[decl[1]] = folder

    short = defaultdict(list)
    for case in cases:
        short[case.rsplit("::",1)[-1]].append(case)
    for folder, lines in rows.items():
        for n, line in enumerate(lines, 1):
            cols = line.split("\t")
            if len(cols) < 6 or cols[4] in {"dropped", "left-behind"}:
                continue
            detail = cols[2] + " " + cols[5]
            receiver = folder
            if folder == "languages":
                dest = re.search(r"idiomatic-sh-ryo-(\w+)/", cols[3])
                receiver = "ryo_" + dest[1] if dest else folder
            called = set(re.findall(r"\b(?:ryo(?:_\w+)?::)(?:\w+::)*contract::\w+", detail))
            for name in set(re.findall(r"\b(\w+)\s*\(", detail)) | set(re.findall(r"`(\w+_contract)`", detail)):
                if (name.endswith(("_contract", "_cases")) or name.startswith("contract_")) and len(short[name]) == 1:
                    called.add(short[name][0])
            shorthand = re.findall(r"\b(\w+) fixtures::contract::(\w+)", detail)
            for provider, name in shorthand:
                called.update(c for c in short[name] if cases[c].endswith("/"+provider)
                              and "::"+provider+"::" in c)
            for case in cases:
                lib, _, leaf = case.partition("::")
                leaf = leaf.rsplit("::", 1)[-1]
                if len(short[leaf]) == 1 and re.search(r"\b" + lib + "::" + leaf + r"\b", detail):
                    called.add(case)
                # An explicitly attributed contract file is also a suite invocation.
                module = case.rsplit("::", 1)[0].replace("::", "/")
                if module.endswith("/fixtures/contract") and re.search(
                        r"\b" + re.escape(module).replace("/", "/(?:src/)?", 1) + r"\.rs\b", detail):
                    called.add(case)
            for case in sorted(called):
                provider = canonical(case.split("::")[0].removeprefix("ryo_"))
                if provider == folder.split("/")[-1]:
                    continue
                if cases.get(case) != folder or (folder == "languages" and case.split("::")[0] != receiver):
                    yield folder, n, case, receiver


def test_features(assets, manifests):
    """Qualified test-only features from Tastemaker placements and Cargo aliases of those features."""
    declared = set()
    for path in (assets / "tastemaker.toml", assets / "crates/ryo/tastemaker.toml"):
        for rule in tomllib.loads(path.read_text()).get("rules", []):
            if rule["rule"].split("@")[0] == "idiomatic.arch/test-only-features":
                declared.update(rule["params"]["features"])
    aliases = {}
    for data in manifests:
        package = data.get("package", {}).get("name")
        if not package:
            continue
        declared.add(package + "/fixtures")
        bindings = {}
        for table in (data, *data.get("target", {}).values()):
            for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                for binding, dependency in table.get(section, {}).items():
                    identity = dependency.get("package", binding) if isinstance(dependency, dict) else binding
                    bindings[binding] = identity
        for feature, enables in data.get("features", {}).items():
            if re.fullmatch(r"(?:test(?:ing)?(?:[-_].+)?|fixtures?(?:[-_].+)?)", feature):
                declared.add(f"{package}/{feature}")
            targets = set()
            for item in enables:
                binding, sep, target = item.partition("/")
                if sep:
                    name = binding.removesuffix("?")
                    targets.add(f"{bindings.get(name, name)}/{target}")
                elif not item.startswith("dep:"):
                    targets.add(f"{package}/{item}")
            aliases[f"{package}/{feature}"] = targets
    while True:
        more = {name for name, enables in aliases.items() if enables & declared} - declared
        if not more:
            return declared
        declared.update(more)
