"""Check the adapter-call trace against the original reference index after both crates join."""

import argparse
import hashlib
import json
from pathlib import Path
import tomllib


def artifact(directory, manifest, name):
    (entry,) = (record for record in manifest["files"] if record["path"] == name)
    data = (directory / name).read_bytes()
    if hashlib.sha256(data).hexdigest() != entry["sha256"]:
        raise ValueError(f"{name}: capture digest mismatch")
    return data


def verify(index_dir, span_dir):
    index_case = tomllib.loads((index_dir / "case.toml").read_text())
    span_case = tomllib.loads((span_dir / "case.toml").read_text())
    encoded = artifact(index_dir, index_case, "django-index.bin")
    if hashlib.sha256(encoded).hexdigest() != span_case["table_capture_sha256"]:
        raise ValueError("adapter trace refers to a different Django index")
    if not encoded.startswith(b"RYOREPL1"):
        raise ValueError("unrecognized index capture format")
    if (
        index_case["corpus_revision"] != span_case["corpus_revision"]
        or index_case["engine_revision"] != span_case["reference_revision"]
    ):
        raise ValueError("adapter trace and reference point to different revisions")
    index = json.loads(encoded[8:])["index"]
    expected = dict(
        point=index_case["point"],
        calls=1,
        rows_in=len(index["keys"]),
        rows_out=len(index["rows"]),
    )
    (point,) = index_case["points"]
    if point != {"operation": expected["point"], **expected} or any(
        type(point.get(key)) is not type(value) for key, value in expected.items()
    ):
        raise ValueError("table point manifest differs from the original keys and postings")
    trace = tomllib.loads(artifact(span_dir, span_case, "span.toml").decode())
    if any(type(trace.get(key)) is not type(value) for key, value in expected.items()) or trace != expected:
        raise ValueError(
            f"adapter trace disagrees with the reference point and posting counts: expected {expected}"
        )
    print(
        f"{expected['point']}: verified one adapter call against {expected['rows_in']} reference keys and {expected['rows_out']} postings"
    )


if __name__ == "__main__":
    ryo = Path(__file__).resolve().parents[4]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--index-dir",
        type=Path,
        default=ryo
        / "crates/kernel/table/interface/tests/fixtures/row_lookup/django",
    )
    parser.add_argument(
        "--span-dir",
        type=Path,
        default=ryo
        / "../../tools/perf/runners/replay/tests/fixtures/instruments/django-index-build",
    )
    args = parser.parse_args()
    verify(args.index_dir, args.span_dir)
