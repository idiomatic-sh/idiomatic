load("go/revive/revive-directives.star", "suppress")

def arm0():
    fn = field("function", "selector-expression")
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = ["Exit", "Fatal", "Fatalf", "Fatalln", "Panic", "Panicf", "Panicln"]))).no(ancestor("function-declaration").has(field("name", "identifier", text = ["main", "init"]))).has(fn.qualified_name.is_(["os.Exit", "syscall.Exit", "log.Fatal", "log.Fatalf", "log.Fatalln", "log.Panic", "log.Panicf", "log.Panicln"]))

QUERY = query(
    arm0(),
    suppress = suppress(["deep-exit"]),
)
