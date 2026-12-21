# Real Hermes CLI Poke Dispatch E2E

Live `hermes chat -Q --oneshot` test with `Qwen4-35B-A3B-Unbound` + CPU ONNX (`2026-12-11`, `100.4 s`).

- **Passed:** **`4/7`** (`doctor_onnx_active`, `hermes_mcp_config`, `command_shape`, `saved_discovery`).
- **Saved:** `3` `self_researched` discoveries via `locira mcp`.
- **Miss:** hit `max_turns = 20` before calling `locira_poke_resolve`, leaving the poke `open` (`dispatch_launched` / `exit_clean` / `resolved_done` = `False`).
