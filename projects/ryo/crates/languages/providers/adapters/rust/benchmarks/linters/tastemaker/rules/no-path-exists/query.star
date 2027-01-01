def arm0():
    nr = field("name-ref", "name-ref", text = ["exists", "try_exists"])
    return select.ast("method-call-expr").has(nr, field("arg-list", "arg-list").no(field("args"))).emit(nr)

def arm1():
    nr = field("name-ref", "name-ref", text = ["exists", "try_exists"])
    return select.ast("path").has(field("segment", "path-segment").has(nr), field("qualifier", "path").has(field("segment", "path-segment").has(field("name-ref", "name-ref", text = ["Path", "PathBuf", "fs"])))).emit(nr)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
