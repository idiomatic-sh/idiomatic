load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    id = select.ast("ident-token")
    r = parent("at-rule")
    return id.has(parent("prelude").has(r)).has(r.static_name.matches(r"(?i)^media$"), id.static_name.matches(r"(?i)^(?:aural|braille|embossed|handheld|projection|speech|tty|tv)$"))

QUERY = query(
    arm0(),
    suppress = suppress(["media-type-no-deprecated"]),
)
