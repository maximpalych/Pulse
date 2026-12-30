[English](README.md) · [Русский](README.ru.md)

![Pulse — See where traffic flows.](assets/brand/banner4.png)

**Pulse** is a native Rust app for the Windows tray. See which Mihomo server is active, compare delays and spot outages. Connect OpenWrt to see router load and traffic in the same window.

[![1.0.8](assets/brand/version.svg)](CHANGELOG.md) ![Windows x64](assets/brand/platform.svg) ![Rust](assets/brand/rust.svg) [![MIT](assets/brand/license.svg)](LICENSE) [![Local build](assets/brand/build.svg)](.github/workflows/check.yml)

**[Download for Windows ↗](https://github.com/maximpalych/Pulse/releases/latest)** · [Portable ZIP](https://github.com/maximpalych/Pulse/releases/download/v1.0.8/Pulse-1.0.8-win64.zip) · [Quick start](docs/en/quick-start.md)

Unsigned build. [Verify SHA-256](docs/en/installation.md) before installation. The animation uses offline demo data.

<p align="center"><img src="assets/screens/pulse.gif" width="444" alt="Pulse showing traffic, expanding the server list, switching modes and rotating the globe"></p>

### Background resource use

| Scope | Avg CPU | Avg RAM | Max sampled RAM |
| --- | ---: | ---: | ---: |
| **Pulse in the Windows tray** | **< 0.01%** | **26.8 MiB** | **27.0 MiB** |
| Pulse SSH session and its commands on OpenWrt | 1.42% | ≈ 1.45 MiB | ≈ 6.81 MiB |

Pulse 1.0.5 test build in the tray with read-only SSH. Windows working set sampled for 60 s and process CPU time for 30 s across 16 logical processors.

On a dual-core router we measured only this client's SSH session and its child processes over 89 s. Summed RSS can double-count shared pages and 754 samples may miss brief peaks. This excludes work outside those processes, including shared Mihomo services and background kernel work.

## Explore Pulse

- Compare server health, rotate the globe and follow the selected route. Map points come from country flags and represent approximate locations.
- Review events with **Ctrl+L** and configure Windows alerts, theme, scale and language with **F1**.
- Compare a site's response over direct and VPN routes on a compatible router. Watch WAN and LAN rates change independently.

[Dashboard](assets/screens/home.png) · [Servers](assets/screens/expanded.png) · [Globe](assets/screens/globe.png) · [Events](assets/screens/journal.png) · [Site check](assets/screens/site.png) · [Connection](assets/screens/connection.png) · [Monitoring](assets/screens/monitoring.png) · [Light theme](assets/screens/light.png) · [Russian](assets/screens/home-ru.png)

## First connection

1. On Windows x64, run the per-user installer or extract the entire portable ZIP into a writable folder. On first launch choose **Open demo** or use PowerShell in the app folder to run `.\Pulse.exe --demo` with Pulse closed to explore offline.
2. Choose one connection method.
    - **Mihomo** — enter a running controller URL such as `http://127.0.0.1:9090` and its API secret if set. Use trusted HTTPS for remote access. Pulse does not install a VPN.
    - **OpenClash alternative** — enter the private router IPv4 and root SSH password. Verify the host fingerprint independently before accepting. Configure WAN and LAN interfaces under OpenWrt.
3. Connect to the controller, choose a server group and leave **Read-only** enabled. Save your settings, then click the Pulse icon in the system tray.

> **Switch to English**
>
> Pulse starts in Russian. With the dashboard open, press **F1**, select the **Display** tab (Оформление), choose **English** and click **Save** (Сохранить).

## Compatibility

| Data | Mihomo API | + basic CGI | SSH with OpenClash or extended CGI |
| --- | --- | --- | --- |
| Active node, probe history, event log | Yes | Yes | Yes |
| CPU, RAM, disk, temperature, uptime, WAN/LAN | — | Available sensors | Available sensors |
| PC TCP probes and site checks | — | — | Optional |
| Fail-Open status, backups, subscription | — | — | External reports |

Hardware and firmware vary. Traffic needs two samples. Site comparisons require a configured proxy listener. Pulse reports Fail-Open state when supplied by the router.

**VPN control.** With explicit permission, a compatible Selector can change the route for everyone using the group. Auto requires a separate Selector containing the pool and its nodes. Mihomo controls selection.

**F1 → Routing.** Keep Auto / Manual or choose By group. Pick a group for the header. With explicit permission, the Routes menu can switch each `Selector` independently. Enable Traffic and connections for all servers to see concurrent connections on the globe. Both features default to off. [Examples and limitations](docs/en/vpn.md)

## FAQ

**Why does TCP succeed when HTTPS fails?** TCP times a connection from your PC to a permitted port. HTTPS reflects Mihomo's configured probe through the node. Check the probe URL and interval if results are missing or stale.

**What is stored?** Windows DPAPI protects saved credentials for your account. Other programs running as you may decrypt them. Keep profiles and logs private. Direct probes may temporarily allow traffic on the router.

**How do I update?** Pulse checks GitHub at startup and daily. Right-click the tray icon and select **Check for updates on GitHub** to check now. [Upgrading from 1.0.5](docs/en/installation.md)

**Contact the author** · [Telegram @maximpalych](https://t.me/maximpalych) · Discord `maximpalych`

## Documentation

- [Install](docs/en/installation.md) · [Quick start](docs/en/quick-start.md) · [Mihomo](docs/en/mihomo.md) · [OpenWrt](docs/en/openwrt.md) · [SSH](docs/en/ssh.md)
- [Telemetry](docs/en/telemetry.md) · [VPN control](docs/en/vpn.md) · [Server health](docs/en/health.md) · [Alerts](docs/en/notifications.md) · [Troubleshooting](docs/en/troubleshooting.md)
- [Security](docs/en/security.md) · [Architecture](docs/en/architecture.md) · [Build](docs/en/build.md) · [Release notes](docs/en/release.md)

Build on Windows x64 with stable Rust, a linker, PowerShell, Python 3.10+ and Lupa. Run `./BUILD.ps1` from the source root.

[Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md) · [Report a vulnerability](SECURITY.md) · [Third-party notices](THIRD_PARTY.md) · [MIT © maximpalych](LICENSE)
