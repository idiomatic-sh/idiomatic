load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    w = select.ast("whitespace")
    return w.has(parent("list-item"), prev(["bullet-marker", "ordered-marker"])).has(char_len(w.text).is_(gt(1)))

QUERY = query(
    arm0(),
    suppress = suppress(["MD030", "list-marker-space"]),
)
