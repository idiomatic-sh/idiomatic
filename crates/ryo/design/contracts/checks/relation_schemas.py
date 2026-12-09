"""Read the catalog declaration and item schemas from the live kernel relations crate."""
from functools import cache
import re
from source_checkout import REPO

PREFIX = "crates/ryo/crates/kernel/relations/src/catalog/"


def source(path):
    return (REPO / PREFIX / path).read_text()


def macro(text, name):
    match = re.search(r"^macro_rules! " + re.escape(name) + r" \{.*?^\}", text, re.M | re.S)
    if not match:
        raise ValueError(f"missing macro {name}")
    return match[0]


@cache
def catalog_macro():
    return macro(source("schema.rs"), "each_relation")


@cache
def declarations():
    items = {}
    for group, block in re.findall(r"^ +((?:syntax|manifest|engine)) \{\n(.*?)^ +\}", catalog_macro(), re.M | re.S):
        for line in block.splitlines():
            item, module, row, column, capability = line.strip().rstrip(";").split()
            if row != item + "Row" or column != item + "Column" or module in items:
                raise ValueError(f"invalid catalog entry {line}")
            items[module] = (item, group, capability)
    if len(items) != 82:
        raise ValueError(f"expected 82 active relations, found {len(items)}")
    return items


@cache
def item_macro(module):
    return macro(source(f"collections/relations/{module}/item.rs"), module)


@cache
def columns(module):
    body = item_macro(module).split("columns {", 1)[1].split("}", 1)[0]
    result = []
    for line in body.splitlines():
        if line.strip() and not line.strip().startswith("//"):
            match = re.fullmatch(r"\s*(\w+)\s+(\w+):\s*(\w+)\s*=>\s*\w+(?:\([\w:]+\))?;", line)
            if not match:
                raise ValueError(f"{module}: unrecognized column {line}")
            field, variant, ty = match.groups()
            result.append((field, variant, "Span" if ty == "ByteSpan" else ty))
    if not result:
        raise ValueError(f"{module}: no columns")
    return result
