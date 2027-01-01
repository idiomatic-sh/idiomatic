load("go/revive/revive-directives.star", "suppress")

def arm0():
    ret = contains("return-statement", outside = ["function-declaration", "method-declaration", "func-literal"]).no(child())
    return select.ast(["function-declaration", "method-declaration", "func-literal"]).has(
        field("result", "parameter-list").has(child("parameter-declaration").has(field("name"))),
        ret,
    ).emit(ret)

QUERY = query(
    arm0(),
    suppress = suppress(["bare-return"]),
)
