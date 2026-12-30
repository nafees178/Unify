# Installing, Upgrading, and Uninstalling Unify (GitHub Releases)

Unify is distributed exclusively via **GitHub Releases** — no Google Play Store, Microsoft Store, or cloud account is required.

## Windows (x64)
1. Download `unify-windows-x64-portable.zip` and `unify-windows-x64-portable.zip.sha256` from the latest GitHub Release.
2. Verify integrity in PowerShell:
   ```powershell
   Get-FileHash unify-windows-x64-portable.zip -Algorithm SHA256
   ```
   Confirm the hash matches `unify-windows-x64-portable.zip.sha256`.
3. Extract to a folder of your choice and run `unify-win-agent.exe` (or `unify-desktop.exe`).
4. When prompted by Windows Firewall, allow TCP port `42420` on the **Private** network profile only.
5. **Upgrade:** Replace the extracted binaries with the new release. Your persistent identity and database live in `%LOCALAPPDATA%\Unify\` and are preserved.
6. **Uninstall:** Exit Unify, delete the extracted folder, and optionally remove `%LOCALAPPDATA%\Unify\` to clear paired peers, inbox notes, and audit logs.

## Android (Phone & Tablet)
1. Download `app-debug.apk` (or signed release APK) and its `.sha256` checksum from the latest GitHub Release.
2. Verify the SHA-256 hash matches before installing.
3. Install via Android's standard package installer (or `adb install app-debug.apk` for developers).
4. Grant permissions only for the modules you choose to enable:
   - File sharing uses the built-in SAF picker (no broad storage permission).
   - Notification forwarding (`M05`) is opt-in under **Privacy**.
5. **Upgrade:** Install the newer APK signed with the same key; paired PC settings and `SharedPreferences` persist.
6. **Uninstall:** Uninstall from Android Settings; app-private keys and grants are removed automatically. Files previously saved to shared storage remain untouched.
