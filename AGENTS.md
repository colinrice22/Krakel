# AGENTS.md — Krakel contributor guardrails

## Project

Krakel is a native Rust Windows desktop music suite: lightweight desktop player
(Iced `tiny-skia` software renderer, 0 MB VRAM), headless Tokio daemon, Spotify
Soloist 2.0 Connect playback, Spotify Personal-tier Web API (Dec 2026), local
library playback, Krakel Desk (Galaxy S7 over `127.0.0.1:8787`), and Krakel Sync
(self-hosted SpotiSync on Ubuntu).

Brand: **Krakel**. Exclusive identity: jagged, tactile, crisp button-click /
vinyl-crackle early-2000s hardware energy. Two built-in faceplates:
`olive_poly` (Scuffed Olive Polycarbonate) and `aquatic_oel` (Frosted Aquatic OEL).
Never use hacker/Matrix, cyberpunk, generic dark SaaS, or Spotify-clone visuals.

## Non-negotiable rules

1. Keep every Rust file **under 350 lines** (including tests). SpotiSync edits stay
   **under 250 lines** and never add Node/JS, runtime-checked SQLx, append-only
   migrations, loopback `127.0.0.1:8788`, `/sync/*`, `/var/lib/spotisync/music`.
2. `crates/krakel-{model,webapi,lyrics,sync,local-index}` are 100% pure Rust:
   no Windows, UI, Iced, Soloist, or keyring dependencies.
3. Default tests are 100% offline. **Never-delete-tests rule:** never delete or
   skip unit tests to pass checks; fix the code or update the expectation.
4. **Zero shipped secrets rule:** never log, print, commit, or paste secrets
   (Soloist API key, Spotify Client ID, tokens, device token, private SSH keys,
   personal URLs/UDIDs). Shipped defaults contain zero personal URLs or keys and
   all opt-in features stay off for a clean friend install. Store secrets in
   Windows Credential Manager via `krakel-os::secrets`.
5. Keep `D:\Documents\SpotiSync` independent; reference `D:\Documents\SpotifyDeskController`
   only for WS protocol semantics, lyrics cache shape, bridge feature toggles, and
   ADB/power wake-sleep logic. Its WET DECK/Foggy Brutalist S7 UI is scrapped.
6. No Node/npm/React/Vite/esbuild/JS/CSS build step in this workspace.
7. Run verification through the scripts: `just check`, `just test`, `just audit`.
8. Update `GOTCHAS.md` with verified flags/quirks and `TASKS.md` when milestones move.
9. **Wave 2–8 rules:** every new crate is added to workspace `members`, uses
   workspace lints/deps, keeps shared contracts in `krakel-model`, and preserves
   the pure-crate boundary. `krakel-ios-usb` is the Wave 2 USB iOS sync crate;
   `sqlx` is runtime-checked SQLite only (`query`/`query_as`), never compile-time
   `query!`, and `wiremock`/`tempfile` are dev-only dependencies. `lofty` handles
   local tag/metadata reads and `notify` handles library filesystem watching.
10. **Bare-copy rule:** copy bare source files/directories only when seeding a
    worktree or porting a crate — never copy `target/`, `config.local.json`, key
    material, or other generated/local artifacts.

## Layout

- `crates/krakel-model` — unified `PlayerState`, `Track`, `Command`, `AppConfig`, toggles.
- `crates/krakel-webapi` — pure Spotify Web API client (PKCE, `/me`, search, library, playlists, recent).
- `crates/krakel-lyrics` — LRC/lyrics types and parsing (LRCLIB/NetEase).
- `crates/krakel-sync` — Krakel Sync manifest/file client (`/sync/*`).
- `crates/krakel-local-index` — local audio library index.
- `crates/krakel-soloist` — Soloist process + WebSocket protocol.
- `crates/krakel-audio` — local playback engine (rodio/symphonia later).
- `crates/krakel-desk-bridge` — S7 Desk HTTP/WS bridge on `127.0.0.1:8787`.
- `crates/krakel-os` — keyring secrets, paths, AUMID/lifecycle helpers.
- `crates/krakel-daemon` — headless Tokio daemon and Spike 1 runner.
- `crates/krakel-ui` — Iced `tiny-skia` disposable window + faceplates (later).
- `crates/krakel-ios-usb` — Wave 2 USB iOS sync scaffold (`krakel-ios-usb`).
- `assets/faceplates/{olive_poly,aquatic_oel}` — 9-slice/3-state placeholder assets.
- `scripts/*` + `justfile` — terse verification/deploy/spike scripts.

## Commands

```sh
just check     # fmt check + cargo check + clippy -D warnings
just test      # cargo test --workspace (offline)
just audit     # line limits, purity, no JS
just spike1    # Milestone 1 live verification runner
just deploy-check
```

## Locked identities

- Desktop master player: `krakel.exe`, AUMID `ColinRice.Krakel.Desktop`,
  Soloist device `Krakel PC`, Start Menu `Krakel.lnk`.
- Library service: Krakel Sync (rebrands SpotiSync UI header; keeps `/var/lib/spotisync/*`).
- S7 Desk Controller: Krakel Desk (`127.0.0.1:8787`, USB `adb reverse`).
- Future iOS client: Krakel Mobile (`xyz.colinrice.krakel`).
- Two modes: Mode A compact Master Deck; Mode B expanded Full Workbench.
