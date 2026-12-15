#!/usr/bin/env python3
"""
Primary-source arXiv metadata + full-text HTML equation/conclusion reader for Locira Brain Trainer.
Eliminates 200-char search-snippet blindness by reading:
  1. https://export.arxiv.org/api/query (exact authors, title, abstract, journal_ref, DOI)
  2. https://arxiv.org/html/<id> with fallback to https://ar5iv.labs.arxiv.org/html/<id>
     (governing equations, cutoffs, parameter tables, and conclusion sections).
"""
from __future__ import annotations

import argparse
import html
import json
import re
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET

ATOM_NS = {"atom": "http://www.w3.org/2005/Atom", "arxiv": "http://arxiv.org/schemas/atom"}
ARXIV_ID_RE = re.compile(
    r"(?:arXiv:)?((?:[a-z\-]+(?:\.[A-Z]{2})?/\d{7})|(?:\d{4}\.\d{4,5}))(?:v\d+)?",
    re.IGNORECASE,
)


def _http_get(url: str, timeout: int = 20) -> str:
    req = urllib.request.Request(
        url,
        headers={"User-Agent": "LociraBrainTrainer/1.1.2 (PrimarySourceVerifier)"},
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        raw = resp.read(2_500_000)
        return raw.decode("utf-8", errors="replace")


def extract_arxiv_ids(text: str) -> list[str]:
    seen: list[str] = []
    for m in ARXIV_ID_RE.finditer(text or ""):
        aid = m.group(1)
        if aid not in seen:
            seen.append(aid)
    return seen


def _strip_html_preserve_math(fragment: str) -> str:
    def repl_math(m: re.Match[str]) -> str:
        attrs = m.group(1)
        alt = re.search(r'alttext="([^"]+)"', attrs)
        if alt:
            return f" ${html.unescape(alt.group(1))}$ "
        return m.group(0)

    s = re.sub(r"<math([^>]*)>.*?</math>", repl_math, fragment, flags=re.DOTALL | re.IGNORECASE)
    s = re.sub(r"<script[^>]*>.*?</script>", " ", s, flags=re.DOTALL | re.IGNORECASE)
    s = re.sub(r"<style[^>]*>.*?</style>", " ", s, flags=re.DOTALL | re.IGNORECASE)
    s = re.sub(r"<[^>]+>", " ", s)
    s = html.unescape(s)
    return re.sub(r"\s+", " ", s).strip()


def fetch_html_sections(arxiv_id: str, max_chars: int = 9000) -> dict[str, str]:
    urls = [
        f"https://arxiv.org/html/{arxiv_id}",
        f"https://ar5iv.labs.arxiv.org/html/{arxiv_id}",
    ]
    for url in urls:
        try:
            doc = _http_get(url, timeout=20)
        except Exception:
            continue
        if len(doc) < 500:
            continue

        equations: list[str] = []
        for alt in re.finditer(r'<math[^>]*alttext="([^"]{6,240})"', doc):
            eq = html.unescape(alt.group(1)).strip()
            if ("=" in eq or "\\propto" in eq or "\\approx" in eq) and eq not in equations:
                equations.append(eq)
            if len(equations) >= 25:
                break

        sec_matches = re.findall(
            r"(<section[^>]*>.*?</section>)",
            doc,
            flags=re.DOTALL | re.IGNORECASE,
        )
        key_sections: list[str] = []
        for sec in sec_matches:
            hdr = re.search(r"<h[1-4][^>]*>(.*?)</h[1-4]>", sec, flags=re.DOTALL | re.IGNORECASE)
            hdr_txt = _strip_html_preserve_math(hdr.group(1)).lower() if hdr else ""
            if any(
                kw in hdr_txt
                for kw in ("conclusion", "discussion", "summary", "result", "model", "cutoff", "constraint")
            ):
                cleaned = _strip_html_preserve_math(sec)
                if cleaned:
                    key_sections.append(cleaned[:3000])
        body_excerpt = "\n\n".join(key_sections)[:max_chars]
        if not body_excerpt:
            body_excerpt = _strip_html_preserve_math(doc)[:max_chars]
        return {
            "fulltext_source": url,
            "key_equations": "\n".join(f"- ${e}$" for e in equations[:20]),
            "key_sections_excerpt": body_excerpt,
        }
    return {"fulltext_source": "abstract_only", "key_equations": "", "key_sections_excerpt": ""}


def _fetch_abs_fallback(arxiv_id: str) -> dict[str, object] | None:
    try:
        doc = _http_get(f"https://arxiv.org/abs/{arxiv_id}", timeout=25)
    except Exception:
        return None
    title_m = re.search(r'<meta name="citation_title" content="([^"]+)"', doc)
    authors = [html.unescape(m.group(1)).strip() for m in re.finditer(r'<meta name="citation_author" content="([^"]+)"', doc)]
    date_m = re.search(r'<meta name="citation_date" content="([^"]+)"', doc)
    abs_m = re.search(r'<blockquote class="abstract[^"]*">(.*?)</blockquote>', doc, flags=re.DOTALL | re.IGNORECASE)
    abstract = _strip_html_preserve_math(abs_m.group(1)) if abs_m else ""
    abstract = re.sub(r"^Abstract:\s*", "", abstract, flags=re.IGNORECASE)
    if not title_m and not abstract:
        return None
    html_info = fetch_html_sections(arxiv_id)
    return {
        "arxiv_id": arxiv_id,
        "title": html.unescape(title_m.group(1)).strip() if title_m else "",
        "authors": authors,
        "published": date_m.group(1).strip() if date_m else "",
        "journal_ref": "",
        "doi": "",
        "abstract": abstract,
        **html_info,
    }


def fetch_arxiv_paper(id_or_query: str, max_results: int = 2) -> list[dict[str, object]]:
    ids = extract_arxiv_ids(id_or_query)
    if ids:
        qs = urllib.parse.urlencode({"id_list": ",".join(ids[:4]), "max_results": len(ids[:4])})
    else:
        qs = urllib.parse.urlencode(
            {"search_query": f"all:{id_or_query}", "start": 0, "max_results": max_results}
        )
    try:
        xml_text = _http_get(f"https://export.arxiv.org/api/query?{qs}", timeout=25)
    except Exception:
        if ids:
            out: list[dict[str, object]] = []
            for aid in ids[:4]:
                fb = _fetch_abs_fallback(aid)
                if fb:
                    out.append(fb)
            if out:
                return out
        raise
    root = ET.fromstring(xml_text)
    results: list[dict[str, object]] = []
    for entry in root.findall("atom:entry", ATOM_NS):
        raw_id = (entry.findtext("atom:id", "", ATOM_NS) or "").strip()
        short_id = raw_id.rsplit("/abs/", 1)[-1]
        short_id_clean = re.sub(r"v\d+$", "", short_id)
        title = re.sub(r"\s+", " ", (entry.findtext("atom:title", "", ATOM_NS) or "").strip())
        summary = re.sub(r"\s+", " ", (entry.findtext("atom:summary", "", ATOM_NS) or "").strip())
        published = (entry.findtext("atom:published", "", ATOM_NS) or "").strip()
        authors = [
            (a.findtext("atom:name", "", ATOM_NS) or "").strip()
            for a in entry.findall("atom:author", ATOM_NS)
            if (a.findtext("atom:name", "", ATOM_NS) or "").strip()
        ]
        jref = (entry.findtext("arxiv:journal_ref", "", ATOM_NS) or "").strip()
        doi = (entry.findtext("arxiv:doi", "", ATOM_NS) or "").strip()
        html_info = fetch_html_sections(short_id_clean) if short_id_clean else {}
        results.append(
            {
                "arxiv_id": short_id_clean or short_id,
                "title": title,
                "authors": authors,
                "published": published,
                "journal_ref": jref,
                "doi": doi,
                "abstract": summary,
                **html_info,
            }
        )
    return results


def main() -> int:
    ap = argparse.ArgumentParser(description="Fetch verified primary-source arXiv metadata & equations.")
    ap.add_argument("query", help="arXiv ID (e.g. hep-th/0701199 or 2509.02945) or search query")
    ap.add_argument("--json", action="store_true", help="Output JSON")
    args = ap.parse_args()
    papers = fetch_arxiv_paper(args.query)
    if args.json:
        print(json.dumps(papers, indent=2))
        return 0
    for p in papers:
        print(f"=== arXiv:{p['arxiv_id']} | {p['title']} ===")
        print(f"Authors: {', '.join(p['authors'])}")
        if p.get("journal_ref") or p.get("doi"):
            print(f"Journal/DOI: {p.get('journal_ref', '')} {p.get('doi', '')}".strip())
        print(f"Published: {p['published']} | Fulltext: {p.get('fulltext_source')}")
        print(f"Abstract: {p['abstract']}\n")
        if p.get("key_equations"):
            print(f"Extracted Equations:\n{p['key_equations']}\n")
        if p.get("key_sections_excerpt"):
            print(f"Key Sections & Conclusions:\n{p['key_sections_excerpt']}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
