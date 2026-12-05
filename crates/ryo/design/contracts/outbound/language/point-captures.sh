# Capture the conformance workload with the measured and plain fixture compositions built at the profiler join.
set -euo pipefail
suite="$CAP/language-points"
mkdir "$suite"
for tool in off combined allocations heap; do
  taskset -c 4 "$LANGUAGE_POINT_BINS/language-points-$tool" > "$suite/$tool.answer" 2> "$suite/$tool.meter"
done
taskset -c 4 valgrind --tool=callgrind --collect-atstart=no --callgrind-out-file="$suite/callgrind" \
  "$LANGUAGE_POINT_BINS/language-points-instructions" > "$suite/instructions.answer" 2> "$suite/instructions.meter"
mkfifo "$suite/control"
taskset -c 4 perf record -D -1 --control="fifo:$suite/control" -e cpu-clock:u -F 999 -g -o "$suite/perf.data" -- \
  strace -f -yy -e write -o "$suite/transitions" "$LANGUAGE_POINT_BINS/language-points-samples" "$suite/control" \
  > "$suite/samples.answer" 2> "$suite/samples.meter"
perf script -i "$suite/perf.data" > "$suite/perf-script"
perf stat -e cycles,instructions,cache-misses,branch-misses true 2> "$suite/pmu-check" || true
python3 "$C/outbound/language/verify-points.py" "$LANGUAGE_POINT_ORACLE" "$suite"
