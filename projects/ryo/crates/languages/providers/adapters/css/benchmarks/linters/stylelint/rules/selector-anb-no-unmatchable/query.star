load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    f = select.ast("function")
    c = prev("colon-token")
    n = child("number-token")
    return f.has(c, ancestor("prelude").has(parent("qualified-rule")), n.has(prior("function-token"))).has(f.static_name.matches(r"(?i)^(?:nth-child|nth-last-child|nth-of-type|nth-last-of-type|nth-column|nth-last-column)$"), n.numeric_value.is_(0)).emit(c).span(c, f)

def arm1():
    f = select.ast("function")
    c = prev("colon-token")
    d = child("dimension-token")
    return f.has(c, ancestor("prelude").has(parent("qualified-rule")), d.has(prior("function-token"))).no(child("number-token")).has(f.static_name.matches(r"(?i)^(?:nth-child|nth-last-child|nth-of-type|nth-last-of-type|nth-column|nth-last-column)$"), d.numeric_value.is_(0), d.numeric_suffix.matches(r"(?i)^n(?:-0+)?$")).emit(c).span(c, f)

def arm2():
    f = select.ast("function")
    c = prev("colon-token")
    d = child("dimension-token")
    b = child("number-token")
    return f.has(c, ancestor("prelude").has(parent("qualified-rule")), d.has(prior("function-token")).first(), b).has(f.static_name.matches(r"(?i)^(?:nth-child|nth-last-child|nth-of-type|nth-last-of-type|nth-column|nth-last-column)$"), d.numeric_value.is_(0), d.numeric_suffix.matches(r"(?i)^n$"), b.numeric_value.is_(0)).emit(c).span(c, f)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["selector-anb-no-unmatchable"]),
)
