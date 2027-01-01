load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    i = field("id", "identifier")
    n = child("keyword", text = "new")
    r = field("type-name", "identifier")
    return select.ast("ts-interface-declaration").has(i, field("body", "ts-interface-body").has(field("body", "ts-construct-signature-declaration").has(n.first(), contains("ts-type-reference").has(r)))).has(i.text.is_(r.text)).emit(n)

def arm1():
    n = field("key", "identifier", text = "constructor")
    return select.ast("ts-method-signature").has(n).emit(n)

def arm2():
    n = field("key", "identifier", text = "new")
    return select.ast("method-definition").has(n, field("value", "ts-empty-body-function-expression")).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["no-misused-new"]),
)
