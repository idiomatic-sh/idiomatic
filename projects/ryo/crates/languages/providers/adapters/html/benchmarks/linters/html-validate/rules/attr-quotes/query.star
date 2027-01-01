load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(a.string_raw.is_(1))

def arm1():
    a = select.ast("attribute", ends_with = "'")
    return a.has(a.string_raw.is_(0), a.string_decoded.matches(not_(r"\x22")))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["attr-quotes"]),
)
