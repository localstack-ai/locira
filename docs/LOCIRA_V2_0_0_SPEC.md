# Locira v2.0.0 Spec Summary

| Area | Files | Key Changes |
| :--- | :--- | :--- |
| **Storage & JSONL** | `pool.rs`, `jsonl.rs` | Safe WAL checkpoint + hot-swap restore; atomic PID+nonce JSONL temp files |
| **ONNX Reranker** | `locira-infer-onnx/src/lib.rs` | `LongestFirst` truncation, pad fallback IDs, `pos - neg` margin scoring |
| **Core Hygiene** | `belief.rs`, `mastery.rs`, `ambient.rs`, `scrubber.rs`, `attention.rs` | Heading stoplist, clamped salience, stricter scrubber, improved date rules |
| **Recall & Sleep** | `researcher.rs`, `sleep_llm.rs` | Permanent promotion guard, domain isolation, `model_schema`, collision audit |
| **Dream Lab** | `dream_sandbox.rs`, `dream.rs` | Isolated `bwrap`/git-shared sandbox, `dream_proposals`, atomic rollback |
| **Security & UI** | `locira-server/`, `locira-mcp/`, `locira-cli/`, `ui/` | Loopback `Origin` guard, 12-icon dock, Legend rail, slide-out drawer, 5s bolt reset |
| **Trainer & Plugins** | `trainer/`, `plugins/hermes/`, `plugins/pi/` | `arxiv_reader.py`, `--delta`, Dream tools, in-place retraining |
