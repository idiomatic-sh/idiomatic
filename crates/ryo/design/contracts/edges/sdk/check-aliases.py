"""Compare SDK public re-exports and inherent Linter methods with the contract and rustdoc JSON."""
import json
import re
import sys
from functools import cache
from pathlib import Path

listing, docs = map(Path, sys.argv[1:])
public = listing.read_text().split("\n# USE CASES\n", 1)[1].split("\n# NO LONGER PUBLIC", 1)[0]
aliases = dict(re.findall(r"^pub use (ryo::\w+::\w+) = (\w+::\w+)$", public, re.M))


@cache
def document(crate):
    return json.loads((docs / f"{crate}.json").read_text())


def children(doc, module):
    for child in module["inner"]["module"]["items"]:
        item = doc["index"][str(child)]
        if item["visibility"] == "public":
            yield item


def public_name(item):
    return item["inner"].get("use", {}).get("name", item["name"])


def follow(doc, item):
    while "use" in item["inner"]:
        target = str(item["inner"]["use"]["id"])
        if target not in doc["index"]:
            return None, tuple(doc["paths"][target]["path"])
        item = doc["index"][target]
    return item, tuple(doc["paths"][str(item["id"])]["path"])


def lookup(path):
    crate, *parts = path.split("::")
    doc = document(crate)
    item = doc["index"][str(doc["root"])]
    for position, name in enumerate(parts):
        matches = [child for child in children(doc, item) if public_name(child) == name]
        if len(matches) != 1:
            raise ValueError(f"{path}: expected one public {name}, found {len(matches)}")
        item, canonical = follow(doc, matches[0])
        if item is None and position + 1 < len(parts):
            return lookup("::".join((*canonical, *parts[position + 1:])))
    return item, canonical


def resolve(path):
    return lookup(path)[1]


if len(aliases) != sum(line.startswith("pub use ") for line in public.splitlines()):
    sys.exit("Unrecognized alias in SDK contract")
errors = []
for path, target in aliases.items():
    if resolve(path) != resolve(target):
        errors.append(f"{path}: expected {target}, found {'::'.join(resolve(path))}")

doc = document("ryo")
for resource in {path.rsplit("::", 1)[0] for path in aliases}:
    module, _ = lookup(resource)
    for child in children(doc, module):
        name = public_name(child)
        if name is None or "use" not in child["inner"]:
            continue
        _, target = follow(doc, child)
        if target[0] != "ryo" and f"{resource}::{name}" not in aliases:
            errors.append(f"{resource}::{name}: unlisted re-export of {'::'.join(target)}")

item, _ = lookup("ryo::linter::Linter")
methods = set()
for impl_id in item["inner"]["struct"]["impls"]:
    impl = doc["index"][str(impl_id)]["inner"]["impl"]
    if impl["trait"] is None:
        for method_id in impl["items"]:
            method = doc["index"][str(method_id)]
            if method["visibility"] == "public" and "function" in method["inner"]:
                methods.add(method["name"])
expected = set(re.findall(r"^pub fn ryo::linter::Linter::(\w+)", public, re.M))
if methods != expected:
    errors.append(f"Linter methods: expected {sorted(expected)}, found {sorted(methods)}")
if errors:
    sys.exit("\n".join(errors))
