# OpenClash over built-in SSH

[Pulse](../../README.md) · [Русский](../ru/ssh.md)

Use a trusted OpenWrt LAN with password login as root on port 22, a compatible host key such as Ed25519, OpenClash with local Mihomo, UCI, curl, Lua, `luci.jsonc` and `nixio.fs`. If your policy forbids root passwords, use the [API](mihomo.md). Pulse sends collection code to Lua over SSH without installing a persistent agent.

OpenClash must expose the controller secret in UCI `openclash.config.dashboard_password`. A missing entry stops the request. The controller port comes from `openclash.config.cn_port` and defaults to 9090.

1. Obtain the router's SHA-256 host fingerprint independently, for example from its administrator via a trusted channel.
2. In Pulse enter the private IPv4 alone, such as `192.168.X.Y` (replace X and Y with numbers), and the root password. Select **Connect**. Confirm only an exact fingerprint match. Stop on any unexpected change.
3. Choose the monitored group. Under **OpenWrt**, verify interface names and leave TCP and backup sync off initially. Check and save. Look for uptime and traffic in the tray panel.

**Root remains privileged in read-only mode.** Optional TCP checks temporarily permit matching traffic from the verified LAN client IP and MAC to selected server addresses and ports for 25 seconds. The rule also matches other processes with the same packet characteristics. This requires compatible fw4/OpenClash chains, nft, ip, setsid, Ruby with YAML and a local server profile. See [advanced telemetry](telemetry.md) before enabling archive sync.

## Checks from multiple PCs

Clients on 1.0.8 reuse recent router results for matching inputs. SSH sends the code on demand. For CGI v2, update the complete set including `coord.lua`. The coordinator needs root, nixio file locking and writable RAM-backed `/tmp`. Pulse creates `pulse-probes-v1` there with mode 0700. Keep it private. SSH backup acknowledgement also needs `flock`.

Reuse windows start when work begins. Site batches have a 55-second window, single comparisons 10 seconds and manual SSH VPN probes 3 seconds. Background clients retry later on contention. The kernel releases locks on process exit. Rebooting clears the cache. Distinct routes or inputs can require another check. Coordination errors do not count as successful probes.

Direct Mihomo API, older clients and external schedulers do not participate. Only SSH forces group probes. CGI uses scheduled refresh and permitted site comparisons. TCP remains per PC. The last server selection accepted by the controller wins. Clients converge at the next poll.
