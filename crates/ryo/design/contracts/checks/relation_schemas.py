"""Read the catalog declaration and item schemas at the work orders' pinned revision."""
from functools import cache
import re
import subprocess

PREFIX = "crates/ryo/crates/relations/src/domain/"
REPO = "/workspaces/idiomatic-public-benchmark"


@cache
def pinned(path):
    return subprocess.check_output(["git", "-C", REPO, "show", "2a207464c:" + path], text=True)


def source(path):
    return pinned(PREFIX + path)


def macro(text, name):
    match = re.search(r"^macro_rules! " + re.escape(name) + r" \{.*?^\}", text, re.M | re.S)
    if not match:
        raise ValueError(f"missing macro {name}")
    return match[0]


@cache
def catalog_macro():
    text = macro(source("catalog/service.rs"), "each_relation")
    return re.sub(r"^ +(?:IndentRegion indent_region|Mention mention) .*?;\n", "", text, flags=re.M)


@cache
def declarations():
    items = {}
    for group, block in re.findall(r"^ +((?:syntax|manifest|engine)) \{\n(.*?)^ +\}", catalog_macro(), re.M | re.S):
        for line in block.splitlines():
            item, module, row, column, capability = line.strip().rstrip(";").split()
            if row != item + "Row" or column != item + "Column" or module in items:
                raise ValueError(f"invalid catalog entry {line}")
            items[module] = (item, group, capability)
    if len(items) != 78:
        raise ValueError(f"expected 78 active relations, found {len(items)}")
    return items


@cache
def item_macro(module):
    return macro(source(f"relations/collections/relations/{module}/item.rs"), module)


@cache
def columns(module):
    body = item_macro(module).split("columns {", 1)[1].split("}", 1)[0]
    result = []
    for line in body.splitlines():
        if line.strip() and not line.strip().startswith("//"):
            match = re.fullmatch(r"\s*(\w+)\s+(\w+):\s*(\w+)\s*=>\s*\w+(?:\([\w:]+\))?;", line)
            if not match:
                raise ValueError(f"{module}: unrecognized column {line}")
            result.append(match.groups())
    if not result:
        raise ValueError(f"{module}: no columns")
    return result
