# instruments-composed-at-edge 0.3.2

- Remove dead `ryo_measure::instruments::service::off` factory checks and scenarios; keep `instrumentation::Off`, `idiomatic_instrumentation::Off`, and counters factory composition checks.

## 0.3.1

- Rewrite SELECT concat() and literals into tm 0.1.4-compatible WHERE/extend steps.

# instruments-composed-at-edge 0.3.0

- Recognize `instrumentation::Off` and `idiomatic_instrumentation::Off` (direct, imported, aliased, or unshadowed glob value references) alongside `ryo_measure::instruments::service::off()` in plain process roots.

# instruments-composed-at-edge 0.2.0

Require a call to the plain measurement factory in each unmetered composition.

Accept the factory call through explicit imports, aliases of its ancestor modules, and globs that expose the function or a qualifying module. A glob by itself supplies no call. An explicit import, local function, or local module with the same name takes precedence over a glob. These checks compare bindings within each process root file.
