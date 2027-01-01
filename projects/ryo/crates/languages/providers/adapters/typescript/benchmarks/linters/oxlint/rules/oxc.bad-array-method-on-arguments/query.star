load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    p = field("property", ["literal", "template-literal"])
    return select.ast("member-expression").has(field("object", "identifier", through = ("ts-as-expression", "expression"), text = "arguments"), parent("call-expression"), p).has(p.string_decoded.is_(["map", "forEach", "filter", "some", "every", "find", "findIndex", "reduce", "reduceRight", "slice", "indexOf", "includes", "sort", "splice", "push", "pop", "concat", "reverse", "join", "flat", "flatMap", "at"]))

QUERY = query(
    [
        select.ast("member-expression").has(field("object", "identifier", through = ("ts-as-expression", "expression"), text = "arguments"), parent("call-expression").count(child("punctuator", text = "("), 1), child("punctuator", text = [".", "?."]), field("property", "identifier", text = ["map", "forEach", "filter", "some", "every", "find", "findIndex", "reduce", "reduceRight", "slice", "indexOf", "includes", "sort", "splice", "push", "pop", "concat", "reverse", "join", "flat", "flatMap", "at"])),
        arm0(),
    ],
    suppress = suppress(["bad-array-method-on-arguments"]),
)
