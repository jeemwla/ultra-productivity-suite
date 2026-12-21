# Security policy

## Supported versions

Use [Releases](https://github.com/jeemwla/ultra-productivity-suite/releases) to check your installation format. GitHub Latest tracks the Ultra Suite bundle. Standalone apps have a separate release. Check for updates manually if your app does not show an update notice. Older installers do not receive separate patches.

## Reporting a vulnerability

Please report security problems privately through [Report a vulnerability](https://github.com/jeemwla/ultra-productivity-suite/security/advisories/new) on the Security tab. Public issues, discussions and pull requests are visible to everyone and are not the right place for an unfixed problem.

A useful report includes:

- the app or bundle name and version from Windows Settings > Apps > Installed apps
- what an attacker can do, and what access they need first (local user, same network, a web page in a browser)
- steps or a small proof of concept
- whether the problem needs the Public or the Dev edition

Areas of particular interest are the local API guard in the background service, the updater and installer, local WebSocket endpoints, and anything that could stop Code Red Alarm from ringing.

The maintainer works on this project alone and in spare time, so there is no fixed response deadline. Reports are acknowledged in the advisory thread, and a fix is coordinated there before any public disclosure. Credit is given in the advisory unless you ask otherwise.

## Verifying downloads

Compare the [download hash](../docs/INSTALL.md#verify-and-run) with the release notes. A GitHub build attestation identifies the build workflow, not a Windows publisher signature. The four stable 3.7.5 installers have GitHub build attestations. The native alpha.7 preview was built locally and has no attestation. To check an attested file with GitHub CLI:

```
gh attestation verify <installer.exe> --repo jeemwla/ultra-productivity-suite
```
