# Publish Rustube

## Keep the signing key

The original production key lives in `${XDG_DATA_HOME:-$HOME/.local/share}/rustube-signing/`. Back up both `release.p12` and `password` in secure storage. Never commit them or add them to release assets. Future updates need the same certificate. The public SHA-256 fingerprint is pinned in [release-cert.sha256](native/release-cert.sha256).

`bash native/release.sh init` is for a **new signing identity only**. It refuses to overwrite an existing directory. For Rustube, restore the original key from backup on any new machine. A fork needs its own application ID, update URL and certificate fingerprint.

## Build locally

Use the [Android prerequisites](README.md) and the original production key.

```sh
bash native/release.sh all
python3 native/verify.py release
```

For a custom signing environment, set `RUSTUBE_KEYSTORE` to an absolute path and supply `RUSTUBE_KEY_ALIAS`, `RUSTUBE_STORE_PASSWORD` and `RUSTUBE_KEY_PASSWORD`. Run `bash native/build.sh all release`. The certificate must match the pinned fingerprint.

The release files are the five `Rustube-*.apk` files and their `.sha256` files in `native/target/release/`. Include the original `ffmpeg-8.1.4.tar.xz` and `lame-3.100.tar.gz` from `native/target/` when distributing the APKs. The build instructions and notices are in [THIRD_PARTY.md](THIRD_PARTY.md).

## Check downloads on a device

Use the debug APK and two public samples you can save. Its private queue and Downloads/Rustube-debug folder are separate from the release app.

1. Start a video, share a second link from YouTube while the first is active and tap **Add to queue**. Check that one item is active and one waiting.
2. Leave Rustube. Check the progress notification, hold the waiting job and confirm only the first file finishes. Tap the notification to review the held queue, then tap **Start**.
3. Queue an unavailable link followed by a working one. Check that the second file saves and the first remains in Queue with **Retry** and **Dismiss**. Compare the result summary to the saved files.
4. Deny notifications and repeat the background check. Reopen Rustube and check Library for the completed files.

## Configure GitHub Actions once

The [workflow](.github/workflows/rustube.yml) signs production APKs only for a matching version tag. Branch builds use a separate application ID and a debug key. A missing signing secret fails the tag job. Protect release tags and restrict workflow edits to trusted maintainers.

Run these commands only if you want the GitHub repository to hold the signing credentials as Actions secrets. Check the destination and use an authenticated GitHub CLI with permission to manage repository secrets. The password file is used for both PKCS12 passwords.

```bash
set -euo pipefail
keys="${XDG_DATA_HOME:-$HOME/.local/share}/rustube-signing"
repo=faisaljs/Rustube
base64 -w0 "$keys/release.p12" | gh secret set RUSTUBE_KEYSTORE_BASE64 --repo "$repo"
gh secret set RUSTUBE_KEY_ALIAS --repo "$repo" --body rustube
gh secret set RUSTUBE_STORE_PASSWORD --repo "$repo" < "$keys/password"
gh secret set RUSTUBE_KEY_PASSWORD --repo "$repo" < "$keys/password"
```

## Publish a version

1. Match the version in Cargo.toml, Cargo.lock, native/AndroidManifest.xml and the F-Droid recipe. Increment Android versionCode. Add the corresponding Fastlane changelog and review the privacy notice.
2. Commit the release changes, push the reviewed commit to main and wait for the Android workflow to pass. Confirm that the public release page points to the intended repository.
3. Tag that commit. For 1.3.0 run `git tag -a v1.3.0 -m 'Rustube 1.3.0'` followed by `git push origin v1.3.0`. Do not move a published tag.
4. Check that the [release](https://github.com/faisaljs/Rustube/releases) contains all five verified APKs, their checksums and the two source archives. The stable updater requires the universal APK, its GitHub asset digest, the same release signer and a higher version code. Prereleases are excluded.
5. For the first F-Droid submission, follow [the submission guide](fdroid/README.md).
