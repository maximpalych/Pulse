# HTTPS for the Mihomo API

In **Connection**, enter the API address. For a DNS name select **URL** and enter, for example, `https://example.org:9443`. Open **Certificates** before connecting. Local issuance runs on the PC without SSH, administrator rights or Windows trust store changes. Any Mihomo host supporting `external-controller-tls` can use the generated files. Automated issuance on MikroTik requires a separate SSH login.

## Trust options

- **Windows trusts the Mihomo server certificate** is the default, including for existing profiles. Pulse uses WinHTTP and Windows trust.
- Clear the switch for a private CA. **Import CA** accepts one valid self-signed root CA in PEM or DER format (`.crt`, `.cer`, `.pem`, `.der`, up to 64 KiB) from a local drive. Check its SHA-256 fingerprint independently. Leaf certificates, private keys and PFX archives are rejected.
- **Create on this PC** generates an ECDSA P-256 root CA for 3650 days and a server certificate for 365 days. Its single SAN is the exact IP or DNS name from the URL. Enable **Keep CA key for renewal (DPAPI)** before creation if you need renewal with the same CA. Pulse discards the CA key by default.

## Mount on MikroTik manually (RouterOS 7.24)

Skip this step if the files are already mounted at the intended paths.

1. In WinBox **Files**, create `usb1/mihomo_certs` on persistent storage. Substitute your disk name. Transfer only `mihomo.crt` and `mihomo.key` securely. Restrict access to RouterOS files.
2. In **Container → Mounts → +**, choose an unused **List** `MIHOMO_TLS`, **Src** `/usb1/mihomo_certs`, **Dst** `/etc/mihomo/certs`. Avoid duplicate destinations. Terminal equivalent:

   ```routeros
   /container/mounts/add list=MIHOMO_TLS src=/usb1/mihomo_certs dst=/etc/mihomo/certs
   ```

3. Find the `…/mihomo-mikrotik:<tag>` image. Record the current **Mount Lists**, stop that container, wait for `stopped`, append `MIHOMO_TLS` and apply. For example, `MIHOMO` becomes `MIHOMO,MIHOMO_TLS`.
4. Check `CONFIG` under **Envs**. If `/etc/mihomo/template/<CONFIG>` exists, edit that template: startup regenerates the working YAML. Otherwise check `/etc/mihomo/<CONFIG>`. Account for volume mappings, back up the original, merge the settings below and start the container. Use `/ui/` in a browser if `external-ui` is configured. Enter only the base URL in Pulse.

Keep HTTP and HTTPS on separate ports, e.g. 9090 and 9443. To change only the port, import `ca.crt` for the new URL. Browsers have their own trust settings.

## Issue on MikroTik

Select **HTTPS**, enter the container's private VETH IPv4 address and HTTPS port. A dot, space, Tab or three digits move to the next octet. The **URL** mode accepts domains for manual setup. Under **Certificates**, clear Windows trust and select **On MikroTik**. Enter the router IPv4, SSH port and administrative username. **Browse…** opens `%USERPROFILE%\.ssh` when available. Choose an unencrypted OpenSSH private key from any local folder. Use a separate account with SSH, SFTP (`ftp` policy), group policy visibility, read/write, container management and certificate issue/export rights (`sensitive`). Keep the FTP network service closed. Verify the SSH fingerprint independently.

Click **Configure HTTPS**, optionally enter the API key and confirm the connection interruption. Pulse creates a new RSA 2048 CA and server certificate with an IP SAN. If an unfinished pair is detected before deployment, you can confirm its reuse. The CA private key stays on the router. Pulse processes the one-time password protected server PKCS#12 in memory, verifies the chain, address and key, uploads the unencrypted server key over SFTP, adds a dedicated mount list and restarts the container.

Mihomo must have a `secret`. Pulse verifies TLS and checks `/proxies` for a successful response with a key or an authentication challenge (401 or 403) without one. It retries network failures for 45 seconds. Click **Done**, enter the key to connect and save. To reconnect, import `%LOCALAPPDATA%\Pulse\pulse-<id>-ca.crt`. Issuing a new CA requires updating all clients.

Requires one running `mihomo-mikrotik`, disk-backed `root-dir`, named lists and a custom `CONFIG` YAML up to 60,000 bytes. Use manual setup for `default_config.yaml`, inline mounts, ambiguous layouts or custom TLS sections. Only a recognized trailing TLS block is replaced. Pulse attempts to restore YAML and mount lists on failure after stopping. If SSH drops, inspect container status, original lists and `<disk>/pulse-<id>.bak` manually. Backups can contain secrets. After verification remove obsolete backups, keys, unused mounts and incomplete exports. Keep the active `pulse-<id>` directory.

### Check a configured container

For a read-only test, first verify the SSH host key in Pulse. Set `PULSE_ROS_HOST`, `PULSE_ROS_USER`, `PULSE_ROS_IDENTITY` (key path), `PULSE_TLS_URL` and `PULSE_TLS_CA` (public CA path) locally. Run `cargo test --locked live_tls_read_only -- --ignored`. The test uses SSH on port 22, reads the active YAML including `secret`, and checks `/proxies` with and without authentication. It requires access to configuration and group information. Keep environment values and output private. It does not issue certificates or restart the container.

## Deploy certificates created on the PC

1. Open the new `%LOCALAPPDATA%\Pulse\Mihomo-<id>` folder. `ca.crt` is the public trust anchor. `README.txt` includes the selected port.
2. Transfer only `mihomo.crt` and `mihomo.key` securely to persistent server storage. Check mount paths for containers. Mihomo needs the server key without a password. Restrict key access to the service account and delete the PC copy after transfer. Keep the export folder out of synced locations.
3. Back up the active YAML. Merge the following with any existing `tls` section, using paths **inside** the container. Keep a strong API `secret`. The example listens on all IPv4 interfaces. Restrict access to trusted clients first or bind a specific local address.

```yaml
external-controller-tls: 0.0.0.0:9443
tls:
  certificate: /etc/mihomo/certs/mihomo.crt
  private-key: /etc/mihomo/certs/mihomo.key
```

4. Validate the configuration and restart Mihomo. Click **Done** in Pulse, supply the API secret, connect, select the group and save the profile. Disable remote HTTP after migrating other clients. Pulse does not modify the server.

## Storage and renewal

`%LOCALAPPDATA%\Pulse\profile.dpapi` stores a copy of the public CA, its SHA-256 fingerprint and the exact URL. After saving, the original file is no longer needed. If you close setup before saving, import the exported `ca.crt` again. Changing the URL clears the anchor. Verification failures stop the request without falling back to HTTP or Windows trust. GitHub, SSH and CGI do not use this CA.

The optional `%LOCALAPPDATA%\Pulse\issuer-<SHA256>.dpapi` signing key is protected for the current Windows user. It is not a portable backup. Choose the current CA and click **Renew server cert**, then replace both server files. The new certificate cannot outlive its CA. If the key is unavailable or the CA has expired, create a new set and update trust on each client.

To restore system trust, enable the Windows switch, connect and save. Remove unused export folders and `issuer-*.dpapi` files manually. In case of compromise rotate the CA and keys: private CA mode does not check CRLs or OCSP.
