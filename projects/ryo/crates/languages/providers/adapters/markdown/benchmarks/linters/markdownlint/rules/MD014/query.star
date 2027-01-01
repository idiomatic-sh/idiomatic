load("markdown/markdownlint/directives.star", "suppress")

QUERY = query(
    select.ast("code-line", matches = r"^\s*\$\s+").has(parent(["fenced-code-block", "indented-code-block"]).no(child("code-line", matches = not_(r"^\s*$|^\s*\$\s+")))),
    suppress = suppress(["MD014", "commands-show-output"]),
)
