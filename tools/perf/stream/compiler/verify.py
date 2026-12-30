"""Compare real packs on their fixtures and on independently hostile inputs."""

import argparse
import json
import subprocess
import tempfile
import tomllib
from collections import Counter
from hashlib import sha256
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
PACKS = ROOT / "projects/ryo/crates/languages/providers/adapters/json/benchmarks/linters"


def vacuum_cases() -> dict[str, str]:
    # Keep duplicate keys and original spelling. A dictionary round trip loses them.
    return {
        "links": '{"links":{"a":{"operationId":"x"},"c":{"operationId":"y"}},"paths":{"/a":{"get":{"operationId":"x"}}},"openapi":"3.0.3"}',
        "duplicates": '{"openapi":"3.0.3","openapi":"3.0.4","components":{"schemas":{"X":{"properties":{"x":{"type":"integer","type":"string"}}}}}}',
        "empty": "{}",
        "pointer": '{"openapi":"3.0.3","components":{"schemas":{"a/b~c":{"type":"bogus","properties":{"bad/name":{"type":"bad"}}}}}}',
        "late-guard": '{"components":{"schemas":{"A":{"properties":{"x":{"type":"string"}}}}},"paths":{"/one":{"get":{"tags":["cat","dog"],"security":[{"x":[]}],"operationId":"yes"}}},"tags":[{"name":"cat"}],"links":{"foo":{"operationId":"yes"},"bar":{"operationId":"no"}},"openapi":"3.0.0"}',
        "reject": '{"openapi":"3.0.0","info":{}} {',
        "late-declaration": '{"security":[{"valid":[],"invalid":[]}],"components":{"securitySchemes":{"valid":{}}},"openapi":"3.0.3"}',
        "three-siblings": '{"openapi":"3.0.0","paths":{"/abc":{"get":{"parameters":[{"name":"a","in":"query"},{"name":"a","in":"query"},{"name":"a","in":"query"}]}}}}',
        "multiple-required": '{"swagger":"2.0","definitions":{"a":{"discriminator":"x","discriminator":"y","required":["x"]}}}',
        "two-conflicts": '{"openapi":"3.0.3","allOf":[{"properties":{"a":{"type":"integer"},"b":{"type":"number"}}},{"properties":{"a":{"type":"string"},"b":{"type":"boolean"}}}]}',
        "duplicate-enum": '{"type":"integer","example":"v","enum":["v"],"enum":[],"openapi":"3.0.3"}',
        "negative": '{"type":"string","example":"v","enum":["v"],"enum":[],"openapi":"3.0.3"}',
        "equality": '{"enum":[{"a":1,"b":[2]},{"b":[2],"a":1},[1,2],[2,1],[1,2],null,"null","x","\\u0078",1,1.0,1]}',
        "no-guard": '{"properties":{"x":{"type":"integer"}},"links":{"a":{"operationId":"absent"}}}',
        "overlap": '{"openapi":"3.0.0","a":{"type":"integer","enum":[],"example":"a"},"b":{"type":"integer","enum":[],"example":"b"}}',
        "combinators": '{"openapi":"3","a":{"oneOf":[1]},"b":{"allOf":[1]},"c":{"allOf":[2]}}',
        "single-sibling": '{"openapi":"3","parameters":[{"in":"path","name":"x","name":"x","required":true}]}',
        "two-siblings": '{"openapi":"3","parameters":[{"in":"path","name":"x","name":"x","required":true},{"in":"path","name":"x","name":"x","required":true}]}',
        "types": '{"openapi":"3.0.0","allOf":[{"properties":{"a":{"type":"number","type":"integer"}}}]}',
        "repeated-types": '{"openapi":"3.0.0","allOf":[{"properties":{"a":{"type":"number","type":"integer"}}},{"properties":{"a":{"type":"string","type":"integer"}}}]}',
        "wide": '{"enum":[[' + "0," * 65536 + "0],[" + "0," * 65536 + "0]]}",
        "nested": '{"enum":[' * 64 + "0" + "]}" * 64,
    }


def directive_cases() -> dict[str, str]:
    disable = "// eslint-disable no-unsafe-values\n"
    cases = {
        "bom-inline-dedent": "\ufeff  // eslint-disable no-unsafe-values\n    [9007199254740992,\n 9007199254740992]\n",
        "bom-previous": "\ufeff    [\n  // eslint-disable no-unsafe-values\n    9007199254740992\n]",
        "bom-directive": "\ufeff  // eslint-disable no-unsafe-values\n    [9007199254740992]\n",
        "close": "// eslint-disable no-unsafe-values\n// eslint-enable no-unsafe-values\n[9007199254740992]",
        "cr-block": "[\r/* eslint-disable-next-line no-unsafe-values\r*/\r9007199254740992,\r9007199254740992\r]",
        "deeper": "[\n  // eslint-disable no-unsafe-values\n    9007199254740992,\n9007199254740992\n]",
        "empty": "{}\r\n",
        "emptyname": '{\n// eslint-disable-next-line no-empty-keys\n"":{\n"a":2\n}}',
        "inline": "[0, /* eslint-disable no-unsafe-values */ 9007199254740992]",
        "late": "[\n// eslint-disable-next-line no-unsafe-values\n9007199254740992,\n9007199254740992\n] x",
        "weird": '{\n"z":0,\n// eslint-disable-next-line sort-keys\n"a":{\n"z":0,\n"a":2\n}\n}',
        "window-boundary": "["
        + "0," * 32744
        + "\r\n// eslint-disable-next-line no-unsafe-values\r\n9007199254740992,\r\n9007199254740992]",
        "inline-next": "[\n    0,\n  /* eslint-disable no-unsafe-values */ 9007199254740992,\n    9007199254740992\n]",
        "closing-dedent": "[\n  // eslint-disable no-unsafe-values\n  0,\n  /* note\n*/\n  9007199254740992\n]",
        "invalid-list": "// eslint-disable-next-line ,\n[9007199254740992]",
        "invalid-block": "// eslint-disable ,\n[9007199254740992]",
        "invalid-pair": "// eslint-disable\n// eslint-disable ,\n// eslint-enable\n[9007199254740992]",
        "inline-block": "[\n  /* eslint-disable no-unsafe-values */ 9007199254740992,\n  9007199254740992\n]",
        "closing-comment": "[\n/* note\n */ // eslint-disable-next-line no-unsafe-values\n9007199254740992\n]",
        "comment-first": "[\n  " + disable + "  9007199254740992,\n/* note */ 9007199254740992\n]",
        "form-feed": "[\n\f" + disable + "\f9007199254740992,\n9007199254740992\n]",
        "nested": disable * 2 + "// eslint-enable no-unsafe-values\n[9007199254740992]",
        "dedent": "[\n  " + disable + "  9007199254740992,\n9007199254740992\n]",
        "blanket": "// eslint-disable\n// eslint-enable no-unsafe-values\n[9007199254740992]",
        "ordered": "// eslint-disable no-unsafe-values, sort-keys\n"
        "// eslint-enable sort-keys, no-unsafe-values\n[9007199254740992]",
        "cr": "// eslint-disable-next-line no-unsafe-values\r[9007199254740992]",
        "crlf": "// eslint-disable-next-line no-unsafe-values\r\n[9007199254740992]",
        "invalid-indent": "[\n    0,\n  " + disable + "    9007199254740992,\n9007199254740992\n]",
        "field": '{"z": 1,\n// eslint-disable-next-line no-duplicate-keys, sort-keys\n"z": [\n1,2,\n3],\n"a": 2}',
        "reject": "[9007199254740992] x",
    }
    for i, prefix in enumerate(("\x0b", "\u00a0", "\u2028", "\u2002", "\f", "\t", "\r", "\r\n", "\ufeff", " ")):
        for mode in ("disable", "disable-next-line"):
            cases[f"prefix-{mode}-{i}"] = prefix + f"// eslint-{mode} no-unsafe-values\n[9007199254740992]"
    return cases


def inputs(pack: str, root: Path) -> Counter:
    expected = Counter()
    for cases in sorted((PACKS / pack / "rules").glob("*/cases.toml")):
        rule = cases.parent.name
        for case in tomllib.loads(cases.read_text())["cases"]:
            prefix = Path(rule) / case["name"]
            for file, text in case["files"].items():
                path = root / prefix / file
                if root not in path.resolve().parents:
                    raise ValueError("invalid fixture path")
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(text.encode())
            for row in case["expected"]:
                expected[rule, str(prefix / row["file"]), row["start"], row["end"]] += 1
    vacuum = pack == "vacuum"
    suffix = ".json" if vacuum else ".jsonc"
    extra = vacuum_cases() if vacuum else directive_cases()
    for name, text in extra.items():
        (root / (name + suffix)).write_bytes(text.encode())
    return expected


def verify(oracle: Path, stream: Path, pack: str, plan: Path, work: Path) -> None:
    root = work / "src"
    root.mkdir()
    expected = inputs(pack, root)
    files = sorted(str(path.relative_to(root)) for path in root.rglob("*") if path.is_file())
    manifest = "".join(f"{path}\n" for path in files).encode()
    (work / "files").write_bytes(manifest)
    rows = work / "rows"
    mode = "json-vacuum" if pack == "vacuum" else "json"
    summary = json.loads(
        subprocess.check_output(
            [
                oracle,
                "--mode",
                mode,
                "--repo-root",
                root,
                "--workers",
                "1",
                "--files-list",
                work / "files",
                "--dump-jsonl",
                rows,
            ]
        )
    )
    reference = rows.read_bytes()
    if summary["rules_loaded"] != len(json.loads(plan.read_bytes())) or summary["files_selected"] != len(files):
        raise ValueError("incomplete workload")
    if sha256(reference).hexdigest() != summary["sha256_all"]:
        raise ValueError("reference hash mismatch")
    actual = Counter()
    for row in map(json.loads, reference.splitlines()):
        if row["file"].split("/")[0] == row["rule"]:
            actual[row["rule"], row["file"], row["start"], row["end"]] += 1
    if actual != expected:
        raise ValueError(f"fixture mismatch, missing {expected - actual}, extra {actual - expected}")
    accepted, refused = work / "accepted", work / "refused"
    result = subprocess.check_output([stream, plan, accepted, refused], cwd=root, input=manifest)
    bad = refused.read_text().splitlines()
    if sorted(accepted.read_text().splitlines() + bad) != files or sorted(bad) != sorted(summary["refused_files"]):
        raise ValueError("file ledger differs")
    if result != reference:
        missing = Counter(reference.splitlines()) - Counter(result.splitlines())
        extra = Counter(result.splitlines()) - Counter(reference.splitlines())
        raise ValueError(f"canonical rows differ, missing {missing.most_common(3)}, extra {extra.most_common(3)}")
    print(f"{pack} matched {len(files)} paths, {len(bad)} refusals, {len(reference.splitlines())} rows")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("oracle", "stream", "vacuum", "eslint"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    for pack, plan in (("vacuum", args.vacuum), ("eslint-json", args.eslint)):
        with tempfile.TemporaryDirectory() as tmp:
            verify(args.oracle.resolve(), args.stream.resolve(), pack, plan.resolve(), Path(tmp).resolve())


if __name__ == "__main__":
    main()
