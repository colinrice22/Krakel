---
name: krakel-secrets
description: Handle Krakel secrets and Spike 1 live prerequisites without leaking them.
---

# Krakel secrets and Spike 1

Secrets live in Windows Credential Manager via `krakel-os::secrets` (service `Krakel`):
- `spotify-soloist-api-key`
- `spotify-client-id`
- `spotify-refresh-token`
- `spotifysync-device-token`

Never echo, log, paste, commit, or put secrets in command arguments.
Soloist: pipe the API key on stdin to `soloist setup-api-key --data-dir <dir>`,
then launch `soloist.exe` without `-k`.

Spike 1 needs user-only input:
1. Spotify Soloist API key (Premium Developer dashboard).
2. Spotify Developer Client ID with redirect `http://127.0.0.1:43821/callback`.
3. One-time browser OAuth tap and Spotify Connect pairing to device `Krakel PC`.

Use `just spike1 status` to check presence (never prints values).
