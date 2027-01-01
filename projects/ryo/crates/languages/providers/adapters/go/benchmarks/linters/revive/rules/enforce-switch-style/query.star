load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    select.ast(["expression-switch-statement", "type-switch-statement"]).no(child("default-case")),
    suppress = suppress(["enforce-switch-style"]),
)
