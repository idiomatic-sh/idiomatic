load("go/revive/revive-directives.star", "suppress")

def arm0():
    alt = field("alternative", "block")
    return select.ast("if-statement").has(field("consequence", "block").has(child("statement-list").has(child(["break-statement", "continue-statement", "goto-statement"]).last())), alt).emit(alt)

def arm1():
    alt = field("alternative", "block")
    return select.ast("if-statement").has(field("consequence", "block").has(child("statement-list").has(child("expression-statement").has(child("call-expression").has(field("function", "identifier", text = "panic", binding_state = "builtin"))).last())), alt).emit(alt)

def arm2():
    alt = field("alternative", "block")
    return select.ast("if-statement").has(field("consequence", "block").has(child("statement-list").has(child("expression-statement").has(child("call-expression").has(field("function", "selector-expression", qualified_name = ["os.Exit", "log.Fatal", "log.Fatalf", "log.Fatalln"]).has(field("field", "field-identifier", text = ["Exit", "Fatal", "Fatalf", "Fatalln"])))).last())), alt).emit(alt)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["superfluous-else"]),
)
