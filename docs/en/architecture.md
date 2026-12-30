# Architecture

[Pulse](../../README.md) · [Русский](../ru/architecture.md)

Follow a refresh from the Windows tray to the panel. Module names below refer to Rust files in `src/`.

1. **Connection** — `settings` collects the profile, `endpoint` validates inputs and `config` handles user storage. `mihomo` reads the controller directly or delegates to `openclash` over `ssh`.
2. **Collection** — `workers` coordinates polling. `router` holds optional snapshots and chart history. `ssh_metrics`, `ssh_tcp` and `ssh_backup` separate collection, direct probes and archive sync.
3. **Display** — `panel` and `servers` share drawing primitives. `globe` projects nodes over bundled geography. `alerts` records events and sends Windows notifications. `local_log` reads in the background and `journal` pairs outages with recoveries before filtering.
4. **Shutdown** — `lifecycle` signals cancellation. Workers share session state and the UI has a bounded wait at exit.

`Config::telemetry()` derives the router data source from the existing profile. Demo uses fixtures. With no router configured, controller polling runs on its own. Router snapshots use OpenWrt SSH or the configured adapter. `Config::ssh()` still selects the controller transport. Only the OpenWrt SSH source can start archive sync, and it requires explicit opt-in.

With [RouterOS telemetry](routeros.md), `routeros` sends a fixed read-only command through `ssh`. It parses counters and optional sensors into a basic snapshot. Interface selection happens locally. The controller stays on the direct Mihomo API connection.

A failed live connection never silently switches to sample data. See the [adapter contracts in Russian](../../ARCHITECTURE.md) and [build checks](build.md).
