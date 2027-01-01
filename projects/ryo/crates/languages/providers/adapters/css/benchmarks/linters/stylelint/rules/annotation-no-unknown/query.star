load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    ann = select.ast("ident-token")
    return ann.has(prior("delim-token", text = "!"), parent("declaration")).has(ann.static_name.matches(not_(r"(?i)^important$")))

QUERY = query(
    arm0(),
    suppress = suppress(["annotation-no-unknown"]),
)
