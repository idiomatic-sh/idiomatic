load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    select.line(matches = r"^//\s*\+build\b"),
    suppress = suppress(["redundant-build-tag"]),
)
