---
name: krakel-verify
description: Verify Krakel changes with the required check, test, and audit scripts.
---

# Krakel verification

Run from `D:\Documents\Krakel`:

```sh
just check     # scripts/check.ps1: fmt check + cargo check + clippy -D warnings
just test      # scripts/test.ps1: offline workspace tests
just audit     # scripts/audit-lines.ps1: <350 lines/rs, pure crates, no JS/CSS
```

Rules:
- Never delete unit tests to make checks pass.
- Keep default tests offline; no network or audio device required.
- If a file reaches 350 lines, split it before finishing.
- Check `scripts/deploy-ubuntu.sh check` only when touching remote sync work.
