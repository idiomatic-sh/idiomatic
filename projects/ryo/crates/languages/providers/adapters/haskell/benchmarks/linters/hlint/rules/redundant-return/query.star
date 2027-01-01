load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    b = field("statement", "bind")
    bound = field("pattern", "variable")
    s = field("statement", "exp")
    used = field("argument", "variable")
    return select.ast("do").has(b.has(bound), s.has(child("apply").has(field("function", "variable", qualified_name = "Prelude.return"), used)).last()).has(b.field_index.is_((s.field_index - 1)), bound.binding_id.is_(used.binding_id), bound.binding_reads.is_(1))

QUERY = query(
    arm0(),
    suppress = suppress(["Redundant return"]),
)
