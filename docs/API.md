# API Reference

## Base URL

All endpoints are served on the configured port (default `8080`).

## Authentication

API keys are passed as a Bearer token:

```
Authorization: Bearer wb_xxx...xxxx
```

Missing or invalid keys return `401`. Revoked keys return `403`.

## Endpoints

### `GET /v1/models`

Lists every model available on the WorkBuddy account (free and paid).

```json
{
  "object": "list",
  "data": [
    {
      "id": "deepseek-v4.1-flash",
      "object": "model",
      "owned_by": "workbuddy",
      "credits": "x0.00",
      "supports_tool_call": true,
      "supports_images": false,
      "max_input_tokens": 200000
    }
  ]
}
```

### `POST /v1/chat/completions`

OpenAI-compatible chat completion. Supports both `"stream": false` and `"stream": true`.

Request body:

```json
{
  "model": "deepseek-v4.1-flash",
  "messages": [
    { "role": "system", "content": "You are a helpful assistant." },
    { "role": "user", "content": "List the files in /workspace" }
  ],
  "stream": false
}
```

Non-streaming returns a standard `chat.completion` object. Streaming returns
SSE chunks (`chat.completion.chunk`) ending with `[DONE]`.

The underlying WorkBuddy session is created per request and deleted after the
reply (when `delete_session` is enabled), so every request starts from a clean
workspace.

## Errors

- `400 invalid_request`: malformed body or empty prompt
- `401 unauthorized`: missing or invalid API key
- `402 insufficient_quota`: request or token quota exhausted
- `403 forbidden`: key revoked
- `429 rate_limit_exceeded`: over the per-minute request limit
- `502 upstream_error`: WorkBuddy refused the request

Quota is enforced lazily: counters reset automatically on the configured cycle
(`daily` / `weekly` / `monthly`) without a background timer.

## Admin API

Protected by the `X-Admin-Key` header (value from `admin_key` in `config.json`).

- `GET /admin/keys`: list all keys with usage
- `POST /admin/keys`: create a key
- `PUT /admin/keys/{id}`: set status (`active` / `revoked`)
- `DELETE /admin/keys/{id}`: delete a key
- `POST /admin/keys/{id}/topup`: add tokens to a key
- `POST /admin/keys/{id}/reset`: zero the usage counters
