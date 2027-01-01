load("go/revive/revive-directives.star", "suppress")

def arm0():
    lb = child("lbrace")
    rb = child("rbrace")
    return select.ast(["expression-switch-statement", "type-switch-statement"]).has(lb.first(), rb.last()).no(child("default-case")).count(child(["expression-case", "type-case"]), 1).emit(lb).span(lb, rb)

QUERY = query(
    [
        select.ast("return-statement").has(parent("statement-list").has(parent("block").has(parent(["function-declaration", "method-declaration"]).no(field("result"))))).no(child(), before()),
        select.ast("break-statement").has(parent("statement-list").has(parent(["expression-case", "type-case", "default-case", "communication-case"]))).no(child(), before()),
        arm0(),
    ],
    suppress = suppress(["unnecessary-stmt"]),
)
