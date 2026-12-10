# Locira v4.0 Executable Python Coding Verification Results

- **Generated:** `2026-12-10T18:16:25Z`
- **Verification:** Isolated `python3 -I` unit-test execution (`assert` suites, zero string-matching shortcuts)

| Model | Trial 0 Cold (Total / Adapt / Held-Out) | Trial 1 Confusable Naive RAG (Total / Adapt / Held-Out) | Trial 2 Locira v4.0 (Total / Adapt / Held-Out) | Uplift vs. Naive RAG |
| :--- | :---: | :---: | :---: | :---: |
| `Inkling-2-Mini-IQ4R` | 0/10 (0/6, 0/4) | 10/10 (6/6, 4/4) | **10/10** (**6/6**, **4/4**) | **+0.0 pp** |
| `Qwen4-35B-A3B-Unbound` | 0/10 (0/6, 0/4) | 10/10 (6/6, 4/4) | **10/10** (**6/6**, **4/4**) | **+0.0 pp** |

## Error & Execution Diagnostics

### `Inkling-2-Mini-IQ4R`
- **trial0_cold (`0/10`):** misses=10
  - `C1_kestrel_encode`: NotImplementedError: Kestrel Wire Frame Encoder specification is not provided.
  - `C2_kestrel_batch`: NotImplementedError: Kestrel Wire Frame Encoder specification is not provided in the context; the exact internal encoding cannot be implemented without it.
  - `C3_sable_decide`: AssertionError
  - `C4_sable_backoff`: SyntaxError: unterminated string literal (detected at line 1)
  - `C5_cinder_meta`: AssertionError
- **trial1_naive_rag (`10/10`):** misses=0
- **trial2_locira_v4 (`10/10`):** misses=0

### `Qwen4-35B-A3B-Unbound`
- **trial0_cold (`0/10`):** misses=10
  - `C1_kestrel_encode`: NameError: name 'encode_kestrel_frame' is not defined
  - `C2_kestrel_batch`: SyntaxError: unterminated string literal (detected at line 36)
  - `C3_sable_decide`: NameError: name 'decide_action' is not defined
  - `C4_sable_backoff`: AssertionError
  - `C5_cinder_meta`: SyntaxError: unterminated string literal (detected at line 6)
- **trial1_naive_rag (`10/10`):** misses=0
- **trial2_locira_v4 (`10/10`):** misses=0

