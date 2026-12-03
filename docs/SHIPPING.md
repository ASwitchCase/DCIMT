# Shipping the app and rolling out updates

Your boss gets a normal installer, double-clicks it, and is done. No Rust,
Node or SQL is needed on his computer: the Rust code is compiled into the app,
and SQLite is built into it. On Windows the app uses Microsoft Edge WebView2,
which Windows 10 and 11 already include (the installer fetches it if missing).

## Recommended setup: GitHub Releases + built-in auto-update

You build on GitHub (so you don't need a Windows machine), and the app updates
itself. One-time setup takes about 20 minutes.

### 1. Put the project on GitHub

Create a repository and push this folder. **Important:** the app downloads
updates without logging in, so the release files must be public. Either make
the repository public, or keep the code private and publish releases to a
second, public "releases only" repository (or any HTTPS host, see below).

### 2. Create the update signing key (once)

```bash
npx tauri signer generate -w ~/.tauri/integration-tracker.key
```

It prints a **public key** and saves the **private key**. Then:

- Paste the public key into `src-tauri/tauri.conf.json` → `plugins.updater.pubkey`.
- Set `plugins.updater.endpoints` to
  `https://github.com/<you>/<repo>/releases/latest/download/latest.json`.
- In GitHub → Settings → Secrets and variables → Actions, add
  `TAURI_SIGNING_PRIVATE_KEY` (the contents of the .key file) and
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (the password you chose).

Keep the private key safe and backed up. If it's lost, already-installed
copies can't verify new updates, and your boss would have to reinstall once by hand.

### 3. Release a version

```bash
npm run bump -- 0.2.0
git commit -am "Release v0.2.0"
git tag v0.2.0
git push --follow-tags
```

The `Release` workflow builds `Integration Tracker_0.2.0_x64-setup.exe` (Windows),
`Integration Tracker_0.2.0_universal.dmg` (Mac, Intel and Apple Silicon) and
`latest.json`, and puts them on a **draft** release. Download and try the
installer, then click **Publish release**. Until you publish, nobody gets it.

### 4. First install for your boss

Send him the `...x64-setup.exe` link once (email or Teams). It installs for his
user only, so no admin rights are needed, and adds a Start menu shortcut.

### 5. Updates from then on

When the app starts it checks `latest.json`. If there's a newer version it asks
"Install it now?"; he clicks Yes, it downloads, installs and restarts. He can
also click Settings → Check for updates. His data is never touched by an update
(it lives in his app-data folder, not in the install folder). Database changes
in new versions are applied automatically on first start.

## Warnings he may see (code signing)

Without a code-signing certificate:

- **Windows** shows "Windows protected your PC" (SmartScreen) the first time.
  He clicks **More info → Run anyway**. Updates after that install silently.
  To remove the warning, sign the installer: ask your IT department whether they have a
  code-signing certificate, or use Azure Trusted Signing (about $10/month).
  Tauri docs: https://v2.tauri.app/distribute/sign/windows/
- **macOS** may say the app "is damaged" or "can't be opened" because it isn't
  notarized. For your own Mac, run `xattr -cr "/Applications/Integration Tracker.app"`
  once. To remove the warning for anyone, you need an Apple Developer account
  ($99/year), then fill in the commented `APPLE_*` secrets in the workflow.
  Tauri docs: https://v2.tauri.app/distribute/sign/macos/

## Alternatives

- **Build by hand, no GitHub.** Run `npm run build` on a Windows PC; the installer
  is in `src-tauri/target/release/bundle/nsis/`. Copy it to a shared drive or
  Teams and tell him to run it for each new version. Simple, but no auto-update,
  and you need a Windows machine to build the Windows installer.
- **Your own update host.** The updater just needs an HTTPS URL serving
  `latest.json` and the installer files: Azure Blob Storage, S3, or any web
  server works. Point `endpoints` at it and upload the files from the release
  build. (SharePoint links usually need a login, so they don't work for this.)
- **IT-managed rollout.** If IT manages his PC with Intune or SCCM, they can
  push the installer (the `.msi` target can be re-enabled in `tauri.conf.json`
  for that). Then turn off the in-app updater to avoid two update channels.

## Before the first release, check

- [ ] `pubkey` and `endpoints` filled in (the app shows "Could not check for
      updates" in Settings until then; nothing else is affected)
- [ ] Version bumped in all three files (`npm run bump` does it)
- [ ] Tried the draft release's installer on a Windows machine
