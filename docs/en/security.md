# Protect access and local data

[Pulse](../../README.md) · [Русский](../ru/security.md)

- Keep controller and adapter credentials separate. Use loopback or trusted HTTPS. Keep administrative ports off the public internet. Read-only limits Pulse actions, while server permissions remain unchanged.
- Verify [SSH fingerprints](ssh.md) independently. After confirmed key rotation only, exit Pulse and remove just the matching `ssh-<IP>.pin` from the directory below. Verify the new fingerprint before accepting.
- Direct checks can disclose your public IP to destinations. Disable them when network policy forbids bypassing the proxy.

## Windows storage

Open `%LOCALAPPDATA%\Pulse` in Explorer. Both distributions use this directory. Windows DPAPI protects `profile.dpapi` for the current account. Programs running as that user may still access it. Plaintext `events.txt` and rotated logs may include names and times.

On first launch, both installed and portable 1.0.8 rename `%LOCALAPPDATA%\PulsePreview03` to `%LOCALAPPDATA%\Pulse`, keeping the profile, SSH pins, logs and backups together. If both folders have profiles, Pulse uses the new one without merging them. If only the old folder has a profile and the destination exists, startup stops. Back up both folders, free the destination name and retry. To roll back, exit Pulse and rename the folder back only if the previous name is free.

To erase data, disable startup, exit from the tray, preserve any needed encrypted archives and verify the folder contents before removal. Never attach the folder to an issue. [Report a vulnerability](../../SECURITY.md).

## GitHub updates

GitHub sees the IP address used to check for releases. Pulse does not send your router password, controller key or profile. Pulse verifies file sizes and SHA-256 hashes against release metadata. These checks cannot protect against a compromised publisher account. Setup is unsigned.
