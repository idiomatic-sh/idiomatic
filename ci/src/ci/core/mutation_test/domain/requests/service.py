import re


def owns_suite(selection: str, tool: bool) -> bool:
    return tool and re.fullmatch(r"mutations/[a-zA-Z0-9_-]+", selection) is not None
