load("markdown/markdownlint/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", matches = r"(?:https?|ftp)://[^\s<>\x22'`)]+", capture = r"((?:https?|ftp)://[^\s<>\x22'`)]+)").no(ancestor("link"), ancestor("image")),
    suppress = suppress(["MD034", "no-bare-urls"]),
)
