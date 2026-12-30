# MikroTik RouterOS 7

1. Connect the Mihomo API using HTTPS or HTTP on localhost. A bare router IP on the first page selects the OpenWrt/OpenClash workflow.
2. Select a group, open **+ Router**, then **→ RouterOS 7**. Enter a private IPv4 address, port (default 22) and dedicated SSH username. Click **…** to select an unencrypted OpenSSH private key from `%USERPROFILE%\.ssh` or another local folder. Restrict its Windows file permissions. The protected profile stores the path. Legacy filenames still resolve relative to `.ssh`. Use `ssh,read` permissions and restrict the account to the monitoring PC.
3. Leave both interfaces blank and test. Compare the SHA-256 host fingerprint with a trusted source before accepting. A changed key blocks login. After independently verifying a replacement, close Pulse and remove only the corresponding `%LOCALAPPDATA%\Pulse\routeros-<ip>-<port>.pin` to repeat verification.
4. Choose different WAN and LAN interfaces, test again and save. To remove telemetry, open the router settings, disconnect and save.

The client reads uptime, CPU load, memory, storage, CPU temperature if present and byte counters. Rates need two samples. Missing sensors stay empty. The query requires RouterOS `:tonsec` and compatible SSH algorithms. No installed agent, container, backup access, TCP grants, site checks or Fail-Open are required. No router configuration is written. Losing SSH leaves the controller running.

Hardware checked: hAP ax³, RouterOS 7.24.5, RSA key. Other versions and models require confirmation. For the optional live test, verify the host in Pulse first. Set `PULSE_ROS_HOST`, `PULSE_ROS_USER`, `PULSE_ROS_IDENTITY`, `PULSE_ROS_WAN`, `PULSE_ROS_LAN` and run `cargo test --locked live_routeros -- --ignored` (port 22). Keep real profiles, keys and test output private.
