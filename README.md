<div align="center">

<img width="100%" alt="header" src="https://capsule-render.vercel.app/api?type=waving&height=210&text=WorkBuddy%20Bridge%20Bot&fontAlign=50&fontAlignY=36&fontSize=56&desc=OpenAI-Compatible%20Bridge%20for%20WorkBuddy%20AI%20%7C%20Admin%20Key%20Management&descAlign=50&descAlignY=58"/>

<img alt="typing" src="https://readme-typing-svg.demolab.com?font=Inter&size=18&duration=3000&pause=650&center=true&vCenter=true&width=900&lines=OAuth+Login+%7C+Multi-Account+Pool;OpenAI-Compatible+%2Fv1%2Fchat%2Fcompletions;Sticky+%7C+Round-Robin+%7C+Off+Rotation;Admin+Key+Management+%7C+Quota+and+RPM;Streaming+%7C+Tool+Call+%7C+Image+Input;Systemd+Service+%7C+Web+UI"/>

<p>
  <img alt="rust" src="https://img.shields.io/badge/Rust-2021-f74c00?logo=rust&logoColor=white"/>
  <img alt="api" src="https://img.shields.io/badge/API-OpenAI%20Compatible-111111"/>
  <img alt="platform" src="https://img.shields.io/badge/Platform-WorkBuddy%20AI-111111"/>
  <img alt="build" src="https://github.com/Yuurisan-N1/Workbuddy-API/actions/workflows/build.yml/badge.svg"/>
  <img alt="author" src="https://img.shields.io/badge/by-Yuurisandesu-111111"/>
</p>

<p>
  <b>WorkBuddy Bridge</b> is a local OpenAI-compatible HTTP bridge for WorkBuddy AI.<br/>
  It holds a pool of WorkBuddy accounts logged in via OAuth, exposes a local HTTP server on port 8080 that accepts <code>/v1/chat/completions</code> and <code>/v1/models</code> requests in the OpenAI format, and distributes every incoming request across the account pool using sticky, round-robin, or fixed routing. Access is gated by API keys managed through a built-in admin API and a web UI, each with configurable token quotas, request quotas, and per-minute rate limits.<br/>
  Built and distributed by <b>Yuurisandesu</b>.
</p>

</div>

---

## Table of Contents

- [Requirements](#requirements)
- [Installation](#installation)
- [Configuration](#configuration)
- [Adding Accounts](#adding-accounts)
- [Running the Bridge](#running-the-bridge)
- [Run Modes](#run-modes)
- [Managing API Keys](#managing-api-keys)
- [Connecting a Client](#connecting-a-client)
- [Running as a Service](#running-as-a-service)
- [Features](#features)
- [File Structure](#file-structure)
- [Disclaimer](#disclaimer)

---

## Requirements

- Rust stable toolchain (install from [rustup.rs](https://rustup.rs))
- Python 3.12 or later with `curl_cffi` installed
- Git

---

## Installation

### Install Rust

**Linux / macOS:**

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env
```

Verify:

```bash
rustc --version
```

**Windows:**

Download and run the installer from https://rustup.rs, then reopen the terminal and verify:

```cmd
rustc --version
```

**Termux (Android):**

```bash
pkg update && pkg install proot-distro
proot-distro install ubuntu
proot-distro login ubuntu
```

Then inside Ubuntu:

```bash
apt update && apt install -y curl git build-essential pkg-config libssl-dev python3 python3-pip
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env
```

### Install Python dependency

```bash
pip install curl_cffi
```

---

### Clone and Build

**Clone the repository:**

```bash
git clone https://github.com/Yuurisan-N1/Workbuddy-API.git
cd Workbuddy-API
```

**Build the release binary:**

```bash
./run.sh build
```

---

## Configuration

The bridge reads `config.json` on startup. If the file is missing it is created automatically with the defaults below.

```json
{
  "settings": {
    "sleep_seconds": 3600
  },
  "bridge": {
    "port": 8080,
    "rotation": "sticky",
    "delete_session": true,
    "session_reuse": false,
    "round_robin_proxy": false
  },
  "admin_key": "1111111"
}
```

| Key | Default | Description |
|---|---|---|
| `bridge.port` | `8080` | Port the bridge listens on |
| `bridge.rotation` | `sticky` | Account rotation mode: `sticky`, `round-robin`, or `off` |
| `bridge.delete_session` | `true` | Delete the WorkBuddy session after each reply so the next request starts clean |
| `bridge.session_reuse` | `false` | Reuse an existing session across requests instead of creating a new one each time |
| `bridge.round_robin_proxy` | `false` | Rotate proxies in round-robin order across requests |
| `admin_key` | `1111111` | Secret header value for the admin API and admin web UI. Change this before exposing the bridge |

### Proxy (proxy.txt)

Fill `proxy.txt` with proxies, one per line (optional, leave empty to connect directly):

```
http://user:pass@host:port
socks5://user:pass@host:port
```

---

## Adding Accounts

Each WorkBuddy account must be added by logging in through a browser OAuth flow. The bridge handles both steps.

**Step 1 Generate a login link:**

```bash
./run.sh login
```

The bridge prints a URL. Open it in any browser and approve the WorkBuddy login.

**Step 2 Poll for the session after the browser login is done:**

```bash
./run.sh login-poll
```

The account is saved to `cookies/` and joins the pool the next time the bridge starts. Repeat both steps for every account.

---

## Running the Bridge

Make `run.sh` executable first (Linux / macOS):

```bash
chmod +x run.sh
```

Then choose a mode:

```bash
./run.sh run          # build if needed and start the bridge in foreground
./run.sh bg           # build if needed and run in background, logs to bridge.log
./run.sh screen       # build if needed and run in a detached screen session
./run.sh stop         # stop the background or screen session
./run.sh login        # generate an OAuth login link for a new account
./run.sh login-poll   # save the account after the browser login is done
./run.sh probe        # list the keys in keys.json without starting the bridge
./run.sh build        # build only, do not run
```

For background mode, tail the log anytime:

```bash
tail -f bridge.log
```

For screen mode, attach anytime:

```bash
screen -r workbuddybridge
```

Press `Ctrl+C` once to stop the bridge cleanly when running in foreground.

### Manual run

```bash
# Linux / macOS
./target/release/workbuddybridge-bot run

# Windows
.\target\release\workbuddybridge-bot.exe run
```

---

## Run Modes

| Mode | Command | Description |
|---|---|---|
| run | `./run.sh run` | Start the bridge in foreground |
| bg | `./run.sh bg` | Start the bridge in background with log file |
| screen | `./run.sh screen` | Start the bridge in a detached screen session |
| login | `./run.sh login` | Generate an OAuth login link for a new account |
| login-poll | `./run.sh login-poll` | Save the account after the browser login is done |
| probe | `./run.sh probe` | List the keys in keys.json |
| stop | `./run.sh stop` | Stop background or screen session |
| build | `./run.sh build` | Build only |

---

## Managing API Keys

API keys are managed through the CLI or the admin REST API. All CLI commands use `./run.sh keys`.

**Create a key:**

```bash
./run.sh keys add --name client-one
./run.sh keys add --name client-two --tokens 100000 --requests 500 --rpm 10
./run.sh keys add --name daily-key --tokens 50000 --reset daily --reset-time 03:00
```

| Flag | Default | Description |
|---|---|---|
| `--name` | required | Label for the key |
| `--tokens` | `unlimited` | Token quota before the key is exhausted |
| `--requests` | `unlimited` | Request quota before the key is exhausted |
| `--rpm` | `0` (unlimited) | Per-minute request limit |
| `--reset` | `none` | Quota reset cycle: `none`, `daily`, `weekly`, or `monthly` |
| `--reset-time` | `03:00` | Local time at which the quota resets |

**List keys:**

```bash
./run.sh keys list
```

**Revoke or delete a key:**

```bash
./run.sh keys revoke <id>
./run.sh keys delete <id>
```

**Top up a key's token quota:**

```bash
./run.sh keys topup <id> --tokens 50000
```

**Reset a key's usage counters:**

```bash
./run.sh keys reset <id>
```

Keys are stored in `keys.json`. The same operations are also available through the admin REST API and the web UI.

---

## Connecting a Client

Point any OpenAI-compatible client at:

```
Base URL : http://127.0.0.1:8080/v1
API Key  : the key secret from ./run.sh keys list
Model    : any model id from /v1/models
```

**curl example:**

```bash
curl http://127.0.0.1:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer wb_yourkeyhere" \
  -d '{
    "model": "deepseek-v4.1-flash",
    "messages": [{"role": "user", "content": "Hello"}]
  }'
```

**curl streaming example:**

```bash
curl http://127.0.0.1:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer wb_yourkeyhere" \
  -d '{
    "model": "deepseek-v4.1-flash",
    "stream": true,
    "messages": [{"role": "user", "content": "Hello"}]
  }'
```

For the full API reference including admin endpoints and error codes see [docs/API.md](docs/API.md).

---

## Running as a Service

A systemd unit file is included for persistent deployment on Linux.

**Copy the files to the deployment path:**

```bash
sudo mkdir -p ~/workbuddybridge
sudo cp -r . ~/workbuddybridge
```

**Install and start the service:**

```bash
cp workbuddybridge.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable workbuddybridge
systemctl --user start workbuddybridge
```

**Check status and tail the log:**

```bash
systemctl --user status workbuddybridge
journalctl --user -u workbuddybridge -f
```

---

## Features

### OAuth Account Pool
WorkBuddy accounts are added through a two-step browser OAuth flow. Any number of accounts can be in the pool. The bridge loads all saved accounts from `cookies/` on startup and distributes requests across them.

### Account Rotation
Incoming requests are distributed across the pool in one of three modes set by `bridge.rotation` in `config.json`. Sticky assigns an account to a client and keeps it for subsequent requests from the same client. Round-robin rotates to the next account on every request. Off always uses the first account in the pool.

### OpenAI-Compatible API
The bridge exposes `/v1/chat/completions` and `/v1/models` in the standard OpenAI format. Any client that accepts a custom base URL works with it without modification.

### Streaming and Non-Streaming
Both `stream: true` and `stream: false` are supported. Streaming responses send SSE chunks in the OpenAI delta format and close with a `[DONE]` marker.

### Tool Call and Image Input
Function definitions passed in the `tools` array are forwarded with the request. Image URLs in the message content are forwarded as well. The model list from `/v1/models` reports which models support tool calls and which support image input.

### Admin API Key Management
Access to the bridge is gated by API keys stored in `keys.json`. Each key carries a token quota, a request quota, a per-minute rate limit, and a reset cycle. Quota is enforced lazily and resets automatically on the configured schedule without a background timer. Keys can be created, topped up, revoked, reset, and deleted through the CLI or the admin REST API.

### Admin Web UI
A lightweight web panel is served at the bridge root. It is protected by the `admin_key` from `config.json` and shows all accounts in the pool, their status, and the OAuth login flow for adding new accounts.

### TLS Fingerprint Impersonation
HTTP requests to WorkBuddy are made through a Python sidecar that uses `curl_cffi` to impersonate a real Chrome browser TLS fingerprint, keeping the bridge compatible with the site's bot detection.

### Proxy Support
Proxies are loaded from `proxy.txt`. With `round_robin_proxy` enabled, proxies are rotated across requests. Running without proxies is fully supported.

### Systemd Service
The included `workbuddybridge.service` unit runs the bridge as a user-level service with automatic restart on failure.

---

## File Structure

```text
Workbuddy-API/
├── .github/
│   └── workflows/
│       └── build.yml                    # CI: Linux build, clippy, and tests
├── assets/
│   ├── icon.ico                         # Windows binary icon
│   ├── icon.png                         # App icon
│   └── web/                             # Admin web UI assets (HTML, CSS, JS)
├── cookies/
│   └── .gitkeep                         # Placeholder; account session files land here (gitignored)
├── docs/
│   └── API.md                           # Full API reference for all endpoints
├── src/
│   ├── admin/
│   │   ├── api.rs                       # Admin REST API: key CRUD, topup, reset
│   │   ├── keys.rs                      # Key ledger: load, save, guard, quota check
│   │   ├── mod.rs
│   │   └── web.rs                       # Admin web UI handler
│   ├── bridge/
│   │   ├── mod.rs
│   │   ├── openai.rs                    # OpenAI request and response shape parser
│   │   ├── rotator.rs                   # Account rotation: sticky, round-robin, off
│   │   └── server.rs                    # HTTP server, route table, chat and model handlers
│   ├── net/
│   │   ├── mod.rs
│   │   ├── proxy.rs                     # Proxy loader and URL builder
│   │   └── transport.rs                 # HTTP transport with curl_cffi Python sidecar
│   ├── support/
│   │   ├── banner.rs                    # ASCII banner and terminal title
│   │   ├── consts.rs                    # File name constants
│   │   ├── error.rs                     # Error types and result alias
│   │   ├── log/
│   │   │   ├── format.rs                # Colored log helpers and key masker
│   │   │   ├── init.rs                  # Signal handler setup
│   │   │   └── mod.rs
│   │   └── mod.rs
│   ├── wb/
│   │   ├── acp.rs                       # WorkBuddy ACP session create, chat, delete
│   │   ├── auth.rs                      # OAuth login URL, poll, and session file save
│   │   ├── chat.rs                      # Chat request builder and SSE reply reader
│   │   ├── conv.rs                      # Conversation and turn payload builder
│   │   ├── cookies.rs                   # Account file loader and cookie jar
│   │   ├── mod.rs
│   │   └── models.rs                    # Model list fetch and parser
│   ├── config.rs                        # Config loader and schema
│   └── main.rs                          # Entry point, CLI parser, mode dispatch
├── upstream/
│   └── UPSTREAM.md                      # Notes on the upstream service
├── .gitignore
├── build.rs                             # Build script: embeds icon into Windows binary
├── Cargo.lock
├── Cargo.toml                           # Project manifest and dependencies
├── config.json                          # Bridge settings, rotation mode, port, admin key
├── curl_cffi_bridge.py                  # Python sidecar: Chrome TLS fingerprint HTTP transport
├── HOWTO.txt                            # Quick start guide
├── LICENSE                              # GNU AGPL v3.0
├── Makefile                             # make targets: build, release, run, start, clean, size
├── proxy.txt                            # Proxy list (optional)
├── README.md                            # This file
├── run.sh                               # Run helper: run, bg, screen, login, login-poll, probe, stop, build
├── SECURITY.md                          # Security policy
└── workbuddybridge.service              # Systemd unit file for persistent deployment
```

---

## Disclaimer

This tool is built for educational and technical exploration purposes. Use it wisely and at your own responsibility.

---

<div align="center">
<img width="100%" alt="footer" src="https://capsule-render.vercel.app/api?type=waving&height=120&section=footer"/>
</div>