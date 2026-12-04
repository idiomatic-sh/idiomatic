"""Compare all SDK public paths, re-export targets and inherent methods with the contract and rustdoc JSON."""
import json
import re
import sys
from functools import cache
from pathlib import Path

listing, docs = map(Path, sys.argv[1:])
public = listing.read_text().split("\n# USE CASES\n", 1)[1].split("\n# NO LONGER PUBLIC", 1)[0]
aliases = dict(re.findall(r"^pub use (ryo(?:::\w+)+) = (\w+::\w+)$", public, re.M))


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
# Walk only public module paths from the root, including re-exports from private resource modules.
entries = set(aliases)
entries.update(re.findall(r"^pub (?:fn|struct|trait) (ryo(?:::\w+)+)", public, re.M))
expected = {"::".join(path.split("::")[:n]) for path in entries for n in range(2, len(path.split("::")) + 1)}
found = set()


def inventory(prefix, module):
    for child in children(doc, module):
        path = f"{prefix}::{public_name(child)}"
        found.add(path)
        if path not in expected or path in aliases:
            continue
        target, _ = follow(doc, child)
        if target is None:
            continue
        if "module" in target["inner"]:
            inventory(path, target)
        elif "struct" in target["inner"]:
            for impl_id in target["inner"]["struct"]["impls"]:
                impl = doc["index"][str(impl_id)]["inner"]["impl"]
                if impl["trait"] is None:
                    for item_id in impl["items"]:
                        item = doc["index"][str(item_id)]
                        if item["visibility"] == "public":
                            found.add(f"{path}::{item['name']}")
        elif "trait" in target["inner"]:
            for item_id in target["inner"]["trait"]["items"]:
                item = doc["index"][str(item_id)]
                found.add(f"{path}::{item['name']}")


inventory("ryo", doc["index"][str(doc["root"])])
errors.extend(f"missing {path}" for path in sorted(expected - found))
errors.extend(f"unexpected {path}" for path in sorted(found - expected))
if errors:
    sys.exit("\n".join(errors))
