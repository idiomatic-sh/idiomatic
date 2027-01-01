load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    d1 = select.ast("delim-token", text = "/")
    d2 = next("delim-token")
    return d1.has(parent("prelude").has(parent("qualified-rule")), d2).no(prior(not_(["whitespace-token", "comment"]))).has(d2.text.is_("/")).span(d1, d2)

def arm1():
    d1 = select.ast("delim-token", text = "/")
    d2 = next("delim-token")
    return d1.has(parent("prelude").has(parent("qualified-rule")), prior("comma-token"), d2).has(d2.text.is_("/")).span(d1, d2)

def arm2():
    d1 = select.ast("delim-token", text = "/")
    d2 = next("delim-token")
    return d1.has(parent("block"), d2.has(next("ident-token").has(next("colon-token")))).has(d2.text.is_("/")).span(d1, d2)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["no-invalid-double-slash-comments"]),
)
