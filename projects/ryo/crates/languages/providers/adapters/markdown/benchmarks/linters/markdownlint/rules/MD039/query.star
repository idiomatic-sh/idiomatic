load("markdown/markdownlint/directives.star", "suppress")

QUERY = query(
    [
        select.ast("link-label", matches = r"^\[\s+.*\S", capture = r"^(\[\s+)").has(parent("link")),
        select.ast("link-label", matches = r"\S.*\s+\]$", capture = r"(\s+\])$").has(parent("link")),
    ],
    suppress = suppress(["MD039", "no-space-in-links"]),
)
