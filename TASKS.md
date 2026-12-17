# Krakel TASKS

## Milestone 0 — Bootstrap (in progress)

- [x] Workspace `Cargo.toml` + 11 crate skeletons.
- [x] `krakel-model` unified model + offline tests.
- [x] Faceplate asset placeholders (`assets/faceplates/{olive_poly,aquatic_oel}`).
- [x] Guardrails: `AGENTS.md`, `GOTCHAS.md`, `TASKS.md`, `.zed/skills/*`.
- [x] Verification scripts: `justfile`, `scripts/check.ps1`, `scripts/test.ps1`,
      `scripts/audit-lines.ps1`, `scripts/register-aumid.ps1`, `scripts/deploy-ubuntu.sh`.
- [x] `just check && just test && just audit` green.

## Milestone 1 — Spike 1 (live PASS 2026-12-17)

- [x] Download Soloist 2.0.0.35 to `%LOCALAPPDATA%\Krakel\bin\`, inspect
      `CHANGELOG.md` + `--help`, document flags/quirks in `GOTCHAS.md`.
- [x] Spike 1 runner (`just spike1`) scaffold: keyring secrets, PKCE OAuth on
      `http://127.0.0.1:43821/callback`, Web API checks, Soloist WS/playback checks.
- [x] Live secrets in Windows keyring: Spotify Soloist API key + Spotify Client ID
      (user-provided, never echoed).
- [x] One-time browser OAuth tap + Spotify Connect pairing tap (`Krakel PC`).
- [x] Execute Spike 1 live; append verified results (Liked Songs collection vs
      batch, `/me/library`, `/playlists/{id}/items`, recently-played) to `GOTCHAS.md`.

## Milestone 2 — Parallel worktrees (after Spike 1)

- [x] M2.0 shared contract sync on `main`: `Mixtape`/`MixtapeItem`, `TrackClip`,
      `PlayEvent`, `IosSyncStatus`/`IosDeviceConfig`, `SkinManifest`, opt-in
      `AppConfig` fields, `krakel-ios-usb` stub, Wave 2 workspace deps.
- [ ] Wave 2: daemon state machine + Soloist supervisor; `krakel-ios-usb` USB sync;
      opt-in Discord RPC/WASAPI visualizer/mechanical SFX/per-device volume.
- [ ] Wave 3: dual faceplate asset pack (9-slice PNGs + 3-state sprites) + Iced
      `tiny-skia` UI + `SkinManifest` loader.
- [ ] Wave 4: Krakel Desk S7 bridge on `127.0.0.1:8787` with faceplate sync.
- [ ] Wave 5: Krakel Sync rebrand + Ubuntu deploy preserving `/var/lib/spotisync/*` + `/sync/*`.
- [ ] Wave 6: local library index/audio (`lofty`, `notify`) + lyrics (LRCLIB/NetEase).
- [ ] Wave 7: queue/recently played, `PlayEvent` history, clips and mixtapes.
- [ ] Wave 8: AUMID registration + release packaging.

## Guardrails added in M2.0

- Bare-copy rule: worktree/crate seeds copy bare source only (no `target/`,
  local config, keys, or generated artifacts).
- Zero shipped secrets rule: defaults ship zero personal URLs/keys/tokens/UDIDs.
- Never-delete-tests rule: fix code or expectations; never remove tests to pass.
