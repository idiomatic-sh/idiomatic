"""Read rustc's resolved generic obligations and concrete test-call substitutions for the H3(d) evidence."""
from collections import defaultdict
import json
import re
import subprocess


def owners(output):
    """Rustc delimits HIR owners and typed bodies with unindented DefId headings."""
    groups = re.split(r"(?m)^DefId\(\d+:\d+ ~ ([^\n]+?)\)(?: => OwnerNodes \{|:)$", output)
    for head, body in zip(groups[1::2], groups[2::2]):
        yield canonical(head), body


def canonical(path):
    return re.sub(r"(?<=\w)\[[a-f0-9]+\]", "", path)


def formals(hir):
    params, trait_bounds, traits = {}, defaultdict(set), set()
    for item, body in owners(hir):
        header = body.partition("\n    parents:")[0]
        if re.search(r"^ +kind: Trait\(", header, re.M):
            traits.add(item)
        params[item] = re.findall(r"GenericParam \{\s*hir_id: [^\n]+\s*def_id: DefId\(\d+:\d+ ~ ([^\n]+?)\),", header)
        for predicate in header.split("WhereBoundPredicate {")[1:]:
            subject, _, bounds = predicate.partition("bounds: [")
            name = re.search(r"res: Def\(\s*TyParam,\s*DefId\(\d+:\d+ ~ (.*?)\)", subject)
            if name:
                bounds = re.split(r"\n( +)\],\n\1\}", bounds, maxsplit=1)[0]
                for trait in re.findall(r"trait_ref: TraitRef \{\s*path: Path \{\s*span: [^\n]+\s*"
                                        r"res: Def\(\s*Trait,\s*DefId\(\d+:\d+ ~ (.*?)\)", bounds):
                    trait_bounds[canonical(name[1])].add(canonical(trait))
    return {k: [canonical(p) for p in v] for k, v in params.items()}, trait_bounds, traits


def typed_calls(output, signatures, bounds, traits):
    for _, body in owners(output):
        expressions = body.partition("    exprs: [")[2].partition("\n    ],")[0].split("        Expr {")[1:]
        types = []
        for expr in expressions:
            ty = re.search(r"\n            ty: ([^\n]+),", expr)
            types.append(ty[1] if ty else "")
            span = re.search(r"\n            span: (.+?):(\d+):\d+: ", expr)
            if not span:
                continue
            site = f"{span[1]}:{span[2]}"
            if "kind: PointerCoercion {" in expr and "cast: Unsize," in expr:
                src = re.search(r"source: e(\d+)", expr)
                trait = re.search(r"\bdyn ([\w:]+)", types[-1])
                if src and trait:
                    yield site, trait[1], types[int(src[1])]
            if "kind: Call {" not in expr:
                continue
            call = re.search(r"kind: Call \{\s*ty: FnDef\(\s*DefId\(\d+:\d+ ~ (.+?)\),\s*\[(.*?)\]", expr, re.S)
            if not call:
                continue
            callee = canonical(call[1])
            parent = callee.rpartition("::")[0]
            args = re.findall(r"(?m)^ {24}(\S[^\n]*),$", call[2])
            inherited = signatures.get(parent, [])
            parameters = (["Self"] if parent in traits else []) + inherited + signatures.get(callee, [])
            for arg, parameter in zip(args, parameters):
                for trait in ({parent} if parameter == "Self" else bounds.get(parameter, ())):
                    yield site, trait, arg


def unit_ranges(member, work):
    """Return line ranges of inline and file-backed unit test modules."""
    ranges = defaultdict(list)
    for path in (member / "src").rglob("*.rs"):
        name = path.relative_to(work).as_posix()
        if path.name.endswith("_test.rs") or path.name == "tests.rs" or "tests" in path.relative_to(member).parts:
            ranges[name].append((1, float("inf")))
            continue
        src = path.read_bytes()
        if b"test" not in src or b"#" not in src:
            continue
        ast = json.loads(subprocess.check_output(["rust-analyzer", "parse", "--json"], input=src))
        nodes = [ast]
        while nodes:
            node = nodes.pop()
            children = node.get("children", [])
            for child in children:
                if child["kind"] != "ATTR":
                    continue
                attr = src[child["start"][0]:child["end"][0]]
                if re.fullmatch(rb"#\s*\[\s*(?:test|cfg\(\s*test\s*\))\s*\]", attr):
                    ranges[name].append((node["start"][1]+1, node["end"][1]+1))
            nodes.extend(child for child in children if child["type"] == "Node")
    return ranges


def has_library(cargo, data):
    return "lib" in data or (cargo.parent / "src/lib.rs").is_file()


def test_bindings(work, copy, manifests, env, target, add):
    libs = {data.get("lib", {}).get("name", data["package"]["name"].replace("-", "_")): cargo.parent.relative_to(work)
            for cargo, data in manifests}
    params, bounds, traits = {}, {}, set()
    def dump(cargo, data, selector, mode):
        return subprocess.run(["cargo", "rustc", "-p", data["package"]["name"], *selector, "--all-features",
                               "--offline", "--target-dir", target, "--", "-Zunpretty=" + mode],
                              cwd=copy / cargo.parent.relative_to(work), env=env, capture_output=True, text=True)

    for cargo, data in manifests:
        if not has_library(cargo, data):
            continue
        result = dump(cargo, data, ["--lib"], "hir-tree")
        if result.returncode:
            raise RuntimeError(result.stderr)
        p, b, t = formals(result.stdout)
        params.update(p)
        bounds.update(b)
        traits.update(t)
    for cargo, data in manifests:
        directory = cargo.parent.relative_to(work)
        member = cargo.parent
        named = {row["name"]: member / row.get("path", f"tests/{row['name']}.rs")
                 for row in data.get("test", [])}
        if data["package"].get("autotests", True):
            named.update({p.stem: p for p in (member / "tests").glob("*.rs")})
            named.update({p.parent.name: p for p in (member / "tests").glob("*/main.rs")})
        targets = [(path, ["--test", name], None) for name, path in named.items()]
        intervals = unit_ranges(member, work)
        if intervals and has_library(cargo, data):
            targets.append((member / data.get("lib", {}).get("path", "src/lib.rs"), ["--lib", "--profile", "test"], intervals))
        for test, selector, intervals in targets:
            hir = dump(cargo, data, selector, "hir-tree")
            typed = dump(cargo, data, selector, "thir-flat")
            if hir.returncode or typed.returncode:
                diagnostic = next((l for l in (hir.stderr + typed.stderr).splitlines() if l.startswith("error")), "")
                add(directory, {"untyped-test": diagnostic or "compiler could not type this target"},
                    f"{test.relative_to(work)}:1")
                continue
            p, b, t = formals(hir.stdout)
            for site, trait, arg in typed_calls(typed.stdout, params | p, bounds | b, traits | t):
                if intervals is not None:
                    path, line = site.rsplit(":", 1)
                    if not any(start <= int(line) <= end for start, end in intervals.get(path, [])):
                        continue
                provider = libs.get(trait.split("::")[0])
                nominal = re.match(r"(?:&(?:'\{erased\}|'\w+)?\s*(?:mut )?)*([\w]+)::", arg)
                if provider is None or provider == directory or not nominal or nominal[1] not in libs:
                    continue
                add(directory, {"double-owner": str(libs[nominal[1]]), "test-owner": str(directory),
                                "double": f"{arg} implementing {trait}"}, site)
