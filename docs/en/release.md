## Pulse 1.0.8 for Windows x64

After you confirm an update in Pulse, the app returns to the tray automatically. This works for portable copies too. Your Windows sign-in preference stays unchanged. Starting in the tray while Pulse is already running leaves the window hidden.

On first launch, both installed and portable 1.0.8 rename `%LOCALAPPDATA%\PulsePreview03` to `%LOCALAPPDATA%\Pulse`.

Starting with 1.0.6, Pulse checks for stable releases at startup and once a day. Right-click the tray icon and clear **Check GitHub at startup and daily** to disable background checks. Choose **Check for updates on GitHub** for a one-time check. Downloading and starting setup each require confirmation.

If you use 1.0.5, upgrade manually once to get this feature.

Monitor a Mihomo group from the system tray. Compare probe history, inspect the globe and review events in English or Russian. Add OpenWrt over built-in SSH with OpenClash or use the optional CGI adapter to see resource usage and WAN/LAN graphs.

### Choose a download

- **Pulse-1.0.8-Setup.exe** installs for your account. Close any running copy before installing.
- **Pulse-1.0.8-win64.zip** runs without installation. Extract everything to a writable folder and run Pulse.exe.
- **Pulse-1.0.8-OpenWrt.zip** contains optional router scripts. Read the instructions before installing any component. The SSH connection does not require the CGI package.
- **Pulse-1.0.8-source.zip** contains the reviewed source tree. Use this archive to reproduce the documented build.

The installer and app are **unsigned**. Compare `Get-FileHash .\Pulse-1.0.8-Setup.exe -Algorithm SHA256` with SHA256SUMS.txt from a trusted copy of this release. A matching checksum cannot authenticate the publisher. For an in-app update from an older installed build, put Pulse-update.json next to the installer and select the manifest in the tray menu.

### Before connecting

Try `.\Pulse.exe --demo` offline or start read-only with your own controller. Server changes can affect other devices. SSH requires a trusted host fingerprint and privileged access. Direct TCP probes require permitted targets. Service comparisons depend on router support. Fail-Open status, backups and subscription details need external reports. Map locations are approximate. Portable mode still uses Windows profile storage.
