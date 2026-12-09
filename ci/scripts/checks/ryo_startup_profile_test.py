"""Check zero-cost attribution with Callgrind's reader and small controlled raw traces."""
import runpy
from pathlib import Path

import pytest


CONTRACT = Path(__file__).resolve().parents[3] / "crates/ryo/design/contracts/benchmarks/verify.py"
off_startup = runpy.run_path(str(CONTRACT))["off_startup"]


def write_trace(path, image, *, product=12, shared=0, args="--zero-files"):
    path.write_text(f"""# callgrind format
version: 1
creator: callgrind-3.24.0
pid: 1
cmd: /tmp/{image} {args}
part: 1
positions: line
events: Ir
summary: {product + shared}

fl=/checkout/crates/ryo/crates/table/service.rs
fn=ryo_table::startup::<instrumentation::Off>
1 {product}

fl=/checkout/tools/perf/instrumentation/interface/src/recording.rs
fn=<instrumentation::recording::Recorder as instrumentation::Instruments>::enter
2 {shared}

totals: {product + shared}
""")


@pytest.fixture
def pair(tmp_path):
    write_trace(tmp_path / "plain.raw", "vec")
    write_trace(tmp_path / "metered.raw", "vec_metered", shared=3)
    startup = {"target": "image:vec", "revision": "r1", "workload": "zero-file"}
    control = dict(startup, target="image:vec_metered", artifact="metered.raw")
    return startup, control, {"value": 0, "artifact": "plain.raw"}


def test_caller_generic_over_off_keeps_its_own_cost(tmp_path, pair):
    off_startup(tmp_path, *pair)


@pytest.mark.parametrize("fault", ["shared work in plain", "silent control", "wrong arguments",
                                  "wrong image", "wrong revision", "missing report", "unattributed product"])
def test_invalid_zero_cost_evidence_is_rejected(tmp_path, pair, fault):
    startup, control, row = pair
    if fault == "shared work in plain":
        write_trace(tmp_path / "plain.raw", "vec", shared=1)
    elif fault == "silent control":
        write_trace(tmp_path / "metered.raw", "vec_metered")
    elif fault == "wrong arguments":
        write_trace(tmp_path / "metered.raw", "vec_metered", shared=3, args="--ordinary")
    elif fault == "wrong image":
        control["artifact"] = "plain.raw"
    elif fault == "wrong revision":
        control["revision"] = "r2"
    elif fault == "missing report":
        (tmp_path / "plain.raw").unlink()
    else:
        path = tmp_path / "plain.raw"
        path.write_text(path.read_text().replace("/checkout/crates/ryo", "/unknown").replace("ryo_table::", "other::"))
    with pytest.raises(SystemExit):
        off_startup(tmp_path, startup, control, row)
