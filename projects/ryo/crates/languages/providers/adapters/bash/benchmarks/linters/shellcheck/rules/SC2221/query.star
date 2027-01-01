load("bash/shellcheck/shellcheck-directives.star", "suppress")

PAT_KINDS = ["word", "string", "raw-string", "number", "concatenation"]

def arm0():
    p2 = field("value", PAT_KINDS)
    p1 = field("value", PAT_KINDS, expression_key = p2.expression_key)
    return select.ast("case-item").has(
        parent("case-statement"),
        p2,
        after("case-item").has(p1).first(),
    ).emit(p1)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2221"]),
)
