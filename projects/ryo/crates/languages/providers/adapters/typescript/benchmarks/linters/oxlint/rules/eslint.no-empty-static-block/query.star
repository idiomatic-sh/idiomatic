load("typescript/oxlint/eslint-directives.star", "suppress")

QUERY = query(
    select.ast("static-block").no(child(), child(["line", "block"])),
    suppress = suppress(["no-empty-static-block"]),
)
