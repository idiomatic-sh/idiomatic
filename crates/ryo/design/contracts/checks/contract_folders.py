"""Contract catalog and the domain packages’ approved filesystem inventories."""
from pathlib import Path
import re


FOLDERS = ["domain/table", "domain/tree", "domain/symbols", "domain/relations", "domain/operators", "domain/ryoql",
           "domain/plan", "domain/programs", "application/screen", "application/execute", "application/project",
           "outbound/language", "outbound/store", "outbound/cache", "outbound/corpus", "outbound/scheduler",
           "inbound/lint", "inbound/validate", "inbound/describe", "edges/sdk", "edges/cli", "languages", "benchmarks",
           "domain/measure", "outbound/profile"]
ACTIVE = tuple(folder for folder in FOLDERS if folder not in {"inbound/describe", "domain/measure"})
UNIFIED = ("engine",)


BRANCH = re.compile(r"^((?:│   |    )*)[├└]── ([^#]+?)(?:\s+#.*)?$")


def domain_tree(spec: Path) -> tuple[set[str], set[str]]:
    subject = spec.parent.name
    document = spec.read_text()
    tree = re.match(r"\A# [^\n]+\n\n## [^\n]+ crate directory structure\n(?:(?!\n## ).)*?\n```text\n(.+?)\n```", document, re.DOTALL)
    if tree is None:
        raise ValueError(f"{spec}: first section must contain the complete domain package tree")
    source = tree[1].splitlines()
    if source[0] != "idiomatic-sh-ryo-" + subject + "/":
        raise ValueError(f"{spec}: first tree has a different package root")
    files, directories = set(), set()
    parents: list[str] = []
    for line in source[1:]:
        match = BRANCH.fullmatch(line)
        if match is None:
            raise ValueError(f"{spec}: malformed tree line {line!r}")
        depth, name = len(match[1]) // 4, match[2].strip()
        if depth > len(parents) or "/" in name.rstrip("/") or name.rstrip("/") in ("", ".", ".."):
            raise ValueError(f"{spec}: invalid name or indentation on {line!r}")
        parents = parents[:depth]
        path = "/".join([*parents, name.rstrip("/")])
        if path in files or path in directories:
            raise ValueError(f"{spec}: repeated path {path}")
        if name.endswith("/"):
            directories.add(path)
            parents.append(name[:-1])
        else:
            files.add(path)
    return files, directories
