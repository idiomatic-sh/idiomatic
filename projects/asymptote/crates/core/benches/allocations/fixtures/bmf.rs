//! BMF parsing and perf judgement workload builder (100 records across lower- and higher-is-better measures).

use std::collections::BTreeMap;

use super::{AllocationHarness, build_harness, single_tool_manifest};
use asymptote_core::outbound::lock::fixtures::fake::LockFake;
use asymptote_core::outbound::lock::interface::LockPort as _;
use asymptote_core::outbound::sources::fixtures::fake::SourcesFake;
use asymptote_core::outbound::tools::fixtures::fake::ToolsFake;
use asymptote_values::domain::manifest::types::{Direction, Output, Percent};
use asymptote_values::domain::operations::types::{
    BenchmarkName, MeasureName, Number, Operation, PerfKey, PerfRecord, Reason,
};
use asymptote_values::domain::violations::types::ToolId;

/// Builds a 100-record BMF workload (50 lower-is-better and 50 higher-is-better) against seeded baselines.
pub(crate) fn workload() -> Result<AllocationHarness, String> {
    let latency = MeasureName("latency-ms".into());
    let throughput = MeasureName("throughput-ops".into());
    let tolerance = BTreeMap::from([
        (latency.clone(), Percent(5_u32)),
        (throughput.clone(), Percent(5_u32)),
    ]);
    let direction = BTreeMap::from([
        (latency.clone(), Direction::LowerIsBetter),
        (throughput.clone(), Direction::HigherIsBetter),
    ]);

    let mut bmf_root = serde_json::Map::with_capacity(50_usize);
    let mut seeded = Vec::with_capacity(100_usize);
    let reason = vec![Reason("perf baseline".into())];

    for bench_idx in 0_usize..50_usize {
        let bench_name = format!("bench_{bench_idx:02}");
        let idx_u32 = u32::try_from(bench_idx)
            .map_err(|error| format!("benchmark index fits in u32: {error}"))?;
        let base_latency = 100.0_f64 + f64::from(idx_u32);
        let base_throughput = 1_000.0_f64 + f64::from(idx_u32 * 10_u32);

        // 0..35 held/tolerated, 35..43 improved, 43..50 regressed for latency (8 improved, 7 regressed).
        let cur_latency = if bench_idx < 35_usize {
            base_latency * 1.02_f64
        } else if bench_idx < 43_usize {
            base_latency * 0.90_f64
        } else {
            base_latency * 1.12_f64
        };
        // 0..35 held/tolerated, 35..42 improved, 42..50 regressed for throughput (7 improved, 8 regressed).
        let cur_throughput = if bench_idx < 35_usize {
            base_throughput * 0.98_f64
        } else if bench_idx < 42_usize {
            base_throughput * 1.15_f64
        } else {
            base_throughput * 0.85_f64
        };

        let mut measures = serde_json::Map::with_capacity(2_usize);
        drop(measures.insert(
            "latency-ms".to_owned(),
            serde_json::json!({
                "value": cur_latency,
                "lower_value": cur_latency * 0.98_f64,
                "upper_value": cur_latency * 1.02_f64,
            }),
        ));
        drop(measures.insert(
            "throughput-ops".to_owned(),
            serde_json::json!({
                "value": cur_throughput,
                "lower_value": cur_throughput * 0.98_f64,
                "upper_value": cur_throughput * 1.02_f64,
            }),
        ));
        drop(bmf_root.insert(bench_name.clone(), serde_json::Value::Object(measures)));

        seeded.push(PerfRecord {
            key: PerfKey {
                tool: ToolId("bench".into()),
                benchmark: BenchmarkName(bench_name.as_str().into()),
                measure: latency.clone(),
            },
            best: Number(base_latency),
            reasons: reason.clone(),
        });
        seeded.push(PerfRecord {
            key: PerfKey {
                tool: ToolId("bench".into()),
                benchmark: BenchmarkName(bench_name.as_str().into()),
                measure: throughput.clone(),
            },
            best: Number(base_throughput),
            reasons: reason.clone(),
        });
    }

    let bmf_json = serde_json::to_string(&serde_json::Value::Object(bmf_root))
        .map_err(|error| format!("serialize synthetic BMF JSON: {error}"))?;
    let lock = LockFake::default();
    lock.append(&Operation {
        parents: Vec::new(),
        covers: Vec::new(),
        accepted: Vec::new(),
        removed: Vec::new(),
        perf: seeded,
        perf_removed: Vec::new(),
    })
    .map_err(|error| format!("append synthetic BMF baseline operation: {error}"))?;

    Ok(build_harness(
        single_tool_manifest("bench", Output::Bmf, tolerance, direction),
        ToolsFake::default().answering("bench", 0_i32, &bmf_json),
        SourcesFake::default(),
        Vec::new(),
        lock,
    ))
}
