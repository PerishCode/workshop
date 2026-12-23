# Managed browser profiles

`workshop browser profile create demo --engine chromium --channel chromium` creates a profile under the Workshop state directory.

Use `workshop browser profile check demo --env` before a browser operation. The command validates the profile binding and reports environment values for `WORKSHOP_BROWSER_PROFILE`, `WORKSHOP_BROWSER_USER_DATA_DIR`, `WORKSHOP_BROWSER_ENGINE`, and `WORKSHOP_BROWSER_CHANNEL`.

`workshop browser profile login demo --url https://example.com` starts the configured headed browser with the managed data directory. A profile is bound to one engine and channel through `meta.json`. A different engine or channel is rejected.

`workshop browser profile show demo` reports metadata, its resolved path, and lock state. `list` reports all managed profiles. `remove demo` deletes a profile after its browser exits.

Profile names use lowercase letters, digits, dots, underscores, and hyphens. Personal browser data directories are refused, and live profile locks prevent concurrent use.
