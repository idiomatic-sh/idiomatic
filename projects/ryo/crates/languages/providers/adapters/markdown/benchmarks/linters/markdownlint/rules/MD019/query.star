load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    w = select.ast("whitespace")
    return w.has(parent("heading", tag = "atx-open"), prev("atx-open")).has(char_len(w.text).is_(gt(1)))

QUERY = query(
    arm0(),
    suppress = suppress(["MD019", "no-multiple-space-atx"]),
)
