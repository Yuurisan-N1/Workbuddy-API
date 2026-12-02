# UPSTREAM.md: WorkBuddy ACP protocol notes

Reverse-engineered from a live browser session (`wb.har`) and verified against
the live service on 2026-12-01. All credentials redacted.

## Accounts & sessions

- Cookie header from `cookies/*.json` authenticates the console endpoints:
  - `POST https://www.workbuddy.ai/console/as/conversations/`: create
  - `POST https://www.workbuddy.ai/console/as/conversations/{id}/delete`: delete
  - `GET  https://www.workbuddy.ai/console/enterprises/personal/models`: model list
- The create-conversation reply contains a `data.session` object:
  - `link`: sandbox WebSocket/SSE endpoint for the ACP connection
  - `token`: short-lived Bearer JWT for the sandbox (388 chars)
  - `sessionId`: conversation/session id (used again in ACP methods)

## ACP handshake (order matters)

1. `GET {link}/acp` with `Authorization: Bearer <token>` and
   `x-teams-mode: true`. This is a long-lived SSE stream. The response headers
   expose `acp-connection-id` (via `access-control-expose-headers:
   Acp-Connection-Id`). **Do not wait for body data before step 2.**
2. `POST {link}/acp` with `acp-connection-id` + `x-teams-mode: true`, JSON-RPC:
   - `initialize`: protocolVersion 1, client capabilities
   - `session/new`: cwd `/workspace`
   - `session/set_mode`: modeId `default`
   - `session/set_model`: modelId from the request
   - `session/prompt`: the actual prompt
3. Replies flow over the open SSE stream from step 1. Finish with
   `DELETE {link}/acp` (expect 204), then delete the conversation.

## IDs (critical)

- `conversationRequestId` must be a **lowercase UUIDv7 encoded as 32 hex
  characters, no dashes**: e.g. `01a231253b447019994de7dffefc2f8a`.
- `clientMessageId` is a normal UUIDv7 with dashes.
- `conversationId` in prompt metadata = the session id.
- Both `traceId` and `requestId` are UUIDv4.

## Prompt payload essentials

The `session/prompt` method carries rich `_meta`:

```json
{
  "jsonrpc": "2.0", "id": "4",
  "method": "session/prompt",
  "params": {
    "sessionId": "...",
    "prompt": [{"type": "text", "text": "...", "_meta": {"codebuddy.ai": {"mode": "craft", "model": "..."}}}],
    "_meta": {
      "codebuddy.ai": {
        "extra": {"sourceContentBlocks": [{"type": "text", "text": "..."}]},
        "skillRecommend": {"inputAttemptId": "", "recommendId": "", "skillId": "", "expertId": "", "skillCount": 0, "totalCount": 0},
        "traceparent": "00-{traceId}-0332d9008407cccf-01",
        "colorScheme": "light", "traceId": "...", "requestId": "...",
        "promptRequestId": "...", "clientSendTime": 0,
        "conversationId": "...", "model": "...", "mode": "craft",
        "requestModelId": "...", "expertId": ""
      },
      "codebuddy.ai/conversationRequestId": "32hex-no-dash",
      "codebuddy.ai/clientMessageId": "uuidv7-with-dash",
      "codebuddy.ai/requestId": "32hex-no-dash",
      "codebuddy.ai/traceId": "uuidv4",
      "codebuddy.ai/latencyMetadata": {"session_id": "...", "session_start_time": 0}
    }
  }
}
```

## SSE event stream

Each event is `event: message` + `data: {jsonrpc...}`. Inside `params.update`:

- `agent_thought_chunk`: reasoning text (`content.text`)
- `agent_message_chunk`: answer text (`content.text`)
- `tool_call`: `title` = tool name, `status: "pending"`, `toolCallId`
- `tool_call_update`: streaming JSON args then the result (`content[]` text)
- `session/endTurn`: turn finished
- `usage_update`: token debit, appears multiple times

## Models

`GET console/enterprises/personal/models` returns ~27 models. Free models:
`deepseek-v4.1-flash` (x0.00), `hy4flash-free` (x0.00). Paid examples:
`hy4flash` x0.03, `auto` x0.15, `glm-5.4` x0.69, `gpt-6.2-sol` x1.09,
`gpt-6.2-astra` x4.34, `gpt-6-luna` x0.07, `glm-5.3-flash` x0.08,
`minimax-m3.1-flash` x0.08, `gpt-6.1-terra` x0.54, `gpt-5.6-luna` x0.14,
`kimi-k3.1-pro` x0.97, `grok-4.7` x1.90. All support tool calls.

## Pitfalls

- Auth error `12801:鉴权失败` = the Authorization header was stripped; always
  send the sandbox Bearer token, cookies alone are not enough for the sandbox.
- `connection not found` = the `acp-connection-id` from the GET handshake is
  missing or the POST went out before the GET response arrived.
- `conversationRequestId must be a lowercase UUIDv7...` = wrong id format
  (dashes present, or not 32 hex lowercase).
- The GET stream never ends; consume it in a background task.
