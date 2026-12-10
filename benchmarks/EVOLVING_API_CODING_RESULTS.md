# Locira v4.0 Evolving-API Executable Coding Benchmark (`v1 -> v2 -> v3`)

- **Generated:** `2026-12-10T18:57:51Z`
- **Setup:** 4 breaking Python APIs across 3 real eras (`t1 -> t2 -> t3`) with neutral titles + 120 same-entity PR noise episodes; isolated `python3 -I` unit tests.

| Model | Naive Flat RAG (`v3 / v2 / v1`, Total) | **Locira v4.0 (`v3 / v2 / v1`, Total)** | Uplift vs. Naive RAG |
| :--- | :---: | :---: | :---: |
| `Granite-4.2-3B-Q4_K_M` | `2/4, 1/4, 0/4` (**3/12**, 25.0%) | `4/4, 4/4, 4/4` (**12/12**, **100.0%**) | **+75.0 pp** |
| `Inkling-2-Mini-IQ4R` | `2/4, 0/4, 0/4` (**2/12**, 16.7%) | `4/4, 4/4, 4/4` (**12/12**, **100.0%**) | **+83.3 pp** |
| `Qwen4-35B-A3B-Unbound` | `3/4, 0/4, 3/4` (**6/12**, 50.0%) | `4/4, 4/4, 4/4` (**12/12**, **100.0%**) | **+50.0 pp** |

## Error Diagnostics

### `Granite-4.2-3B-Q4_K_M`
- Naive misses (9): `[{'id': 'kestrel_packet_v3', 'reason': 'AssertionError'}, {'id': 'kestrel_packet_v2', 'reason': 'AssertionError'}, {'id': 'kestrel_packet_v1', 'reason': 'AssertionError'}, {'id': 'sable_throttle_v2', 'reason': 'AssertionError'}, {'id': 'sable_throttle_v1', 'reason': 'AssertionError'}, {'id': 'cinder_envelope_v2', 'reason': 'AssertionError'}]`
- Locira misses (0): `[]`

### `Inkling-2-Mini-IQ4R`
- Naive misses (10): `[{'id': 'kestrel_packet_v3', 'reason': 'AssertionError'}, {'id': 'kestrel_packet_v2', 'reason': 'SyntaxError: leading zeros in decimal integer literals are not permitted; use an 0o prefix for octal integers'}, {'id': 'kestrel_packet_v1', 'reason': 'SyntaxError: unterminated string literal (detected at line 3)'}, {'id': 'sable_throttle_v3', 'reason': 'SyntaxError: unterminated string literal (detected at line 1)'}, {'id': 'sable_throttle_v2', 'reason': 'SyntaxError: unterminated string literal (detected at line 7)'}, {'id': 'sable_throttle_v1', 'reason': 'SyntaxError: leading zeros in decimal integer literals are not permitted; use an 0o prefix for octal integers'}]`
- Locira misses (0): `[]`

### `Qwen4-35B-A3B-Unbound`
- Naive misses (6): `[{'id': 'kestrel_packet_v3', 'reason': 'AssertionError'}, {'id': 'kestrel_packet_v2', 'reason': 'AssertionError'}, {'id': 'kestrel_packet_v1', 'reason': 'SyntaxError: unterminated triple-quoted string literal (detected at line 71)'}, {'id': 'sable_throttle_v2', 'reason': 'AssertionError'}, {'id': 'cinder_envelope_v2', 'reason': 'AssertionError'}, {'id': 'opal_token_v2', 'reason': 'SyntaxError: unterminated triple-quoted string literal (detected at line 12)'}]`
- Locira misses (0): `[]`

