def owns_suite(selection: str, tool: bool) -> bool:
    return not tool and selection in ("repository-verification", "lint", "architecture-rules")
