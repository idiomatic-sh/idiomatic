---
name: perf-iteration
description: Profile, run crate-local replay loops with Asymptote BMF ratchets, and benchmark across symmetric multi-language corpora.
---

# Perf iteration

Make measurement part of the executable role’s Tastemaker spec. Require an independently selectable replay, a checked answer and identifiable production measurements. Inject the recorder at the composition root. Exercise the real path and prove a disconnected recorder fails. Use the same timing and allocation checks locally and in CI. Document gaps in coverage before relying on a profile.

Bounce between an **outer loop** (whole program) and an **inner loop** (captured cut of a hot crate), ratcheting wins with Asymptote BMF.

## Outer loop (whole program)

- Run `e2e-shootout --profile-stages --profile-self-time self.tsv` with the corpus arguments. Rank stages by summed thread self time, then inspect rule, operator and point rows separately.
- Run `e2e-shootout floor --repo-root ROOT --mode LANGUAGE --screen-kinds RULES.json --verify-oracle FINDINGS.jsonl` on the same files. Require zero missed findings when screening by the native syntax kinds listed for each rule.
- Repeat the uninstrumented gate for wall time, CPU, peak RSS and parity. Use `ryo-profile CASE_DIRECTORY --self-time cut.tsv` to replay the captured Django index-build instrumentation call. It measures the span and counters only. Use the linked engine to profile the index construction itself.
- **Symmetric corpora:** Keep the same repo count per major language (e.g. 2 complex external giants/lang locally, 1 fast smoke/lang for CI, plus relational dogfood).
- **Capture a cut:** Run the full program once to capture real boundary inputs/outputs for the hottest crate(s).

## Inner loop (hot crate cut)

- Iterate in 1–3s inside the hot crate using `benches/` replay (`tools/perf/runners/replay`) and `dhat` `allocations` tests instead of full-repo runs on every edit. Prefer captured real-corpus replays over synthetic microbenches so inner-loop wins translate to the outer loop.
- Emit **Asymptote BMF** (`output = "bmf"`) and ratchet floors down (`asymptote check` / `asymptote down`), separating deterministic allocation/count locks from noisy wall timers.

## When to bounce

- **Outer loop** drives step-change architectural leaps across crates; **inner loop** extracts proven local headroom inside one hot crate.
- Exit the inner loop as soon as returns diminish or the bottleneck moves — don't micro-polish a crate that's no longer a top outer-loop cost.
- Bounce back to the outer loop to verify macro Wall/CPU/RSS + parity, ratchet floors, and re-profile for the next bottleneck.
