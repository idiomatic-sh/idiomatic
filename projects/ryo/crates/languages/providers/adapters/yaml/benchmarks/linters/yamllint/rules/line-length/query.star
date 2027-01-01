load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    l = select.line(matches = not_(r"^ *(?:#+(?:.[^ ]*)?|-.[^ ]*|[^ #-][^ ]*)$"))
    return l.has(char_len(l.text).is_(gt(80)))

QUERY = query(
    arm0(),
    suppress = suppress(["line-length"]),
)
