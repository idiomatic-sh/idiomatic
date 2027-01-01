load("typescript/oxlint/eslint-directives.star", "suppress")

QUERY = query(
    select.ast("debugger-statement"),
    suppress = suppress(["no-debugger"]),
)
