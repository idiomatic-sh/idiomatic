load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    r = select.ast("at-rule")
    return r.has(after().first(), r.static_name.matches(r"(?i)^charset$"))

def arm1():
    r = select.ast("at-rule")
    s = child("string-token")
    return r.has(field("prelude", "prelude").has(s), r.static_name.matches(r"(?i)^charset$")).has(s.text.starts_with("'"))

def arm2():
    kw = prior("at-keyword-token")
    return select.ast("string-token", starts_with = "'").has(kw, parent("stylesheet")).has(kw.static_name.matches(r"(?i)^charset$")).emit(kw)

QUERY = query(
    [arm0(), arm1(), arm2()],
    suppress = suppress(["at-charset-rule-no-invalid"]),
)
