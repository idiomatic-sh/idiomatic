load("typescript/oxlint/eslint-directives.star", "suppress")

QUERY = query(
    select.ast("ts-module-declaration").has(child(["identifier-token", "keyword"], text = "module"), field("id", "identifier")),
    suppress = suppress(["prefer-namespace-keyword"]),
)
