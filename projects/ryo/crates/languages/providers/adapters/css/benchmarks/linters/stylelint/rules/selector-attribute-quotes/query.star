load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    eq = prior("delim-token")
    sb = parent("simple-block")
    return select.ast(["ident-token", "number-token"]).has(eq, sb.has(ancestor("prelude"))).has(eq.text.is_("="), sb.op.is_("["))

QUERY = query(
    arm0(),
    suppress = suppress(["selector-attribute-quotes"]),
)
