# Connect a Mihomo controller

[Pulse](../../README.md) · [Русский](../ru/mihomo.md)

Use the API of an existing Mihomo instance. A subscription link and a proxy port cannot supply the group list.

Example for a controller on this PC. Replace the dummy secret before use and merge only the relevant settings into your own configuration.

```yaml
external-controller: 127.0.0.1:9090
secret: <replace-me>
```

1. Confirm the settings are active in Mihomo. In Pulse enter `http://127.0.0.1:9090` and the actual secret if configured.
2. For another device use a trusted HTTPS endpoint such as `https://controller.example.org:9443` or a tunnel ending on loopback. Enter only the scheme, host and port. For a private CA, [configure certificates](https.md) before connecting. Plain HTTP is limited to loopback.
3. Select **Connect**. A list of nonempty groups confirms that Pulse can read the controller. Choose the group whose members you want to observe and save.

For missing latency, check [group health checks](health.md). For optional router statistics, add [OpenWrt](openwrt.md).
