#!/usr/bin/env python3

import json
import sys
import uuid

from curl_cffi import requests as cr

IMPERSONATE = "chrome150"
DEFAULT_UA = (
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36"
)


def emit(payload):
    sys.stdout.write(json.dumps(payload) + "\n")
    sys.stdout.flush()


def build_headers(raw):
    headers = dict(raw or {})
    headers.setdefault("accept", "application/json")
    headers.setdefault("referer", "https://www.workbuddy.ai/app")
    headers.setdefault("user-agent", DEFAULT_UA)
    headers.setdefault("x-request-id", uuid.uuid4().hex)
    headers.setdefault("origin", "https://www.workbuddy.ai")
    return headers


def run_request(req):
    headers = build_headers(req.get("headers"))
    body = req.get("body")
    response = cr.request(
        req.get("method", "GET").upper(),
        req["url"],
        headers=headers,
        data=body if body is None else body.encode("utf-8"),
        timeout=req.get("timeout", 120),
        impersonate=IMPERSONATE,
    )
    emit(
        {
            "status": response.status_code,
            "headers": {k.lower(): v for k, v in response.headers.items()},
            "body": response.text,
        }
    )


def run_stream(req):
    headers = build_headers(req.get("headers"))
    body = req.get("body")
    session = cr.Session(impersonate=IMPERSONATE)
    response = session.request(
        req.get("method", "GET").upper(),
        req["url"],
        headers=headers,
        data=body if body is None else body.encode("utf-8"),
        timeout=req.get("timeout", 600),
        stream=True,
    )
    emit(
        {
            "status": response.status_code,
            "headers": {k.lower(): v for k, v in response.headers.items()},
        }
    )
    try:
        for chunk in response.iter_content(chunk_size=2048):
            if chunk:
                emit({"chunk": chunk.decode("utf-8", "replace")})
    except Exception as err:
        emit({"error": f"{type(err).__name__}: {err}"})
    emit({"done": True})


def main():
    raw = sys.stdin.read()
    if not raw.strip():
        emit({"error": "no request payload was provided"})
        return
    try:
        req = json.loads(raw)
    except json.JSONDecodeError as err:
        emit({"error": f"request payload is not valid JSON: {err}"})
        return
    try:
        if req.get("mode", "request") == "stream":
            run_stream(req)
        else:
            run_request(req)
    except Exception as err:
        emit({"error": f"{type(err).__name__}: {err}"})


if __name__ == "__main__":
    main()
