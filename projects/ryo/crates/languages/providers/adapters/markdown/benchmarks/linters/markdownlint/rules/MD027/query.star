load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    w = child("whitespace")
    return select.ast("blockquote").no(child("indented-code-block")).has(
        w.has(prev("blockquote-marker"))
    ).has(char_len(w.text).is_(gt(1))).emit(w)

QUERY = query(
    arm0(),
    suppress = suppress(["MD027", "no-multiple-space-blockquote"]),
)
