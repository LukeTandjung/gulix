# Vendored codehygiene skill

- Source: https://github.com/brianbell-x/codehygiene
- Commit: `c14c3cd9b120af89f417ba24e91aae960806cedc`
- Copied path: `codehygiene/`
- Destination: `.agents/skills/codehygiene/`
- Entry points: `SKILL.md`, `__main__.py`, `engine.js`, `wsp.mjs`
- Weights & packs: `weights.npz` (10.08 KiB ternary grid model), `behavioral.wsp` (7.57 KiB MICROWSP pack)
- License: upstream MIT license in `LICENSE`

The upstream skill and runtime files are copied unchanged as a repository-scoped Agent Skill (`.agents/skills/codehygiene/SKILL.md`). Coding agents discover it automatically for touched-diff structural and behavioral readability checks (`python3 .agents/skills/codehygiene <touched-files> --pack behavioral --check --no-color --no-update-check`), while `.agents/**` is excluded from repository formatting, linting, and unused-code checks.

Update by staging a new upstream revision separately, reviewing the diff, and updating the commit hash above.
