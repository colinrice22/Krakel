# Krakel GOTCHAS

Verified facts and sharp edges. Append discoveries; never store secrets here.

## Spotify Soloist 2.0 (Windows x86_64)

- Official archive (verified download 2026-12-17):
  `https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip`
- Installed to `%LOCALAPPDATA%\Krakel\bin\`: `soloist.exe`, `CHANGELOG.md`,
  `THIRD_PARTY_LICENSES.txt`. Extracted (`unzip`), never run from the ZIP.
- Installed build: `soloist 2.0.0.35 build 1797444105 (20261216) (g9ed23c064a) (windows/x86_64)`.
- Builds expire 90 days after build date; expired builds exit with code `10`.
  Refresh the ZIP periodically (`download-soloist` step in deploy notes).
- API key: Premium account required to generate. `setup-api-key` reads the key
  from **stdin**, saves it, and later runs use it when `--api-key` is absent.
  Preferred launch path: store key in Windows keyring, pipe it to
  `soloist setup-api-key --data-dir <dir>`, then spawn Soloist without `-k` so
  the secret never appears in the process command line.
- Verified `--help` flags (2.0.0.35):
  - `-n, --device-name <name>` (required; Krakel uses `Krakel PC`)
  - `-D, --data-dir <path>` (default `%LOCALAPPDATA%/soloist/data`)
  - `-C, --cache-dir <path>` (default `%LOCALAPPDATA%/soloist/cache`)
  - `-z, --cache-size <MB>` (0 = no limit, else >= 100)
  - `-d, --audio-device <device>` — Windows: WASAPI endpoint ID
  - `-i, --initial-volume <n>` (0-100, default 40 per help)
  - `-w, --ws <addr>:<port>` (port 0 = OS-assigned; writes `<data-dir>/ws.port`
    and docs also list `ws.addr`; files removed on shutdown)
  - `-k, --api-key <key>` (overrides stored key for this run)
  - `-s, --single-track <uri>` (Premium required in 2.0; one URI only)
  - `-p, --pair` (Connect pairing, stores session, exits)
  - `-v, --verbose`, `-V, --version`, `-h, --help`
  - `setup-api-key [--data-dir <path>]`, `ctl <command> [options]`
- CHANGELOG 2.0.0: follows Windows default audio output changes when
  `--audio-device` is unset; single-track mode requires Premium; WS `deactivate`
  exits Soloist during single-track; single-track rejects queue/play-session cmds.
- CHANGELOG 1.4.0: `setup-api-key`; fixed Windows crash with >8 IPv4 addresses;
  `--audio-device` added (`--pipewire-device` deprecated on Linux).
- `soloist ctl`: `status`, `now [--json]`, `queue [n]`, `trace`, `play [uri]`,
  `pause`, `next`, `prev`, `seek <ms>`, `volume <0-100>`, `shuffle <on|off>`,
  `repeat <off|context|track>`, `add-to-queue <uri>`, `activate`, `deactivate`.
- WebSocket API (`--ws`) has **no auth/TLS/Origin checks** — bind loopback only.
  On connect server sends `auth_state`, then `playback_state` if logged in.
  Command shape: `{"type":"command","command":"play","uri":"..."}`.
  Control replies are `command_result`; failures are `error` (connection stays open).
  Playback changes are async events (`playback_changed`, `track_changed`, etc.).
- Repeat needs two commands: `set_repeat_track` and `set_repeat_context`.
  `off` = both false; `context` = context true/track false; `track` = track true/context false.
- Volume is 0-100 (not 0..1). `play.uri` accepts track/album/playlist/episode;
  `add_to_queue.uri` accepts track only. `activate` selects Soloist as Connect device.
- `get_queue` supports optional `limit` (0 = all); broadcasts cap queue_changed at 10.
- Live Spike 1 verified (2026-12-17, build 2.0.0.35):
  - `setup-api-key` via stdin persists to
    `%LOCALAPPDATA%\Krakel\soloist\data\credentials\api_key` (64 bytes). Windows
    keyring service `Krakel` holds the Soloist API key, Spotify Client ID, and
    refresh token; spawn Soloist without `-k` so the key never appears in argv.
  - `-w 127.0.0.1:0` writes the OS-assigned port to `<data-dir>/ws.port` and
    `ws.addr`. Stale endpoint files are removed on spawn but remain after an
    abrupt kill.
  - `Krakel PC` appears in the Spotify app device picker; pairing emits
    `auth_state{logged_in:true}`. Initial `get_state` was
    `status=idle volume=40 is_active=false`.
  - **Activate handshake:** send `activate` and wait for
    `command_result{command:"activate"}` (or `device_changed is_active=true` /
    `playback_state is_active=true`) before `play`. Sending `play` immediately
    after `activate` failed to start playback; waiting fixed it
    (`playback_state status=playing speed=1`).
  - Liked Songs: `play` with `spotify:user:<account_id>:collection` was accepted
    with no `error`; `playback_state.context.uri` resolved to
    `spotify:playlist:37i9dQZF1F5p3rmiWPIYgZ` with `status=playing`. The
    `/me/tracks` URI batch fallback is not required.
  - `error` events keep the WS connection open; surface `message` instead of
    treating a missing playback event as a generic timeout.

## Spotify Web API (Dec 2026 Personal tier)

- OAuth PKCE redirect for Krakel: `http://127.0.0.1:43821/callback` (loopback).
  Add exact redirect URI to the Developer Dashboard app; no client secret.
  Refresh-token grant works and the refresh token is stored in keyring `Krakel`.
- Live Dec 2026 Personal-tier checks (verified 2026-12-17):
  - `GET /me` returned `id`, but `product` and `country` were absent (model
    deserializes them as `None` / "unknown"); do not rely on `product` to infer
    Premium.
  - `GET /search?best_match=true&limit=3` works; `best_match.items` yields the
    top track URI (`spotify:track:...`). `playlists.items` can contain `null`
    entries — skip nulls while deserializing. One request returned transient
    HTTP 502 and succeeded on retry.
  - `GET /me/library?limit=50&offset=0` returned HTTP 405 (not 400/404).
    Legacy fallback `GET /me/tracks?limit=50&offset=0` works and returned
    50 items / 50 liked track URIs.
  - `GET /playlists/{id}/items?limit=5&offset=0` works (new `/items` path, not
    `/tracks`); returned items=5, total=142.
  - `GET /me/player/recently-played?limit=5` works with
    `user-read-recently-played`; returned 5 items and omitted `total` from the
    body (deserialized default 0). Wrapped/history check uses this endpoint.
- Liked Songs playback on Soloist: `spotify:user:<account_id>:collection`
  accepted directly; `play` + `add_to_queue` liked-track batch remains the
  fallback if a future Soloist build rejects the collection URI.

## Local reference repos (do not break)

- `D:\Documents\SpotiSync`: independent Rust Axum/SQLite app. Rules: <250 lines/file,
  no Node/JS, runtime-checked SQLx, append-only migrations, loopback 8788,
  preserve `/sync/*` and `/var/lib/spotisync/music`.
- `D:\Documents\SpotifyDeskController`: reference only for `packages/shared` WS
  protocol, `lyrics.ts` (LRCLIB + NetEase, 6h miss / 30d hit cache), bridge
  feature toggles, ADB `track-devices` framing + `adb reverse`, power sentinel.
  Old WET DECK/Foggy Brutalist S7 UI is scrapped.
- Feature toggles default-on except `largeText`, `remainingTime`; missing or
  explicit `false` disables an entry (SpotifyDeskController `config.ts`).

## Remote server (SpotiSync / Krakel Sync)

- SSH alias `ubuntu-minecraft` from `~/.ssh/config`; never echo private keys.
- Live: hostname `main-vcn`, Ubuntu 22.04.5 LTS aarch64, Docker container
  `spotisync` (`spotisync:local`) on `127.0.0.1:8788`, restart `unless-stopped`.
- Mounts: `/var/lib/spotisync/data` -> data, `/var/lib/spotisync/music` -> music,
  `/var/lib/spotisync/work` -> work. Navidrome reads `/var/lib/spotisync/music`.
- `/sync/manifest` and `/sync/file/{id}/{filename}` require Bearer
  `SPOTISYNC_DEVICE_TOKEN`; preserve these paths and volumes on rebrand.

## Windows build notes

- `just` installed at `C:\Users\cdawg\.local\bin\just.exe` (1.59.0).
- No `cmake` on PATH: use `reqwest 0.12` with `native-tls` (schannel), not
  `reqwest 0.13` default rustls/aws-lc-rs.
- Opening OAuth URLs on Windows: `cmd /C start "" <url>` splits on `&` because
  Rust passes URLs without spaces unquoted, so query params get executed as
  commands. Use `rundll32.exe url.dll,FileProtocolHandler <url>` (no shell) for
  URLs containing `&`.
- `krakel-os` uses keyring crate v3 (`windows-native` feature on Windows) via
  `keyring::Entry::new(service, user)`. Service name: `Krakel`.
