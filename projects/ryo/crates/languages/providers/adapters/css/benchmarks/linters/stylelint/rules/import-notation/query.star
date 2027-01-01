load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    r = parent("at-rule")
    return select.ast("string-token").has(parent("prelude").has(r)).no(prior(["string-token", "url-token", "ident-token"])).has(r.static_name.matches(r"(?i)^import$"))

QUERY = query(
    arm0(),
    suppress = suppress(["import-notation"]),
)
