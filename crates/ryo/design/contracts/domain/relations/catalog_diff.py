"""B2 compares rustdoc JSON with the complete D2 catalog, using the shared listing comparator."""
from pathlib import Path
import json
import re
import runpy
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
CONTRACTS = HERE.parents[1]
CHECKS = CONTRACTS / "checks"


def declarations():
    """Field names, column variants and Rust types from the 78 admitted build-139 item macros."""
    rows = []
    for line in (HERE / "catalog-fields.tsv").read_text().splitlines()[1:]:
        module, item, promise, columns = line.split("\t")
        fields = [field.split(":") for field in columns.split()]
        rows.append((module, item, promise, fields))
    if len({row[0] for row in rows}) != 78 or sum(row[2] == "optional" for row in rows) != 41:
        raise ValueError("expected 78 distinct catalog modules and 41 optional relations")
    return rows


def catalog_templates(crate, number, line):
    if crate.lib != "ryo_relations":
        return sample_templates(crate, number, line)
    if "Rows<Row> for every row type" in line:
        bounds = " + ".join(f"Rows<ryo_relations::{module}::{item}Row>" for module, item, _, _ in catalog)
        return [(number, line.replace("Rows<Row> for every row type of the catalog", bounds))]
    if not re.search(r"<(module|Relation|relation|Variant|Column)>", line):
        return [(number, line)]
    expanded = []
    for module, item, promise, fields in catalog:
        if "::OptionalCapability::" in line and promise != "optional":
            continue
        member = line.replace("<module>", module).replace("<relation>", module)
        member = member.replace("<Relation>", item).replace("<Variant>", item)
        if "<Column>" in member:
            expanded.extend((number, member.replace("<Column>", variant)) for _, variant, _ in fields)
        else:
            columns = []
            for field, _, ty in fields:
                payload = "ryo_table::ByteSpan" if ty == "Span" else f"ryo_relations::{ty}"
                columns.append(f"pub {field}: {payload}")
            expanded.append((number, member.replace("one pub field per column", ", ".join(columns))))
    return expanded


def comparison_input(source, directory):
    """Include generated domain conversions and iterator impls in the ordinary trait-impl comparison."""
    if source.suffix != ".json":
        return source
    document = json.loads(source.read_text())
    sets = {"DeclarationKind", "DependencyKind", "DependencyOrigin", "MappingKind", "ParameterKind", "ValueKind"}
    for item in document["index"].values():
        implementation = item["inner"].get("impl")
        if not implementation or implementation.get("blanket_impl") is not None:
            continue
        trait = implementation.get("trait") or {}
        trait_name = trait.get("path", "").rsplit("::", 1)[-1]
        if trait_name and trait_name not in {"From", "EnumCount", "IntoEnumIterator", "Iterator",
                                            "ExactSizeIterator", "DoubleEndedIterator", "FusedIterator"}:
            continue
        # rustdoc marks strum's expansions automatically_derived, including the unwanted inherent from_repr.
        # Keep the ordinary comparison for every external trait and inherent method on the six vocabularies.
        types = re.findall(r'"path": "([^"]+)"', json.dumps([implementation["for"], trait.get("args")]))
        if any(name.rsplit("::", 1)[-1].removesuffix("Iter") in sets for name in types):
            item["attrs"] = [attr for attr in item.get("attrs", []) if "automatically_derived" not in str(attr)]
    result = directory / "catalog.json"
    result.write_text(json.dumps(document))
    return result


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: catalog_diff.py built-rustdoc.json")
    # The comparator loads the parser beside its own entry point. Select a full-catalog parser for B2 only.
    with tempfile.TemporaryDirectory() as directory:
        check = Path(directory) / "listing-diff.py"
        check.symlink_to(CHECKS / check.name)
        (check.parent / "stub-workspace.py").symlink_to(Path(__file__).resolve())
        built = comparison_input(Path(sys.argv[1]), Path(directory))
        result = subprocess.run([sys.executable, str(check), "ryo_relations", str(built), str(CONTRACTS)])
        sys.exit(result.returncode)
elif __name__ == "stub_workspace":
    parser = runpy.run_path(str(CHECKS / "stub-workspace.py"))
    catalog = declarations()
    sample_templates = parser["expand_templates"]
    parser["first_pass"].__globals__["expand_templates"] = catalog_templates
    globals().update({key: value for key, value in parser.items() if not key.startswith("__")})
    SAMPLES = [(module, item) for module, item, _, _ in catalog]
