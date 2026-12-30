# HTTPS for the Mihomo API

In **Connection**, enter the actual API URL, for example `https://example.org:9443`. Use the IP address or DNS name clients use for the controller. Open **Certificates** before connecting. The wizard runs on the PC without SSH, administrator rights or Windows trust store changes. Any Mihomo host supporting `external-controller-tls` can use the generated files.

## Trust options

- **Windows trusts the Mihomo server certificate** is the default, including for existing profiles. Pulse uses WinHTTP and Windows trust.
- Clear the switch for a private CA. **Import CA** accepts one valid self-signed root CA in PEM or DER format (`.crt`, `.cer`, `.pem`, `.der`, up to 64 KiB) from a local drive. Check its SHA-256 fingerprint independently. Leaf certificates, private keys and PFX archives are rejected.
- **Create on this PC** generates an ECDSA P-256 root CA for 3650 days and a server certificate for 365 days. Its single SAN is the exact IP or DNS name from the URL. Enable **Keep CA key for renewal (DPAPI)** before creation if you need renewal with the same CA. Pulse discards the CA key by default.

## Deployment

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
