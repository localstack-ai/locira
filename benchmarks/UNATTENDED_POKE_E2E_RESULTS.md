# Unattended Poke Dispatch E2E

Non-dry-run autonomous poke dispatch with `Qwen4-35B-A3B-Unbound` + CPU ONNX (`2026-12-11`).

- **Passed:** **`6/6`** in **`2,691.2 ms`** end-to-end.
- Verified: ONNX doctor, dispatch launch, MCP round-trip, poke marked `done`, provisional discovery created (`trust = 0.65`), and `discovery_share` queued (`score = 0.978`).
