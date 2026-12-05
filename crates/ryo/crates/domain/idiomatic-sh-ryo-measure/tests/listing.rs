//! Compile every exported spelling and check the reachable rustdoc paths.

use ryo_measure as measure;
use ryo_measure::instruments::{interface, service, types};
use std::fmt::Debug;
use std::hash::Hash;
use std::process::Command;

/// Construct the Off through both public aliases and its implementation name.
const OFFS: [measure::InstrumentsOff; 3] = [
    measure::InstrumentsOff::new(),
    service::InstrumentsOff::new(),
    service::InstrumentsService::new(),
];
/// Construct the point through the flat path.
const POINT: types::PointName = measure::PointName::literal(b"example.point");
/// Construct the outcome through the qualified path.
const OUTCOME: measure::OutcomeName = types::OutcomeName::literal(b"refused");

/// Example adapter with caller-owned start state.
#[derive(Clone)]
struct Local;

impl interface::Instruments for Local {
    type Start = measure::PointName;

    fn enter(&self, point: measure::PointName) -> Self::Start {
        point
    }

    fn leave(&self, start: Self::Start, rows_in: measure::RowsIn, rows_out: measure::RowsOut) {
        assert_eq!(
            (start, rows_in, rows_out),
            (POINT, 17.into(), 11.into()),
            "local span"
        );
    }

    fn outcome(&self, point: measure::PointName, outcome: measure::OutcomeName) {
        assert_eq!((point, outcome), (POINT, OUTCOME), "local outcome");
    }
}

/// Requires the complete set of concurrency and ownership guarantees.
fn require_worker<T>(_: &T)
where
    T: Clone + Send + Sync + 'static,
{
}

/// Pass a generic adapter to a worker with only the interface bound.
fn witness<I>(kit: &I)
where
    I: measure::Instruments,
{
    require_worker(kit);
}

/// Requires the listed start associated type and calls all trait methods.
fn span<I, Start>(kit: &I)
where
    I: measure::Instruments<Start = Start>,
{
    witness(kit);
    let start = kit.enter(POINT);
    kit.outcome(POINT, OUTCOME);
    kit.leave(start, types::RowsIn::from(17), types::RowsOut::from(11));
}

/// Requires the value type's equality, copy and formatting bounds.
fn value<T>(_: T)
where
    T: Clone + Copy + Debug + PartialEq + Eq,
{
}
/// Requires a hashable point or outcome.
fn name<T>(_: T)
where
    T: Hash,
{
}
/// Requires the specific service derives.
fn service_value<T>(_: T)
where
    T: Clone + Copy + Debug + Default,
{
}

/// Uses Python's standard JSON reader to walk the real rustdoc index in a fresh target directory.
const CHECK_PATHS: &str = r#"
import json
import pathlib
import subprocess
import tempfile

with tempfile.TemporaryDirectory(prefix="ryo-measure-listing-") as target:
    subprocess.run(["cargo", "+nightly", "rustdoc", "--offline", "--lib", "--target-dir", target,
                    "--", "-Z", "unstable-options", "--output-format", "json"], check=True)
    doc = json.loads((pathlib.Path(target) / "doc" / "ryo_measure.json").read_text())
index = doc["index"]
actual = set()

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
        for impl_id in body["impls"]:
            impl = index[str(impl_id)]["inner"]["impl"]
            if impl["trait"] is None:
                for member_id in impl["items"]:
                    member = index[str(member_id)]
                    if member["visibility"] == "public":
                        walk(member_id, path + "::" + member["name"])
    for member_id in (body["items"] if kind == "trait" else body["variants"] if kind == "enum" else []):
        member = index[str(member_id)]
        walk(member_id, path + "::" + member["name"])

walk(doc["root"], "ryo_measure")
prefix = "ryo_measure::instruments::"
expected = {"ryo_measure", "ryo_measure::instruments"}
expected.update(prefix + module for module in ("interface", "service", "types"))
for module, symbol, methods in [
    ("interface", "Instruments", ("Start", "enter", "leave", "outcome")),
    ("service", "InstrumentsService", ("new",)),
    ("service", "InstrumentsOff", ("new",)),
    ("types", "PointName", ("literal",)),
    ("types", "OutcomeName", ("literal",)),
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
"#;

#[test]
fn listing_matches() {
    for off in OFFS {
        span::<_, measure::Unmeasured>(&off);
        service_value(off);
    }
    span::<_, measure::PointName>(&Local);
    let point: types::PointName = types::PointName::literal(b"example.point");
    let outcome: types::OutcomeName = measure::OutcomeName::literal(b"refused");
    assert_eq!(POINT, point, "point constructors agree");
    assert_eq!(OUTCOME, outcome, "outcome constructors agree");
    assert_eq!(
        measure::PointName::from(<&str>::from(point)),
        POINT,
        "point conversions"
    );
    assert_eq!(
        measure::OutcomeName::from(<&str>::from(outcome)),
        OUTCOME,
        "outcome conversions"
    );
    assert_eq!(u64::from(measure::RowsIn::from(17)), 17, "input count");
    assert_eq!(u64::from(measure::RowsOut::from(11)), 11, "output count");
    value(point);
    value(outcome);
    value(measure::RowsIn::from(1));
    value(measure::RowsOut::from(2));
    value(types::Unmeasured);
    name(point);
    name(outcome);
    let status = Command::new("python3")
        .args(["-c", CHECK_PATHS])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .expect("start rustdoc path check");
    assert!(status.success(), "public path check failed: {status}");
}
