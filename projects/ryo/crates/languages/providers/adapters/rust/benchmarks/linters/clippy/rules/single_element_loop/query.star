def arm0():
    it = field("iterable", "array-expr")
    return select.ast("for-expr").has(it.has(child("range-expr").has(field("start"))).no(child("semicolon")).count(field("fields"), 1), field("loop-body", "block-expr").has(child("stmt-list").has(child()).no(child(["while-expr", "for-expr"]), child("expr-stmt").has(child(["while-expr", "for-expr"])))).no(contains(["break-expr", "continue-expr", "await-expr"], outside = ["closure-expr", "fn", "for-expr", "while-expr"]))).emit(it)

def arm1():
    it = field("iterable", "ref-expr")
    return select.ast("for-expr").has(it.has(field("expr", "array-expr").has(child("range-expr").has(field("start"))).no(child("semicolon")).count(field("fields"), 1)), field("loop-body", "block-expr").has(child("stmt-list").has(child()).no(child(["while-expr", "for-expr"]), child("expr-stmt").has(child(["while-expr", "for-expr"])))).no(contains(["break-expr", "continue-expr", "await-expr"], outside = ["closure-expr", "fn", "for-expr", "while-expr"]))).emit(it)

def arm2():
    it = field("iterable", "method-call-expr")
    return select.ast("for-expr").has(it.has(field("name-ref", "name-ref").has(child("ident", matches = r"^(iter|iter_mut|into_iter)$")), field("receiver", "array-expr").has(child("range-expr").has(field("start"))).no(child("semicolon")).count(field("fields"), 1)), field("loop-body", "block-expr").has(child("stmt-list").has(child()).no(child(["while-expr", "for-expr"]), child("expr-stmt").has(child(["while-expr", "for-expr"])))).no(contains(["break-expr", "continue-expr", "await-expr"], outside = ["closure-expr", "fn", "for-expr", "while-expr"]))).emit(it)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        select.ast("for-expr").has(field("iterable", "array-expr").no(child("semicolon"), child("range-expr").has(field("start"))).count(field("fields"), 1), field("loop-body", "block-expr").has(child("stmt-list").has(child()).no(child(["while-expr", "for-expr"]), child("expr-stmt").has(child(["while-expr", "for-expr"])))).no(contains(["break-expr", "continue-expr", "await-expr"], outside = ["closure-expr", "fn", "for-expr", "while-expr"]))),
        select.ast("for-expr").has(field("iterable", "ref-expr").has(field("expr", "array-expr").no(child("semicolon"), child("range-expr").has(field("start"))).count(field("fields"), 1)), field("loop-body", "block-expr").has(child("stmt-list").has(child()).no(child(["while-expr", "for-expr"]), child("expr-stmt").has(child(["while-expr", "for-expr"])))).no(contains(["break-expr", "continue-expr", "await-expr"], outside = ["closure-expr", "fn", "for-expr", "while-expr"]))),
        select.ast("for-expr").has(field("iterable", "method-call-expr").has(field("name-ref", "name-ref").has(child("ident", matches = r"^(iter|iter_mut|into_iter)$")), field("receiver", "array-expr").no(child("semicolon"), child("range-expr").has(field("start"))).count(field("fields"), 1)), field("loop-body", "block-expr").has(child("stmt-list").has(child()).no(child(["while-expr", "for-expr"]), child("expr-stmt").has(child(["while-expr", "for-expr"])))).no(contains(["break-expr", "continue-expr", "await-expr"], outside = ["closure-expr", "fn", "for-expr", "while-expr"]))),
    ],
    suppress = suppress_scoped("clippy::single_element_loop,clippy::complexity,clippy::all"),
)
