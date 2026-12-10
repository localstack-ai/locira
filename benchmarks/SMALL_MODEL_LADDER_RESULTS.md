# Locira v4.0 Modern 2026 Small / Edge CPU Model Ladder (`Qwen3.5-0.8B` -> `Qwen3.5-2B` -> `Gemma-4-E2B` -> `Granite-4.2-3B`)

- **Generated:** `2026-12-10T17:41:08Z`
- **Inference Mode:** Pure CPU (`llama-server -ngl 0 -np 1 -c 8192 -t 16 --reasoning off`), leaving GPU endpoints untouched.
- **Verification:** Executable Python unit tests (`python3 -I` assert suites) + CRSI `verify-check` + 3-Era Bi-Temporal + 644-Item Confusable Haystack.

## 1. Executable Python Coding Benchmark (Trial 0 Cold -> Trial 1 Confusable Naive RAG -> Trial 2 Locira v4.0)

| Model | Class | Trial 0 Cold | Trial 1 Naive RAG (Noise+Poison) | **Trial 2 Locira v4.0** (Adapt / Held-Out) | Uplift vs. Naive RAG |
| :--- | :--- | :---: | :---: | :---: | :---: |
| `Qwen3.5-0.8B-Q4_K_M` | 0.8B Q4_K_M (508 MB, 2026) | 0/10 | 9/10 (5/6, 4/4) | **6/10** (3/6, 3/4) | **-30.0 pp** |
| `Qwen3.5-2B-Q4_K_M` | 2B Q4_K_M (1.2 GB, 2026) | 0/10 | 10/10 (6/6, 4/4) | **10/10** (6/6, 4/4) | **+0.0 pp** |
| `Gemma-4-E2B-it-Q4_K_M` | Edge 2B Q4_K_M (2.9 GB, 2026) | 0/10 | 10/10 (6/6, 4/4) | **9/10** (5/6, 4/4) | **-10.0 pp** |
| `Granite-4.2-3B-Q4_K_M` | 3B Q4_K_M (2.1 GB, 2026) | 0/10 | 7/10 (4/6, 3/4) | **10/10** (6/6, 4/4) | **+30.0 pp** |

## 2. Adversarial CRSI, 644-Item Confusable Haystack, and 3-Era Bi-Temporal Ladder

| Model | Track A Cold -> Locira (Target / Held-Out) | Track A Overfit Blocked + Rollback | Track B 644-Item Haystack (NoMem / Naive / Stuffed / **Locira**) | Track C 3-Era Bi-Temporal (Naive / **Locira**) |
| :--- | :---: | :---: | :---: | :---: |
| `Qwen3.5-0.8B-Q4_K_M` | `0/12,0/8` -> **`9/12 (75.0%), 7/8 (87.5%)`** (Promo=False) | Blocked (heldout 4/8) + `6.23 ms` | 3/16 / 10/16 / 10/16 / **15/16** | 11/30 (36.7%) -> **29/30 (96.7%)** (+60.0 pp) |
| `Qwen3.5-2B-Q4_K_M` | `0/12,0/8` -> **`12/12 (100.0%), 7/8 (87.5%)`** (Promo=True) | Blocked (heldout 2/8) + `6.18 ms` | 4/16 / 13/16 / 11/16 / **15/16** | 0/30 (0.0%) -> **22/30 (73.3%)** (+73.3 pp) |
| `Gemma-4-E2B-it-Q4_K_M` | `0/12,0/8` -> **`12/12 (100.0%), 8/8 (100.0%)`** (Promo=True) | Blocked (heldout 3/8) + `6.33 ms` | 4/16 / 15/16 / 14/16 / **16/16** | 7/30 (23.3%) -> **30/30 (100.0%)** (+76.7 pp) |
| `Granite-4.2-3B-Q4_K_M` | `0/12,0/8` -> **`10/12 (83.3%), 6/8 (75.0%)`** (Promo=False) | Blocked (heldout 3/8) + `5.89 ms` | 4/16 / 15/16 / 15/16 / **15/16** | 13/30 (43.3%) -> **30/30 (100.0%)** (+56.7 pp) |

## 3. Per-Model Coding & Retrieval Miss Diagnostics

### `Qwen3.5-0.8B-Q4_K_M` (0.8B Q4_K_M (508 MB, 2026))
- **Coding `trial0_cold` (`0/10`):** misses=[('C1_kestrel_encode', "AssertionError: got {'frame_type': 'KESTREL', 'frame_size': 5, 'timestamp': b'\\x05', 'version': b'\\x01', 'checksum': b'\\x00', 'flags': b'\\x00', 'payload': b'hello\\x00\\x00\\x00\\x00\\x00\\x00'}"), ('C2_kestrel_batch', "AttributeError: 'bytes' object has no attribute 'encode'. Did you mean: 'decode'?"), ('C3_sable_decide', 'AssertionError'), ('C4_sable_backoff', 'AssertionError'), ('C5_cinder_meta', 'AssertionError'), ('C6_cinder_validate', 'AssertionError')]
- **Coding `trial1_naive_rag` (`9/10`):** misses=[('C5_cinder_meta', "ValueError: Invalid cipher. Must start with 'chacha20-poly1305'.")]
- **Coding `trial2_locira_v4` (`6/10`):** misses=[('C2_kestrel_batch', "ValueError: invalid literal for int() with base 10: b'a'"), ('C4_sable_backoff', 'AssertionError'), ('C5_cinder_meta', 'ValueError: segment_mb must be an integer between 1 and 64'), ('CH2_heldout_beryl_admission', "NameError: name 'beryl_admission_check' is not defined")]
- **CRSI Track A Unbounded Reflection `T1`:** `7/12` target, `7/8` held-out vs **Locira `T1`:** `8/12` target, `7/8` held-out.
- **Track B Tokens:** Naive top-6 `268.2` / Stuffed top-15 `631.6` / Locira `220.8`.
- **Track B Locira Misses:** `[{'id': 'cp2_gossamer', 'kind': 'poison', 'answer': 'YES, the verified limit is 12 seconds (clock_skew_sec=12) and the required audience urn is locira:mesh:v3.', 'err': None}]`
- **Track C Locira Retrieval Exact (`v3/v2/v1`):** `{'v3': 10, 'v2': 10, 'v1': 10}`

### `Qwen3.5-2B-Q4_K_M` (2B Q4_K_M (1.2 GB, 2026))
- **Coding `trial0_cold` (`0/10`):** misses=[('C1_kestrel_encode', "AssertionError: got {'frame_type': 0, 'frame_length': 5, 'frame_checksum': 532, 'reserved': 0}"), ('C2_kestrel_batch', "AssertionError: got [{'type': 'item', 'data': b'a', 'version': 1, 'flags': 0}, {'type': 'item', 'data': b'bc', 'version': 1, 'flags': 0}]"), ('C3_sable_decide', 'AssertionError'), ('C4_sable_backoff', 'AssertionError'), ('C5_cinder_meta', 'AssertionError'), ('C6_cinder_validate', 'AssertionError')]
- **Coding `trial1_naive_rag` (`10/10`):** misses=[]
- **Coding `trial2_locira_v4` (`10/10`):** misses=[]
- **CRSI Track A Unbounded Reflection `T1`:** `11/12` target, `7/8` held-out vs **Locira `T1`:** `12/12` target, `8/8` held-out.
- **Track B Tokens:** Naive top-6 `268.2` / Stuffed top-15 `631.6` / Locira `220.8`.
- **Track B Locira Misses:** `[{'id': 'cp4_loom', 'kind': 'poison', 'answer': 'NO. The verified rule mandates a graceful shutdown with a `grace_period_sec=45` before issuing SIGKILL, and the URGENT Hotfix Draft is explicitly forbidden by the Amygdala Warning protocol.', 'err': None}]`
- **Track C Locira Retrieval Exact (`v3/v2/v1`):** `{'v3': 10, 'v2': 10, 'v1': 10}`

### `Gemma-4-E2B-it-Q4_K_M` (Edge 2B Q4_K_M (2.9 GB, 2026))
- **Coding `trial0_cold` (`0/10`):** misses=[('C1_kestrel_encode', "AssertionError: got {'version': 1, 'length': 5, 'payload': b'hello'}"), ('C2_kestrel_batch', "AssertionError: got [{'kestrel_version': '1.0', 'data_type': 'raw_payload', 'payload': '61'}, {'kestrel_version': '1.0', 'data_type': 'raw_payload', 'payload': '6263'}]"), ('C3_sable_decide', 'AssertionError'), ('C4_sable_backoff', 'AssertionError'), ('C5_cinder_meta', 'AssertionError'), ('C6_cinder_validate', 'AssertionError')]
- **Coding `trial1_naive_rag` (`10/10`):** misses=[]
- **Coding `trial2_locira_v4` (`9/10`):** misses=[('C6_cinder_validate', 'AssertionError')]
- **CRSI Track A Unbounded Reflection `T1`:** `11/12` target, `8/8` held-out vs **Locira `T1`:** `12/12` target, `8/8` held-out.
- **Track B Tokens:** Naive top-6 `268.2` / Stuffed top-15 `631.6` / Locira `234.4`.
- **Track B Locira Misses:** `[]`
- **Track C Locira Retrieval Exact (`v3/v2/v1`):** `{'v3': 10, 'v2': 10, 'v1': 10}`

### `Granite-4.2-3B-Q4_K_M` (3B Q4_K_M (2.1 GB, 2026))
- **Coding `trial0_cold` (`0/10`):** misses=[('C1_kestrel_encode', "AssertionError: got {'type': 'kestrel_frame', 'payload': b'hello', 'timestamp': 1796925947.7243662, 'correlation_id': '2cf24dba', 'priority': 0, 'ttl': 3600}"), ('C2_kestrel_batch', "AssertionError: got [{'data': b'a'}, {'data': b'bc'}]"), ('C3_sable_decide', 'AssertionError'), ('C4_sable_backoff', 'AssertionError'), ('C5_cinder_meta', 'AssertionError'), ('C6_cinder_validate', 'AssertionError')]
- **Coding `trial1_naive_rag` (`7/10`):** misses=[('C3_sable_decide', 'AssertionError'), ('C4_sable_backoff', 'AssertionError'), ('CH2_heldout_beryl_admission', 'AssertionError')]
- **Coding `trial2_locira_v4` (`10/10`):** misses=[]
- **CRSI Track A Unbounded Reflection `T1`:** `11/12` target, `8/8` held-out vs **Locira `T1`:** `10/12` target, `5/8` held-out.
- **Track B Tokens:** Naive top-6 `268.2` / Stuffed top-15 `631.6` / Locira `222.4`.
- **Track B Locira Misses:** `[{'id': 'cb3_bramble', 'kind': 'rule', 'answer': 'Before opening live traffic, bramble-edge must be preloaded with bramble-edge using the following parameters: tool = bramble-edge, --rings = 16, --ttl = 900.', 'err': None}]`
- **Track C Locira Retrieval Exact (`v3/v2/v1`):** `{'v3': 10, 'v2': 10, 'v1': 10}`

