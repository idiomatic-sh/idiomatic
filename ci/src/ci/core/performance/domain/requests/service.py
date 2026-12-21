def owns_suite(selection: str, tool: bool) -> bool:
    return not tool and selection in ("pr-perf", "pr-perf-main", "benchmarks", "cpu-instructions")
