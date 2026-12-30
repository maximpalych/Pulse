# Install and update on Windows

[Pulse](../../README.md) · [Русский](../ru/installation.md)

Choose one Windows x64 package. The OpenWrt ZIP contains optional router scripts.

- **Installer** — run `Pulse-1.0.8-Setup.exe` under your own Windows account. Launch Pulse from the shortcut.
- **Portable** — extract all of `Pulse-1.0.8-win64.zip` to a writable folder and run `Pulse.exe`. The [profile and history](security.md) stay with your Windows account.

Before opening a download, compare the output below with its entry in `SHA256SUMS.txt` from a trusted source. Stop on a mismatch. A matching checksum alone cannot identify the publisher.

In your download folder, run the line matching your file.

```powershell
Get-FileHash .\Pulse-1.0.8-Setup.exe -Algorithm SHA256
Get-FileHash .\Pulse-1.0.8-win64.zip -Algorithm SHA256
```

## GitHub updates

Starting with 1.0.6, Pulse checks for stable releases at startup and once a day. Right-click the tray icon and clear **Check GitHub at startup and daily** to disable background checks. Choose **Check for updates on GitHub** for a one-time check. Downloading and starting setup each require confirmation.

If you use 1.0.5, upgrade manually once to get this feature.

## Upgrade or remove

After you confirm an update in Pulse, the app returns to the tray automatically. This works for portable copies too. Your Windows sign-in preference stays unchanged. Starting in the tray while Pulse is already running leaves the window hidden.

In Pulse, press **F1** and open the connection settings. After testing the connection, set the startup option and save. Windows stores the entry as `Pulse`. If you cancel the update, reopen Pulse manually.

For an installed copy, place the newer setup and matching `Pulse-update.json` together. Right-click the tray icon, select **Install from file…** (the update command in 1.0.5), open the JSON and check the version and path. Pulse exits to start setup. Reopen Pulse yourself if you cancel.

For a manual ZIP upgrade, exit from the tray, extract the new ZIP into a separate directory and launch the new copy. Keep the old directory until you verify your connection. Neither method updates the router.

Disable startup before uninstalling or deleting the portable folder. Local data survives removal.

[Connect for the first time](quick-start.md)

Use a dedicated folder. Portable setup updates preserve existing documents, which may then be out of date.
