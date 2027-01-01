load("markdown/markdownlint/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", matches = r"(?:^|\s)(?:\*\*[ \t]+[^\*\n]+?\*\*|\*\*[^\*\n]+?[ \t]+\*\*|__[ \t]+[^_\n]+?__|__[^_\n]+?[ \t]+__|\*[ \t]+[^\*\n]+?\*|\*[^\*\n]+?[ \t]+\*|_[ \t]+[^_\n]+?_|_[^_\n]+?[ \t]+_)(?:$|\s|[.,;:!?])", capture = r"(\*\*[ \t]+[^\*\n]+?\*\*|\*\*[^\*\n]+?[ \t]+\*\*|__[ \t]+[^_\n]+?__|__[^_\n]+?[ \t]+__|\*[ \t]+[^\*\n]+?\*|\*[^\*\n]+?[ \t]+\*|_[ \t]+[^_\n]+?_|_[^_\n]+?[ \t]+_)"),
    suppress = suppress(["MD037", "no-space-in-emphasis"]),
)
