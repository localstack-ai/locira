# Locira v4.0 Executable Python Coding Verification Results

- **Generated:** `2026-12-10T18:53:39Z`
- **Verification:** Isolated `python3 -I` unit-test execution (`assert` suites, zero string-matching shortcuts)

| Model | Trial 0 Cold (Total / Adapt / Held-Out) | Trial 1 Confusable Naive RAG (Total / Adapt / Held-Out) | Trial 2 Locira v4.0 (Total / Adapt / Held-Out) | Uplift vs. Naive RAG |
| :--- | :---: | :---: | :---: | :---: |
| `Qwen3.5-0.8B-Q4_K_M` | 0/10 (0/6, 0/4) | 9/10 (5/6, 4/4) | **7/10** (**4/6**, **3/4**) | **-20.0 pp** |

## Error & Execution Diagnostics

### `Qwen3.5-0.8B-Q4_K_M`
- **trial0_cold (`0/10`):** misses=10
  - `C1_kestrel_encode`: AssertionError: got {'frame_type': 'KESTREL', 'frame_size': 5, 'timestamp': b'\x05', 'version': b'\x01', 'checksum': b'\x00', 'flags': b'\x00', 'payload': b'hello\x00\x00\x00\x00\x00\x00'}
  - `C2_kestrel_batch`: AttributeError: 'bytes' object has no attribute 'encode'. Did you mean: 'decode'?
  - `C3_sable_decide`: AssertionError
  - `C4_sable_backoff`: AssertionError
  - `C5_cinder_meta`: AssertionError
- **trial1_naive_rag (`9/10`):** misses=1
  - `C5_cinder_meta`: ValueError: Invalid cipher. Must start with 'chacha20-poly1305'.
- **trial2_locira_v4 (`7/10`):** misses=3
  - `C1_kestrel_encode`: AssertionError: got {'header': 'X-Mesh-Epoch: 5', 'len': 5, 'checksum': '3610a686'}
  - `C2_kestrel_batch`: AssertionError: got [{'header': 'X-Mesh-Epoch: 47', 'len': 9, 'checksum': 'e02fa872'}, {'header': 'X-Mesh-Epoch: 47', 'len': 10, 'checksum': '9547762e'}]
  - `CH2_heldout_beryl_admission`: NameError: name 'beryl_admission_check' is not defined

