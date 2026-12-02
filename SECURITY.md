# Security

## Threat model

The bridge exposes an OpenAI-compatible endpoint. The threat model assumes:

- The operator controls the host and trusts the admin key.
- Clients only hold API keys; they never see cookies or admin secrets.
- WorkBuddy account cookies are the crown jewels and never leave the host.

## Key handling

- API keys are stored in `keys.json` as plaintext secrets on the operator's disk.
  The web panel and CLI show the full secret exactly once at creation.
- The bridge matches incoming keys by exact comparison against the store.
- `admin_key` in `config.json` protects the admin endpoints. When left empty the
  bridge generates one at first run and prints it once to the log.
- Admin endpoints require the `X-Admin-Key` header; a missing or wrong value
  returns `401` before any other processing.

## Cookies

- Cookie files live in `cookies/` and are loaded into memory at startup.
- The cookie header is sent only to `https://www.workbuddy.ai` endpoints.
- Never commit real cookies; the example file is the only tracked template
  (`.gitignore` excludes `cookies/*.json`).

## Network

- `proxy.txt` supports one proxy per line. Proxy credentials are never printed:
  logs mask the host and hide user/password.
- The HTTP client uses a desktop browser user agent and only talks to
  `workbuddy.ai` hosts.

## Runtime notes

- The panel is served from the same binary with no external assets or CDN, so
  the admin page works fully offline.
- `keys.json` is rewritten on every mutation; keep a backup if you care about
  long-lived counters.
