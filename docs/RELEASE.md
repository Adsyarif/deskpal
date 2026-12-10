# Releasing DeskPal

## One-time setup

1. Push this repo to GitHub.
2. `plugins.updater.endpoints` in `src-tauri/tauri.conf.json` points at `Adsyarif/deskpal`. Change it if the repo moves.
3. Add the repo secrets (Settings → Secrets and variables → Actions):
   - `TAURI_SIGNING_PRIVATE_KEY`: the contents of `%USERPROFILE%\.tauri\deskpal-updater.key`.
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: empty (the key was generated without a password).
4. Back up the private key somewhere safe. If it is lost, installed copies can no longer receive updates.

## Local installer builds

`createUpdaterArtifacts` is on, so `npm run tauri build` needs the signing key in the environment:

```bash
export TAURI_SIGNING_PRIVATE_KEY="$(cat "$USERPROFILE/.tauri/deskpal-updater.key")" TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
npm run tauri build
```

## Each release

1. Bump `version` in `src-tauri/tauri.conf.json` and `package.json`.
2. Commit, then tag and push: `git tag v0.2.1 && git push origin v0.2.1`.
3. The `Release` workflow builds the NSIS and MSI installers, signs the update bundle, and creates a draft GitHub Release with `latest.json`.
4. Review the draft and publish it. Installed apps find it through Settings → "Check for updates".

## Not covered

- Authenticode code signing of the installers. Without it, Windows SmartScreen warns on first install. It needs a code-signing certificate; add `bundle.windows.certificateThumbprint` or a `signCommand` when you have one.
- macOS and Linux builds.
