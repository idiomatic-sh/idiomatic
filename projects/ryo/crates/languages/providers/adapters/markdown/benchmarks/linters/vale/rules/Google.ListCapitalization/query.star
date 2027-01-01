load("markdown/vale/directives.star", "suppress")

def arm0():
    t = child("text")
    return select.ast("list-item").has(t.has(t.static_name.matches(r"\A[a-z][a-z0-9_-]*(?:[^\w-]|$)")).no(after())).emit(t)

def arm1():
    t = child("text")
    return select.ast("list-item").has(child("paragraph").has(t.has(t.static_name.matches(r"\A[a-z][a-z0-9_-]*(?:[^\w-]|$)")).no(after())).no(after())).emit(t)

def arm2():
    t = child("text")
    return select.ast("list-item").has(child("strong").has(t.has(t.static_name.matches(r"\A[a-z][a-z0-9_-]*(?:[^\w-]|$)")).no(after())).no(after())).emit(t)

def arm3():
    t = child("text")
    return select.ast("list-item").has(child("emphasis").has(t.has(t.static_name.matches(r"\A[a-z][a-z0-9_-]*(?:[^\w-]|$)")).no(after())).no(after())).emit(t)

def arm4():
    t = child("text")
    return select.ast("list-item").has(child("link").has(t.has(t.static_name.matches(r"\A[a-z][a-z0-9_-]*(?:[^\w-]|$)")).no(after())).no(after())).emit(t)

def arm5():
    t = child("text")
    return select.ast("list-item").has(child("paragraph").has(child("strong").has(t.has(t.static_name.matches(r"\A[a-z][a-z0-9_-]*(?:[^\w-]|$)")).no(after())).no(after())).no(after())).emit(t)

def arm6():
    t = child("text")
    return select.ast("list-item").has(child("paragraph").has(child("emphasis").has(t.has(t.static_name.matches(r"\A[a-z][a-z0-9_-]*(?:[^\w-]|$)")).no(after())).no(after())).no(after())).emit(t)

def arm7():
    t = child("text")
    return select.ast("list-item").has(child("paragraph").has(child("link").has(t.has(t.static_name.matches(r"\A[a-z][a-z0-9_-]*(?:[^\w-]|$)")).no(after())).no(after())).no(after())).emit(t)

def arm8():
    t = child("text")
    return select.ast("list-item").has(t.has(after("task-marker").last())).has(t.static_name.matches(r"\A\s*[a-z][a-z0-9_-]*(?:[^\w-]|$)")).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
    ],
    suppress = suppress(["Google.ListCapitalization"]),
)
