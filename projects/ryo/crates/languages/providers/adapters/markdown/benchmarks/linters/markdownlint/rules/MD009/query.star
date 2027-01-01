load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    l = select.line(outside = ["fenced-code-block", "indented-code-block"], matches = r"[ \t]+$")
    return l.has(l.text.matches(not_(r"(?:^|[^ \t])  $")))

QUERY = query(
    arm0(),
    suppress = suppress(["MD009", "no-trailing-spaces"]),
)
