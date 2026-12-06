"""Compare every public spelling in the built crate with the measure contract."""
import json
import pathlib
import subprocess
import tempfile
import tomllib

# The Cargo package owns the check's working directory. Read the same toolchain pin as test-doc.
workspace = pathlib.Path(__file__).resolve().parents[6]
nightly = tomllib.loads((workspace / "Cargo.toml").read_text())["workspace"]["metadata"]["api"]["nightly"]
with tempfile.TemporaryDirectory(prefix="ryo-measure-listing-") as target:
    subprocess.run(["cargo", f"+{nightly}", "rustdoc", "--locked", "--offline", "--lib", "--target-dir", target,
                    "--", "-Z", "unstable-options", "--output-format", "json"], check=True)
    doc = json.loads((pathlib.Path(target) / "doc" / "ryo_measure.json").read_text())
if doc["format_version"] != 61:
    raise SystemExit(f"{nightly}: expected rustdoc JSON format 61, got {doc['format_version']}")
index = doc["index"]
actual = set()
value_traits = {"Clone", "Copy", "Debug", "PartialEq", "Eq"}
derives = {
    "PointName": value_traits | {"Hash"},
    "RowsIn": value_traits,
    "RowsOut": value_traits,
    "OutcomeName": value_traits,
    "Unmeasured": value_traits,
    "InstrumentsService": {"Clone", "Copy", "Debug", "Default"},
}

def walk(item_id, path):
    item = index[str(item_id)]
    kind, body = next(iter(item["inner"].items()))
    actual.add(path)
    if kind == "module":
        for child_id in body["items"]:
            child = index[str(child_id)]
            if child["visibility"] != "public":
                continue
            if "use" in child["inner"]:
                export = child["inner"]["use"]
                walk(export["id"], path + "::" + export["name"])
            else:
                walk(child_id, path + "::" + child["name"])
    if kind in ("struct", "enum", "union"):
        derived = set()
        for impl_id in body["impls"]:
            record = index[str(impl_id)]
            impl = record["inner"]["impl"]
            if impl["trait"] and "automatically_derived" in record["attrs"]:
                derived.add(impl["trait"]["path"].split("::")[-1])
            if impl["trait"] is None:
                for member_id in impl["items"]:
                    member = index[str(member_id)]
                    if member["visibility"] == "public":
                        walk(member_id, path + "::" + member["name"])
        # rustc also derives this internal marker whenever PartialEq is derived.
        derived.discard("StructuralPartialEq")
        if item["name"] in derives and derived != derives[item["name"]]:
            raise SystemExit(f"{path}: expected derives {sorted(derives[item['name']])}, found {sorted(derived)}")
    for member_id in (body["items"] if kind == "trait" else body["variants"] if kind == "enum" else []):
        member = index[str(member_id)]
        walk(member_id, path + "::" + member["name"])

walk(doc["root"], "ryo_measure")
prefix = "ryo_measure::instruments::"
expected = {"ryo_measure", "ryo_measure::instruments"}
expected.update(prefix + module for module in ("interface", "service", "types"))
expected.update(prefix + "service::" + function for function in ("off", "point_literal", "outcome_literal"))
for module, symbol, methods in [
    ("interface", "Instruments", ("Start", "enter", "leave", "outcome")),
    ("service", "InstrumentsService", ()),
    ("service", "InstrumentsOff", ()),
    ("types", "PointName", ()),
    ("types", "OutcomeName", ()),
    ("types", "RowsIn", ()),
    ("types", "RowsOut", ()),
    ("types", "Unmeasured", ()),
]:
    paths = [prefix + module + "::" + symbol]
    if symbol != "InstrumentsService":
        paths.append("ryo_measure::" + symbol)
    for path in paths:
        expected.add(path)
        expected.update(path + "::" + method for method in methods)
if actual != expected:
    raise SystemExit(f"missing paths: {sorted(expected - actual)}; extra paths: {sorted(actual - expected)}")
