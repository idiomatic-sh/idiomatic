load("markdown/markdownlint/directives.star", "suppress")

QUERY = query(
    select.ast("fenced-code-block").no(child("info-string")),
    suppress = suppress(["MD040", "fenced-code-language"]),
)
