load("markdown/markdownlint/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", matches = r"(?:^|[^\\])\([^()\n]+\)\[[^\]^\n][^\]\n]*\](?:$|[^(])", capture = r"(\([^()\n]+\)\[[^\]^\n][^\]\n]*\])").no(ancestor("link")),
    suppress = suppress(["MD011", "no-reversed-links"]),
)
