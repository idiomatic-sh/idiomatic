"""B2 compares rustdoc JSON with the complete D2 catalog, using the shared listing comparator."""
from pathlib import Path
import json
import re
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
CONTRACTS = HERE.parents[1]
CHECKS = CONTRACTS / "checks"


def check_manifest():
    """Check the whole public manifest against the same pinned declarations the comparator expands."""
    sys.path.insert(0, str(CHECKS))
    import relation_schemas

    rows = ["module\titem\tpromise\tcolumns"]
    for module, (item, _, capability) in relation_schemas.declarations().items():
        columns = " ".join(":".join(field) for field in relation_schemas.columns(module))
        promise = "optional" if capability == "optional" else "required"
        rows.append("\t".join([module, item, promise, columns]))
    if rows != (HERE / "catalog-fields.tsv").read_text().splitlines():
        raise ValueError("catalog manifest differs from the pinned declarations")


def comparison_input(source, directory):
    """Include generated domain conversions and iterator impls in the ordinary trait-impl comparison."""
    if source.suffix != ".json":
        return source
    document = json.loads(source.read_text())
    required = {name: {"Clone", "Copy", "Default"}
                for name in ("CatalogService", "DescriptionService", "TermsService", "CellsService")}
    required["TreeReading"] = {"Clone", "Copy", "PartialEq", "Eq"}
    for item in document["index"].values():
        if item.get("crate_id") != 0 or item["name"] not in required:
            continue
        kind = item["inner"].get("enum") or item["inner"].get("struct")
        if kind is None:
            continue
        traits = set()
        for impl_id in kind["impls"]:
            impl = document["index"][str(impl_id)]["inner"]["impl"]
            trait = impl.get("trait")
            if trait and not impl.get("is_negative") and impl.get("blanket_impl") is None:
                traits.add(trait["path"].rsplit("::", 1)[-1])
        absent = required.pop(item["name"]) - traits
        if absent:
            raise ValueError(f"{item['name']}: missing traits {sorted(absent)}")
    if required:
        raise ValueError(f"missing required types: {sorted(required)}")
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


def field_control(directory):
    """Expand the actual listing and delete just SyntaxErrorRow.message as a comparison control."""
    import relation_schemas as schemas

    source = (HERE / "api.txt").read_text()
    line = next(line for line in source.splitlines() if "{ one pub field per column }" in line)
    parts = []
    for module, (item, _, _) in schemas.declarations().items():
        fields = []
        for name, _, ty in schemas.columns(module):
            if module == "syntax_error" and name == "message":
                continue
            path = "ryo_table::ByteSpan" if ty == "Span" else f"ryo_relations::{ty}"
            fields.append(f"pub {name}: {path}")
        parts.append(line.replace("<module>", module).replace("<Relation>", item)
                     .replace("one pub field per column", ", ".join(fields)))
    plant = directory / "field-control.txt"
    plant.write_text(source.replace(line, "\n".join(parts)))
    run = subprocess.run([sys.executable, str(CHECKS / "listing-diff.py"), "ryo_relations", str(plant),
                          str(CONTRACTS)], text=True, stdout=subprocess.PIPE)
    if run.returncode != 1 or not re.fullmatch(r"- field [^\n]*SyntaxErrorRow::message: [^\n]*Symbol\n", run.stdout):
        raise ValueError(f"expected exactly the omitted SyntaxErrorRow.message: {run.stdout}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: catalog_diff.py built-rustdoc.json")
    check_manifest()
    with tempfile.TemporaryDirectory() as directory:
        field_control(Path(directory))
        built = comparison_input(Path(sys.argv[1]), Path(directory))
        sys.exit(subprocess.call([sys.executable, str(CHECKS / "listing-diff.py"), "ryo_relations",
                                  str(built), str(CONTRACTS)]))
