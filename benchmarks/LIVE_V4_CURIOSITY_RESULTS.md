# Locira SOTA v4.0 Benchmark Results

- **Mode:** `live`
- **Overall Passed:** `False`

| Track | Key Metrics | Passed |
| :--- | :--- | :---: |
| **1. LoCoMo-Micro** | Baseline `0%` -> Locira v4 `75%` (p50 `1.427 ms`) | `False` |
| **2. LongMemEval-Micro (Bi-Temporal)** | Supersession `True`, `--as-of` Recovery `True` | `True` |
| **3. 4-Pillar v2** | Zero-overlap paraphrase `True`, 120-distractor precision/isolation `True`, Quarantine `True`, Sleep weights `True` (`1.244 ms`) | `True` |
| **4. Bounded CRSI 5-Gates** | P8 zero-fix rejected `True`, Held-out floor `True`, Verifier `True`, Rollback `True` (`6.44 ms`) | `True` |
