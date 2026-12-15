#!/usr/bin/env python3
"""
Schema-verified scientific patcher for Part 1 & Part 2 of the Cosmology Memory Audit:
Applies all 5 primary-source corrections cleanly across:
  1. trainer/brains/emergent-spacetime-quantum/workspace/.locira/memory.db
  2. trainer/brains/emergent-spacetime-quantum/locira_home/permanent/brain.db
  3. ~/.locira/permanent/brain.db

Checkpoints WAL and backs up each SQLite DB before mutating rows, updates Playbook #1312
(and matching Cao et al. / Lambda-taxonomy playbooks), demotes stale "Cao et al." and
arXiv:2509.02945 "indistinguishable" nodes, overturns Poke #79, upserts the 4 canonical
verification nodes using actual Locira schema columns (`salience_score`, `freshness`,
`trust_score`, `tier`, `pinned`, `content_hash`), and rebuilds `items_fts`.
"""
from __future__ import annotations

import hashlib
import json
import os
import shutil
import sqlite3
import time
import uuid
from pathlib import Path

CORRECTED_PLAYBOOK_TITLE = (
    "Classify a Lambda proposal as COMPUTES, CONDITIONAL-COMPUTES, SELECTS, or RELOCATES before calling it a solution"
)
CORRECTED_PLAYBOOK_BODY = """\
Taxonomy & Verification Procedure for Cosmological Constant / Dark Energy Proposals:
1. COMPUTES: Derives rho_Lambda and w(z) with zero adjustable UV/IR parameters from established SM/GR constants alone.
2. CONDITIONAL-COMPUTES (UV-cutoff anchored): Fixes functional form from known degrees of freedom once UV cutoff lambda = M_p^-1 and O(1) entanglement prefactor beta_j ~ 0.2-0.3 are anchored.
   - Canonical Example: Jae-Weon Lee, Jungjai Lee, and Hyeong-Chan Kim (2007), "Dark energy from vacuum entanglement", arXiv:hep-th/0701199 (JCAP 0708:005), and follow-ups arXiv:0709.0047, arXiv:1002.4568 ("Gravity as a Quantum Entanglement Force").
   - IR Cutoff: Cosmic future event horizon L = R_h(a) = a * int_t^inf dt'/a(t') = a * int_a^inf da'/[H(a') a'^2] (Miao Li arXiv:hep-th/0403127; Lee-Lee-Kim). NEVER L = H^-1 (which gives w = 0 dust without interactions; Hsu 2004).
   - Evolving EoS (NEVER constant w_a = 0):
     * w(z) = -1/3 - [2 * sqrt(Omega_DE(z))] / (3 * d)
     * w_a = -dw/da|_{a=1} = [(1 - Omega_DE,0) * sqrt(Omega_DE,0) / (3 * d)] * [1 + 2 * sqrt(Omega_DE,0)/d] > 0
     * SM (N_dof = 118, dE = d(T S) Landauer branch): d = 0.67 => w_0 ~ -1.16 to -1.18, w_a ~ +0.41 to +0.45.
     * MSSM (N_dof = 244) or 2007 dE = T dS branch: d = 0.95-0.962 => w_0 ~ -0.92 to -0.93, w_a ~ +0.22 to +0.25.
3. SELECTS / RELOCATES: Shifts fine-tuning into initial conditions, anthropic landscapes, or extra interaction parameters (e.g., IHDE or time-varying c(z) required once standard non-interacting HDE is excluded by arXiv:2509.02945)."""

PATCH_FACTS = [
    (
        "warning",
        "amygdala",
        "HDE IR Cutoff Trap: Setting L = H^-1 yields w = 0 dust (Hsu 2004); true HDE cutoff is future event horizon L = R_h(a)",
        "Setting L = H^-1 in rho_DE = 3 d^2 M_p^2 / L^2 without dark-sector interactions forces rho_DE proportional to H^2, yielding w = 0 (pressureless dust, zero cosmic acceleration; Stephen D.H. Hsu 2004, arXiv:hep-th/0403052). "
        "Standard Holographic / Vacuum-Entanglement Dark Energy (Miao Li arXiv:hep-th/0403127; Lee, Lee, & Kim arXiv:hep-th/0701199) requires the cosmic future event horizon L = R_h(a) = a * int_t^inf dt'/a(t') = a * int_a^inf da'/[H(a') a'^2]. "
        "Consequently Omega_DE(z) = d^2 / (H R_h)^2 grows dynamically toward 1 at late times and carries the non-local future-horizon causality caveat.",
    ),
    (
        "fact",
        "hippocampus",
        "Exact Evolving EoS (w_0, w_a > 0) for Non-Interacting Vacuum-Entanglement HDE (Lee, Lee, & Kim hep-th/0701199, 0709.0047, 1002.4568)",
        "Primary citations: Jae-Weon Lee, Jungjai Lee, and Hyeong-Chan Kim (arXiv:hep-th/0701199, JCAP 0708:005; arXiv:0709.0047; arXiv:1002.4568). "
        "w_0 ~ -0.93 is strictly a z = 0 snapshot, NOT a constant equation of state (w_a != 0). Exact governing equations for non-interacting HDE (IR cutoff L = R_h(a), UV cutoff lambda = M_p^-1, beta_j ~ 0.2-0.3, taxonomy: CONDITIONAL-COMPUTES):\n"
        "  1. w(z) = -1/3 - [2 * sqrt(Omega_DE(z))] / (3 * d)\n"
        "  2. dOmega_DE / d(ln a) = Omega_DE * (1 - Omega_DE) * [1 + 2 * sqrt(Omega_DE)/d + Omega_r/(1 - Omega_DE)]\n"
        "  3. w_a = -dw/da|_{a=1} = [(1 - Omega_DE,0) * sqrt(Omega_DE,0) / (3 * d)] * [1 + 2 * sqrt(Omega_DE,0)/d] > 0\n"
        "Target tuples: d = 0.95 (2007 dE = T dS / MSSM N_dof=244) => (w_0 ~ -0.92..-0.93, w_a ~ +0.23..+0.25); "
        "d = 0.67 (SM N_dof=118 Landauer dE = d(TS)) => (w_0 ~ -1.16..-1.18, w_a ~ +0.41..+0.45).",
    ),
    (
        "fact",
        "hippocampus",
        "arXiv:2509.02945 Verdict: Standard Non-Interacting HDE (L = R_h, constant c) is Statistically EXCLUDED by CMB vs BAO+SNe Tension",
        "Overturns earlier benign-noise misread: in arXiv:2509.02945, the fitted HDE parameter c scatters across Planck (c = 0.458), ACT DR6 (c = 0.649), and DESI+DESY5 (c = 1.086), with joint fit c = 0.725 (+0.022/-0.025). "
        "arXiv:2509.02945 concludes that standard non-interacting HDE (L = R_h(a), constant c) is statistically EXCLUDED due to irreconcilable high-z CMB vs. low-z BAO+SNe expansion dynamics. "
        "Rescuing HDE requires dark-sector interactions (IHDE) or time-varying c(z), introducing extra free parameters and shifting taxonomy toward RELOCATES.",
    ),
    (
        "rule",
        "pfc",
        "DESI DR3 + Euclid + Roman Falsification Decision Table for Vacuum-Entanglement HDE (w_a > 0 Kill Criterion)",
        "Standard non-interacting vacuum-entanglement HDE predicts w_a > 0 (+0.22 to +0.45), placing it in the OPPOSITE half-plane from DESI DR2 (w_0 = -0.42 +- 0.21, w_a = -1.75 +- 0.58) and displaced from LambdaCDM (w_0 = -1, w_a = 0).\n"
        "Falsification Decision Table (DESI DR3 + Euclid + Roman with LRG1/LRG2 & low-z SNe systematics decomposed):\n"
        "  - If w_a = 0 +- 0.05 is confirmed: FALSIFIES vacuum-entanglement HDE at >4 sigma (d = 0.95) and >8 sigma (d = 0.67); favors pure Lambda / Verlinde w = -1.\n"
        "  - If w_a < 0 at >3 sigma survives systematics: FALSIFIES non-interacting vacuum-entanglement HDE even more strongly (wrong sign of dw/da).\n"
        "  - Survival requires BOTH a low-z systematics shift into w_a > 0 near (w_0 ~ -0.92, w_a ~ +0.24) AND an interacting/modified high-z completion resolving arXiv:2509.02945.",
    ),
]


def _content_hash(kind: str, title: str, content: str) -> str:
    return hashlib.sha256(f"{kind}\n{title}\n{content}".encode("utf-8")).hexdigest()


def _upsert_fts(conn: sqlite3.Connection, tables: set[str], item_id: int, title: str, content: str) -> None:
    if "items_fts" not in tables:
        return
    conn.execute("DELETE FROM items_fts WHERE rowid = ?;", (item_id,))
    conn.execute(
        "INSERT INTO items_fts(rowid, title, content, summary_l1, ocr_text, transcript_text) VALUES (?, ?, ?, ?, '', '');",
        (item_id, title, content, content[:260]),
    )


def _delete_fts(conn: sqlite3.Connection, tables: set[str], item_id: int) -> None:
    if "items_fts" not in tables:
        return
    conn.execute("DELETE FROM items_fts WHERE rowid = ?;", (item_id,))


def patch_sqlite_db(db_path: Path, label: str, *, upsert_nodes: bool = True) -> None:
    if not db_path.is_file():
        print(f"[skip] {label}: {db_path} not found")
        return

    now = int(time.time())
    bak = db_path.with_suffix(f".db.pre-v112-{now}.bak")
    conn = sqlite3.connect(str(db_path))
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA wal_checkpoint(TRUNCATE);")
    shutil.copy2(db_path, bak)
    print(f"[backup] {label} -> {bak}")

    item_cols = {r["name"] for r in conn.execute("PRAGMA table_info(items);").fetchall()}
    lesson_cols = {r["name"] for r in conn.execute("PRAGMA table_info(lessons);").fetchall()}
    tables = {r[0] for r in conn.execute("SELECT name FROM sqlite_master WHERE type IN ('table', 'view');").fetchall()}
    default_project_uid = None
    if label == "trainer-workspace" and "project_uid" in item_cols:
        prow = conn.execute("SELECT project_uid FROM items WHERE project_uid IS NOT NULL LIMIT 1;").fetchone()
        if prow:
            default_project_uid = prow[0]

    with conn:
        # 1. Update pinned/graduated Lambda taxonomy Playbook (#1312 in permanent, or matching title)
        protected_ids: set[int] = set()
        pb_rows = conn.execute(
            "SELECT id, kind, title FROM items WHERE deleted_at IS NULL AND "
            "(title LIKE '%Classify a Lambda proposal%' OR (kind IN ('playbook','lesson') AND content LIKE '%Cao et al.%'));"
        ).fetchall()
        for r in pb_rows:
            pid = r["id"]
            protected_ids.add(pid)
            chash = _content_hash(r["kind"], CORRECTED_PLAYBOOK_TITLE, CORRECTED_PLAYBOOK_BODY)
            pb_updates = ["title = ?", "content = ?", "updated_at = ?", "pinned = 1"]
            pb_params: list[object] = [CORRECTED_PLAYBOOK_TITLE, CORRECTED_PLAYBOOK_BODY, now]
            if "content_hash" in item_cols:
                pb_updates.append("content_hash = ?")
                pb_params.append(chash)
            if "tier" in item_cols:
                pb_updates.append("tier = 'core'")
            if "freshness" in item_cols:
                pb_updates.append("freshness = 'fresh'")
            if "valid_until" in item_cols:
                pb_updates.append("valid_until = NULL")
            if "salience_score" in item_cols:
                pb_updates.append("salience_score = 0.95")
            if "trust_score" in item_cols:
                pb_updates.append("trust_score = 0.98")
            if "decay_score" in item_cols:
                pb_updates.append("decay_score = 0.0")
            pb_params.append(pid)
            conn.execute(f"UPDATE items SET {', '.join(pb_updates)} WHERE id = ?;", pb_params)
            if "lessons" in tables:
                if r["kind"] in ("playbook", "lesson"):
                    if "procedure_text" in lesson_cols:
                        conn.execute(
                            "UPDATE lessons SET procedure_text = ?, stage = 'graduated' WHERE item_id = ?;",
                            (CORRECTED_PLAYBOOK_BODY, pid),
                        )
                    else:
                        conn.execute("UPDATE lessons SET stage = 'graduated' WHERE item_id = ?;", (pid,))
            _upsert_fts(conn, tables, pid, CORRECTED_PLAYBOOK_TITLE, CORRECTED_PLAYBOOK_BODY)
            print(f"  [{label}] Updated Playbook #{pid} -> Lee, Lee, & Kim (hep-th/0701199), CONDITIONAL-COMPUTES, L=R_h(a), w_a>0")

        # 2. Demote/archive stale "Cao et al.", "Li 2007", 0.46-1.09 benign-scatter notes, and stale arXiv:2509.02945 misreads
        stale_rows = conn.execute(
            "SELECT id, kind, title, content FROM items WHERE deleted_at IS NULL AND ("
            "content LIKE '%Cao et al.%' OR title LIKE '%Cao et al.%' OR "
            "title LIKE 'Li 2007%Dark energy from vacuum entanglement%' OR "
            "title LIKE '%Poke #79 verdict%' OR title LIKE '%0.46–1.09%' OR title LIKE '%0.46-1.09%' OR "
            "content LIKE '%is dataset systematics, not intrinsic variance%' OR "
            "(content LIKE '%2509.02945%' AND content LIKE '%indistinguishable%')"
            ");"
        ).fetchall()
        for r in stale_rows:
            sid = r["id"]
            if sid in protected_ids:
                continue
            updates = ["updated_at = ?"]
            params: list[object] = [now]
            if "pinned" in item_cols:
                updates.append("pinned = 0")
            if "tier" in item_cols:
                updates.append("tier = 'archived'")
            if "freshness" in item_cols:
                updates.append("freshness = 'superseded'")
            if "valid_until" in item_cols:
                updates.append("valid_until = ?")
                params.append(now)
            if "salience_score" in item_cols:
                updates.append("salience_score = 0.05")
            if "decay_score" in item_cols:
                updates.append("decay_score = 1.0")
            params.append(sid)
            conn.execute(f"UPDATE items SET {', '.join(updates)} WHERE id = ?;", params)
            if "lessons" in tables:
                conn.execute("UPDATE lessons SET stage = 'demoted' WHERE item_id = ?;", (sid,))
            _delete_fts(conn, tables, sid)
            print(f"  [{label}] Superseded & demoted stale node #{sid} ({r['kind']}: {r['title'][:65]})")

        # 3. Overturn Poke #79 / arXiv:2509.02945 in attention_items if present
        if "attention_items" in tables:
            att_cols = {r["name"] for r in conn.execute("PRAGMA table_info(attention_items);").fetchall()}
            text_col = "body" if "body" in att_cols else ("summary" if "summary" in att_cols else None)
            if text_col:
                pokes = conn.execute(
                    f"SELECT id, title, {text_col} FROM attention_items WHERE id = 79 OR {text_col} LIKE '%2509.02945%';"
                ).fetchall()
                for pk in pokes:
                    old_txt = str(pk[text_col] or "")
                    if "indistinguishable" in old_txt.lower() or pk["id"] == 79:
                        new_body = (
                            "OVERTURNED VERDICT (arXiv:2509.02945): Standard non-interacting HDE (L = R_h(a), constant c) is "
                            "statistically EXCLUDED due to Planck (c = 0.458) vs. ACT DR6 (c = 0.649) vs. DESI+DESY5 (c = 1.086) "
                            "tension (joint fit c = 0.725 +0.022/-0.025). Requires IHDE interaction or c(z) -> RELOCATES."
                        )
                        if "status" in att_cols:
                            conn.execute(
                                f"UPDATE attention_items SET {text_col} = ?, status = 'done', resolved_at = ? WHERE id = ?;",
                                (new_body, now, pk["id"]),
                            ) if "resolved_at" in att_cols else conn.execute(
                                f"UPDATE attention_items SET {text_col} = ?, status = 'done' WHERE id = ?;",
                                (new_body, pk["id"]),
                            )
                        else:
                            conn.execute(
                                f"UPDATE attention_items SET {text_col} = ? WHERE id = ?;",
                                (new_body, pk["id"]),
                            )
                        print(f"  [{label}] Overturned Poke #{pk['id']} -> arXiv:2509.02945 Exclusion Verdict")

        # 4. Upsert the 4 canonical verified scientific correction nodes
        if upsert_nodes:
            for kind, region, title, content in PATCH_FACTS:
                chash = _content_hash(kind, title, content)
                existing = conn.execute(
                    "SELECT id FROM items WHERE deleted_at IS NULL AND title = ?;", (title,)
                ).fetchone()
                if existing:
                    upd_sql = (
                        "UPDATE items SET content = ?, content_hash = ?, kind = ?, brain_region = ?, "
                        "pinned = 1, tier = 'core', compression = 'L2', salience_score = 0.95, trust_score = 0.98, decay_score = 0.0, "
                        "freshness = 'fresh', valid_until = NULL, updated_at = ?"
                    )
                    upd_params: list[object] = [content, chash, kind, region, now]
                    if default_project_uid is not None:
                        upd_sql += ", project_uid = ?"
                        upd_params.append(default_project_uid)
                    upd_sql += " WHERE id = ?;"
                    upd_params.append(existing["id"])
                    conn.execute(upd_sql, upd_params)
                    _upsert_fts(conn, tables, int(existing["id"]), title, content)
                    print(f"  [{label}] Refreshed verified {kind} #{existing['id']}: {title[:60]}")
                else:
                    uid = str(uuid.uuid4())
                    insert_cols = ["uid", "kind", "brain_region", "title", "content", "created_at", "updated_at"]
                    insert_vals: list[object] = [uid, kind, region, title, content, now, now]
                    optional_defaults: dict[str, object] = {
                        "modality": "text",
                        "origin": "user_explicit",
                        "summary_l0": title[:120],
                        "summary_l1": content[:260],
                        "content_hash": chash,
                        "tier": "core",
                        "compression": "L2",
                        "pinned": 1,
                        "ephemeral": 0,
                        "sensitivity": "normal",
                        "freshness": "fresh",
                        "valid_from": now,
                        "trust_score": 0.98,
                        "quarantined": 0,
                        "access_count": 0,
                        "salience_score": 0.95,
                        "decay_score": 0.0,
                        "last_accessed": now,
                        "metadata_json": json.dumps({"verified_patch": "v1.1.2-emergent-spacetime"}),
                    }
                    if default_project_uid is not None:
                        optional_defaults["project_uid"] = default_project_uid
                    for col, val in optional_defaults.items():
                        if col in item_cols:
                            insert_cols.append(col)
                            insert_vals.append(val)
                    placeholders = ", ".join(["?"] * len(insert_cols))
                    cur = conn.execute(
                        f"INSERT INTO items ({', '.join(insert_cols)}) VALUES ({placeholders});",
                        insert_vals,
                    )
                    _upsert_fts(conn, tables, int(cur.lastrowid), title, content)
                    print(f"  [{label}] Inserted verified {kind} #{cur.lastrowid}: {title[:60]}")

        # 5. Purge FTS5 rows for any archived or deleted items
        if "items_fts" in tables:
            conn.execute(
                "DELETE FROM items_fts WHERE rowid IN (SELECT id FROM items WHERE tier = 'archived' OR deleted_at IS NOT NULL);"
            )
            print(f"  [{label}] Synced & pruned items_fts")

    conn.execute("PRAGMA wal_checkpoint(TRUNCATE);")
    conn.close()


def main() -> int:
    repo = Path(__file__).resolve().parent.parent
    ws_db = repo / "trainer/brains/emergent-spacetime-quantum/workspace/.locira/memory.db"
    trainer_perm_db = repo / "trainer/brains/emergent-spacetime-quantum/locira_home/permanent/brain.db"
    host_perm_db = Path(os.path.expanduser("~/.locira/permanent/brain.db"))

    patch_sqlite_db(ws_db, "trainer-workspace", upsert_nodes=True)
    patch_sqlite_db(trainer_perm_db, "trainer-permanent", upsert_nodes=False)
    patch_sqlite_db(host_perm_db, "host-permanent", upsert_nodes=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
