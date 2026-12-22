# Redact command output before provider calls

bash-ai sends a bounded tail of command output to the provider for debriefs. We mask `Bearer ...`, `gsk-...`, `sk-...`, and `KEY=value` patterns before the call because error output often contains API keys and tokens. Redaction lowers the context sent to the model, and we accept that trade-off to keep secrets out of external requests.
