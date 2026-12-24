#!/usr/bin/env python3
"""Validate Tetra_Mesh__Architecture.md against its parts and Table of Contents.

Checks:
  1. parts/*.md concatenate byte-for-byte to Tetra_Mesh__Architecture.md
  2. Sections 01..46 exist once, in order
  3. Every TOC entry resolves to an existing heading anchor
  4. Required subsections and revision history entries exist
  5. No known corrupted heading markers remain

Exit code 0 on success, 1 on any failure.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def slugify(title: str) -> str:
    # GitHub-flavoured heading anchor approximation used by the document.
    s = title.strip().lower()
    s = re.sub(r"[^a-z0-9 -]", "", s)
    return s.replace(" ", "-")


def main() -> int:
    errors: list[str] = []
    parts = sorted((ROOT / "parts").glob("*.md"))
    concat = "".join(p.read_text() for p in parts)
    master_path = ROOT / "Tetra_Mesh__Architecture.md"
    master = master_path.read_text()

    if concat != master:
        errors.append("parts/*.md concatenation does not match Tetra_Mesh__Architecture.md")

    headings = []
    for line in master.splitlines():
        m = re.match(r"^##\s+(.+?)\s*$", line)
        if m:
            headings.append(m.group(1).strip())

    # Section numbers 01..46 (ignore Table of Contents and Revision History).
    nums = []
    for title in headings:
        m = re.match(r"^(\d{1,2})\.\s", title)
        if m:
            nums.append(int(m.group(1)))
    expected = list(range(1, 47))
    if nums != expected:
        missing = [n for n in expected if n not in nums]
        extra = [n for n in nums if n not in expected]
        errors.append(f"section numbering mismatch: missing={missing} extra={extra}")

    # TOC anchors (numbered sections plus the appendix entry).
    toc = re.findall(r"^\d+\.\s+\[([^\]]+)\]\(#([^)]+)\)", master, re.M)
    if len(toc) != 46:
        errors.append(f"expected 46 numbered TOC entries, found {len(toc)}")
    appendix_toc = re.findall(r"^A\.\s+\[([^\]]+)\]\(#([^)]+)\)", master, re.M)
    if len(appendix_toc) != 1:
        errors.append(
            f"expected 1 appendix TOC entry, found {len(appendix_toc)}"
        )
    anchors = {slugify(t) for t in headings}
    for title, anchor in toc + appendix_toc:
        if anchor not in anchors:
            errors.append(f"TOC anchor missing for {title!r}: #{anchor}")

    required = [
        "### 4.8", "### 4.9", "### 23.7", "### 25.6", "### 25.10", "### 25.11", "### 25.12",
        "### 29.6 Remote Resource Monitoring", "### 29.7",
        "### 38.8 Distributed Benchmark Methodology",
        "## 42. Development Milestones", "### 42.5", "### 42.6", "### 42.7",
        "## 43. Future Research", "### 43.1", "### 43.2",
        "## 44. Architecture Decision Records",
        "## 45. Document Validation", "### 45.6", "### 45.7", "### 45.8", "### 45.9", "### 45.10", "### 45.11", "### 45.12",
        "## 46. Open Questions and Risk Register",
        "## Appendix A — NATIVE TETRA-LANG INTEGRATION",
        "### A.1 Integration Overview",
        "### A.2 Verified Compiler Capabilities",
        "### A.3 Actual Tetra Source Files",
        "### A.4 Compiler Invocation",
        "### A.5 Generated Rust Integration",
        "### A.6 Phase Orchestration Integration",
        "### A.7 Fold/Unfold Integration",
        "### A.8 Superpose Integration",
        "### A.9 Runtime Interfaces",
        "### A.10 Compatibility Requirements",
        "### A.11 Security Considerations",
        "### A.12 Performance Measurements",
        "### A.13 Rust Fallback Implementation",
        "### A.14 Integration Tests",
        "### A.15 Known Limitations",
        "### A.16 Remaining Research Questions",
        "## Revision History",
        "ADR-013",
        "ADR-OLLAMA-01",
        "ADR-MONITOR-01",
        "ADR-DIST-01",
    ]
    for item in required:
        if item not in master:
            errors.append(f"required section missing: {item}")

    if "**Revision:** 2.23" not in master:
        errors.append("header/footer revision metadata is not 2.23")

    for rev in range(23, 1, -1):
        marker = f"### Revision 2.{rev} —"
        if marker not in master:
            errors.append(f"missing revision history entry: {marker}")

    for line in master.splitlines():
        if line.startswith("## ") and "3zemark8" in line:
            errors.append("corrupted heading marker 3zemark8 still present in a heading")

    if errors:
        print("Architecture validation FAILED:")
        for e in errors:
            print(f"  - {e}")
        return 1
    print(
        f"Architecture validation OK: {len(parts)} parts, {len(nums)} numbered sections, "
        f"{len(toc)} numbered TOC anchors + appendix, revision history 2.1–2.23 present, "
        f"ADR-013, ADR-OLLAMA-01, ADR-MONITOR-01 and ADR-DIST-01 present"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
