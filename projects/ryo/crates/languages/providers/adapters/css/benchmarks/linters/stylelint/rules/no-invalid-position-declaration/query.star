load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    a = parent("at-rule")
    return select.ast("declaration").has(parent("block").has(a.no(ancestor("qualified-rule"), ancestor("at-rule", static_name = ["mixin", "scope", "MIXIN", "SCOPE"])))).has(a.static_name.matches(r"(?i)^(?:apply|container|layer|media|starting-style|supports)$"))

QUERY = query(
    [
        arm0(),
        select.ast("qualified-rule").has(parent("stylesheet"), field("prelude", "prelude").has(child("ident-token").has(next("colon-token")).no(prior(not_(["whitespace-token", "comment"]))))).no(field("block", "block")),
    ],
    suppress = suppress(["no-invalid-position-declaration"]),
)
