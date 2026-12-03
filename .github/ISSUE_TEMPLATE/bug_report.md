---
name: Bug Report
about: Report a crash, visual artifact, or performance regression in kaixabank
title: "[Bug]: "
labels: ["bug"]
---

> **Asset Policy:** Never attach or link proprietary game dumps, executables, decrypted assets, shader containers, or GDKX headers.

### Environment
- **CPU:** (e.g. AMD Ryzen 7 7800X3D)
- **GPU & Driver:** (e.g. AMD Radeon RX 7800 XT 16 GB, Adrenalin version)
- **System RAM & OS:** (e.g. 32 GB DDR5, Windows 11 Build 26300)
- **Preset Used:** (`presets/1_RX_7800_XT.bat` | `presets/2_Xbox_Series_X.bat` | Custom)
- **Build / Commit:** (`git rev-parse --short HEAD` or `kaixabank.exe` SHA-256)

### Summary
Describe the issue, affected scene (e.g. menu, interior, city, highway), and steps to reproduce.

### Telemetry / `last_run.log`
Attach or paste the relevant excerpt from `logs/last_run.log` (especially `ERROR`/`WARN` lines and `PHASE2_*` / `SUBMIT_TRACE` blocks if enabled). Ensure no private local paths are included.
