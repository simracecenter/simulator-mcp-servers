# Sim RaceCenter — Simulator MCP Servers

<p align="center">
  <img src="docs/assets/logo_black.png" alt="Sim RaceCenter logo" width="120">
</p>

[![Build status](https://img.shields.io/github/actions/workflow/status/simracecenter/simulator-mcp-servers/ci.yml?branch=main)](https://github.com/simracecenter/simulator-mcp-servers/actions/workflows/ci.yml)
[![License](https://img.shields.io/github/license/simracecenter/simulator-mcp-servers?color=FF5F1F)](LICENSE)

**Open-source Race Control for AI-powered sim-racing broadcasts.**

[Sim RaceCenter](https://www.simracecenter.com/) is an ecosystem for turning live simulator
telemetry into cinematic race broadcasts. The hosted product brings together the Broadcast Agent,
Director Console, overlays, replay workflows, and race-intelligence services; this repository is
the open-source Race Control layer that lets those systems talk to racing simulators through
[Model Context Protocol (MCP)](https://modelcontextprotocol.io).

These MCP servers can run as part of the larger Sim RaceCenter platform, or standalone for anyone
building their own local tools, agents, automations, overlays, or broadcast workflows. Each
supported simulator exposes telemetry and control capabilities through a deterministic MCP API,
with verification loops for mutating commands where the simulator makes that possible.

Status: **early development**. Learn more about the product at
[simracecenter.com](https://www.simracecenter.com/). Design decisions live in
[docs/adr](docs/adr/) (start with [ADR 0001](docs/adr/0001-project-layout.md)) and the
[project board](https://github.com/orgs/simracecenter/projects/1).

Trusted companion integration uses the protected HTTP router in `mcp-core`;
see [ADR 0007](docs/adr/0007-protected-http-transport.md). The publisher role
enables it over plaintext HTTP on the private LAN with pairing codes and scoped
bearer credentials; only the publisher's ingest upload to Director uses TLS. Simulator-role network defaults remain unchanged.

## What's Here

```
simulator-mcp-servers/
├── crates/
│   ├── mcp-core/      # Shared MCP JSON-RPC layer, transports, verification-loop
│   │                  # helpers, and config load/merge — used by every simulator crate.
│   ├── iracing-mcp/   # iRacing telemetry + replay/camera control MCP server.
│   ├── lmu-mcp/       # Le Mans Ultimate MCP server.
│   ├── publisher/      # Imported in-process telemetry publisher library.
│   ├── publisher-mcp/  # Director telemetry publisher MCP role.
│   └── launcher/      # The Director Console: CLI + singleton runner + settings web UI,
│                       # hosts exactly one active simulator or publisher role at a time.
└── e2e/               # Playwright end-to-end tests for the launcher's settings UI.
```

## How It Fits

Sim RaceCenter has three layers:

- **Race Control** — this repository: local MCP servers, simulator adapters, verification logic,
  and the Windows Director Console that runs on the Rig.
- **Broadcast Agent** — the AI orchestrator that consumes Race Control tools and decides what the
  audience should see next.
- **Product experience** — the web, overlay, replay, and account surfaces described at
  [simracecenter.com](https://www.simracecenter.com/).

You do not need the hosted product to use this code. Run a simulator MCP server locally, connect an
MCP-capable client or agent, and build against the same tool surface that powers Sim RaceCenter.

## Getting Started

Pre-built Windows builds of the Director Console (`simracecenter-launcher.exe`) are attached to
each [GitHub Release](https://github.com/simracecenter/simulator-mcp-servers/releases). See
[CONTRIBUTING.md § Releasing](CONTRIBUTING.md#releasing) for how releases are cut. To build from
source instead:

Development happens in the provided dev container (Linux, cross-compiling to Windows):

```sh
# Build and test everything on Linux
cargo build --workspace
cargo test --workspace

# Cross-compile the launcher for the target platform (Windows, MinGW toolchain)
cargo build --workspace --target x86_64-pc-windows-gnu

# Formatting and lints (required before opening a PR)
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings

# End-to-end browser tests for the launcher's settings UI
cd e2e
npm ci
npx playwright test
```

### Connecting a remote Broadcast Agent

The simulator MCP server must run on the Rig (it needs local SDK / shared-memory / broadcast-message
access), but the Broadcast Agent that consumes its tools usually runs on separate hardware. To
support that topology out of the box, `simracecenter-launcher.exe` **defaults to the HTTP transport
bound to `0.0.0.0:8765`** — reachable from other hosts on the LAN — so a Driver can just run the exe
on the Rig and point the agent at `http://<rig-lan-ip>:8765/mcp`. No hidden `--transport http --bind
0.0.0.0:8765` flags are required.

`/mcp` speaks the MCP **Streamable HTTP** transport: `POST` for JSON-RPC, `GET` with
`Accept: text/event-stream` for the server-to-client SSE stream, and `DELETE` to end a session,
all keyed by the `Mcp-Session-Id` header issued on `initialize`
(see [docs/adr/0004-mcp-streamable-http-transport.md](docs/adr/0004-mcp-streamable-http-transport.md)).

That default trades same-machine-only exposure for LAN reachability for simulator roles, whose
transport is **unauthenticated** — anything that can reach it can invoke any tool. Run those roles
only on a trusted network segment and **never port-forward them to the internet** (see
[SECURITY.md](SECURITY.md)). The publisher role instead serves the protected router (plaintext HTTP,
bearer-authenticated) and requires pairing before MCP access. A publisher can trust multiple Directors
without discarding existing grants; the Director issuing Start configures its
own ingest destination first. Those grants remain stored while the launcher
switches to a simulator role, so returning to publisher does not require
pairing again. To restrict the server to the Rig itself, launch with
`--bind 127.0.0.1:8765`, or use `--transport stdio` when an MCP client spawns the server as a local
child process.

The Director Console (`launcher`) only runs meaningfully on Windows, next to a running simulator.
Its SDK adapters use local shared memory and Win32 broadcast messages that do not exist on Linux.
Linux/dev-container work verifies logic against stub adapters and cross-compilation, and the
`e2e/` Playwright suite drives the settings UI headless on Linux. End-to-end verification with a
live simulator still happens on a Windows Rig.

### Publisher wheel controls

The publisher accepts learned wheel-button bindings for five operator actions. Their stable
configuration names are `focus_me`, `replay_last_incident`, `broadcast_toggle`, `approve_yes`, and
`approve_no`; the publisher control binding surface exposes all five through `ControlAction::ALL`.
Approval actions are also accepted as `approve-yes` / `yes` and `approve-no` / `no`, and use a shared default
cooldown of 2,000 ms. A press publishes either `FOCUS_ME_REQUESTED`, `REPLAY_REQUESTED`,
`BROADCAST_CONTROL_REQUESTED`, or the car-scoped `DRIVER_APPROVAL_ANSWERED` event. The latter
carries `answer` as `yes` or `no` together with the requesting driver's car and request identity.
The launcher starts Raw Input for the full Publisher role. Bindings are learned in the settings
page's WHEEL BUTTONS section and stored in `%APPDATA%\SimRaceCenter\controls.toml`. Presses reach
the publisher engine through `ControlRelay` and are dropped while the engine is stopped. To bind a
button, select Publisher, click BIND next to an action, then press the wheel button.

`replay_last_incident` asks the Director to replay the last incident. It has a 5,000 ms cooldown
(`replay_cooldown_ms`) and publishes the car-scoped `REPLAY_REQUESTED` event with `target` set to
`last_incident`; the Director chooses the incident. Update the Director first: a version that does
not know `REPLAY_REQUESTED` rejects the whole event batch that contains it. 
A binding in `controls.toml` whose action the launcher does not know, such as one written by a newer
version, is skipped with a warning in the log and the settings page. The other buttons keep working,
and the skipped binding stays in the file when bindings are saved. Launchers up to 0.8.20 reject the
whole file instead and start with no buttons bound, so keep a copy of it before going back to one.

## Documentation

| Document | Purpose |
| --- | --- |
| [simracecenter.com](https://www.simracecenter.com/) | Product overview for the broader Sim RaceCenter ecosystem |
| [How It Works](https://www.simracecenter.com/how-it-works) | Conceptual product flow and hosted experience |
| [docs/adr](docs/adr/) | Architectural Decision Records (start with [ADR 0001](docs/adr/0001-project-layout.md)) |
| [docs/iracing-mcp-server.md](docs/iracing-mcp-server.md) | The `iracing-mcp` server: why it exists, its full tool reference, and the technical approach — also the reference pattern for new `<sim>-mcp` adapters |
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to propose changes, coding standards, DCO sign-off |
| [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) | Community expectations |
| [SECURITY.md](SECURITY.md) | How to report a vulnerability |

## Naming & Voice

User-facing copy (UI text, CLI help, log/error messages, docs) follows Sim RaceCenter's brand
protocol: professional, technical, crisp — data, not drama. In that copy, use:

| Term | Refers to |
| --- | --- |
| **Director Console** | The launcher's tray icon + settings window (never "Admin Panel") |
| **Race Control** | This backend/API (the MCP servers) |
| **Driver** | The user/competitor (never "Gamer") |
| **Rig** | The physical simulator cockpit/PC |
| **Broadcast Agent** | The AI orchestrator consuming these MCP tools |
| **Telemetry** | The raw simulator data stream |

This applies to strings a Driver or Broadcast Agent actually sees — it does not require renaming
Rust crates, modules, or internal identifiers.

## License

GPL-3.0-or-later — see [LICENSE](LICENSE). Any vendored third-party SDK reference material (e.g.
from a simulator vendor) is kept under its own original license, segregated from this grant — see
[ADR 0001 D7](docs/adr/0001-project-layout.md).
