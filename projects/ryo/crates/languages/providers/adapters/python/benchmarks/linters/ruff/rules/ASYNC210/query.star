load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f, nearest(["async-function-def", "function-def", "class-def", "lambda"]).has(child("name-token", text = "async"))).has(f.qualified_name.is_(["urllib.request.urlopen", "urllib3.request", "httpx.request", "httpx.get", "httpx.post", "httpx.delete", "httpx.patch", "httpx.put", "httpx.head", "httpx.connect", "httpx.options", "httpx.trace", "requests.request", "requests.get", "requests.post", "requests.delete", "requests.patch", "requests.put", "requests.head", "requests.connect", "requests.options", "requests.trace"])).emit(f)

QUERY = query(
    arm0(),
    suppress = suppress(["ASYNC210"]),
)
