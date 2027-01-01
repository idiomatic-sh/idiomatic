load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    w = select.ast("whitespace")
    return w.has(parent("heading", tag = "atx-close"), prev("atx-open")).has(char_len(w.text).is_(gt(1)))

def arm1():
    w = select.ast("whitespace")
    return w.has(parent("heading", tag = "atx-close"), next("atx-close")).has(char_len(w.text).is_(gt(1)))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["MD021", "no-multiple-space-closed-atx"]),
)
