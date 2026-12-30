# Switch VPN nodes

[Pulse](../../README.md) · [Русский](../ru/vpn.md)

Pulse changes a Mihomo selection. Routing rules determine who follows it. Confirm the impact with other users before switching a shared network.

## Auto / Manual

Existing profiles keep this mode. Changing modes in **F1 → Routing** changes the Pulse interface. Saving these preferences leaves the current Mihomo selection in place.

1. Open **F1** and edit the connection. Note the original selection so you can restore it.
2. Choose a control group of type `Selector` and allow server changes. Save, expand the node list and select a node. Confirm the first change of the session.
3. Check the active selection in Mihomo. Select **Auto** to return control to the monitored group when available.

**Example** — monitor an automatic group named `Pool` containing `North` and `West`. A separate selector must offer all three choices, `Pool`, `North` and `West`. Auto selects `Pool`. Mihomo determines its algorithm. Monitoring a selector that controls itself permits manual choice only.

## By group

1. After connecting, open **F1 → Routing → By group**. Choose a group such as `Video` for the header and save. After restart, hover over the server name to see a path such as `Video → Auto → Fastest → North`.
2. Open **Groups · view** on the panel. For each `Selector`, inspect the current choice and available destinations. Mihomo chooses the node for `Fallback` and `URLTest`. `LoadBalance` may have several active nodes. Pulse requests `/providers/proxies` if a node lacks history in `/proxies`. A dash indicates missing measurements. Direct TCP checks require authorized targets on a compatible OpenWrt adapter. Changing the classic group clears TCP consent.
3. To enable the **Routes** menu, select **Allow changes to Selector groups** and save. Choose a group and destination in the menu. Confirm each change. Pulse reads the group again, verifies the prior selection and membership, sends one PUT and checks the result. If an error occurs, refresh and check the actual selection.

For example, route `Video` through `Auto` and `Chat` through `Manual`. Changing `Manual` itself affects all groups using it. The header group is independent of the group you edit. Each mode has separate permissions. Restore the original selection if needed before disabling control.

## Globe and active connections

In either mode, enable **F1 → Routing → Traffic and connections for all servers**. Pulse requests `/connections` while the panel is visible, waiting about two seconds between requests. The response can contain client addresses and domains. Use a secure connection. Pulse keeps connection IDs, node names and byte counters in memory for rate calculations. Connection details stay out of the log and profile.

With traffic enabled, choose a city under **F1 → Routing → Client**. The default is London. Pulse saves this setting in the profile and makes no location requests. Both globes anchor the client ring and arc endpoints to the map. An arc is visible when both endpoints are on the facing hemisphere.

Hover over the small globe for totals and click to open the map. Active nodes from all groups appear first in the list, including nodes without a flag. **×** counts connections, **↓ / ↑** show download and upload in Mbps. You can rotate and zoom the map even with animation disabled.

Each connection counts once under the first node in `chains`. Older connections can remain on a different node after a switch. Server totals exclude `DIRECT`, `REJECT` and `PASS`. Rates use connections present in two consecutive samples. Short connections can be missed, so totals may differ from WAN readings.

[Check node health](health.md)
