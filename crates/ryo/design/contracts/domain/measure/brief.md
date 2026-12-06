# Earlier measure work order

Work order .5.3 shipped the independent instrumentation foundation in [#73](https://github.com/idiomatic-sh/idiomatic/pull/73). Generic recording, Ryo replay and the Ryo profiler followed in three separate PRs. The [current dispatch](../../builds/3-measure.txt) lists their checks.

The [original brief and I11 instruction-parity criterion](../../../snapshots/pre-tooling/domain/measure/brief.md) are retained for reference. The [active Off proof](../../../../../../tools/instrumentation/checks/off.py) checks the same positive instruction count, allocation controls and generated code against a bare call.
