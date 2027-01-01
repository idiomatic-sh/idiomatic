load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("property", "identifier", text = ["map", "forEach", "some", "every", "reduce", "reduceRight", "filter", "flatMap"])
    return select.ast("call-expression").has(field("arguments", ["arrow-function-expression", "function-expression"]).count(after(), 1), field("callee", "member-expression").has(field("object", ["new-expression", "call-expression"]).has(field("callee", "identifier", through = ("ts-as-expression", "expression"), text = "Array"), field("arguments", "literal").has(child("numeric", matches = not_(r"n$")))).count(field("arguments"), 1), n).no(child("punctuator", text = "("))).count(child("punctuator", text = "("), 1).emit(n)

def arm1():
    n = field("property", ["literal", "template-literal"])
    return select.ast("call-expression").has(field("arguments", ["arrow-function-expression", "function-expression"]).count(after(), 1), field("callee", "member-expression").has(field("object", ["new-expression", "call-expression"]).has(field("callee", "identifier", through = ("ts-as-expression", "expression"), text = "Array"), field("arguments", "literal").has(child("numeric", matches = not_(r"n$")))).count(field("arguments"), 1), n)).count(child("punctuator", text = "("), 1).has(n.string_decoded.is_(["map", "forEach", "some", "every", "reduce", "reduceRight", "filter", "flatMap"])).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["uninvoked-array-callback"]),
)
