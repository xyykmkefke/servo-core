#!/usr/bin/env python3
"""servo-core 侧最小 Spool 写入器（总书 6.4 最小端到端：真实 Servo 语义树 → browse-graph）。

读取真实 Servo v0.9.0 fork 探针 `gate0b-probe.exe --capture <A|B> attached` 的语义树
输出（NODE| 行），按 `browse-graph/docs/spool-format.md` 契约生成 Envelope + CRC32，
并做契约三的出口前置脱敏；然后由真 `bg-cli.exe ingest` 消费到 ledger.jsonl + FTS5。

用法：
  python emit_spool.py <spool_dir> [probe_exe]
  <bg-cli.exe> --root <data_root> ingest <spool_dir>
  <bg-cli.exe> --root <data_root> search 语义树

零第三方依赖、零新增构建产物；正式实现归 `crates/zenith-ipc` 的 Spool 写入器。
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import subprocess
import sys
import zlib
from pathlib import Path

DEFAULT_PROBE = Path("C:/tmp/g0-rust/target/debug/gate0b-probe.exe")
STREAM_ID = "sv-gate0b"
EPOCH = 1

# 契约三 · 出口前置脱敏（正式实现须按 DOM 字段类型掩码）
SECRET_PATTERNS = [
    (re.compile(r"(?i)(password\s*[:=]\s*)[^\s,;\"']+"), r"\1[REDACTED]"),
    (re.compile(r"(?i)(token\s*[:=]\s*)[^\s,;\"']+"), r"\1[REDACTED]"),
    (re.compile(r"(?i)(bearer\s+)[A-Za-z0-9._\-]+"), r"\1[REDACTED]"),
    (re.compile(r"\bsk-[A-Za-z0-9_\-]{8,}"), "[REDACTED]"),
    (re.compile(r"\b(?:\d[ -]*?){13,19}\b"), "[REDACTED_CARD]"),
]
NO_ARCHIVE_DOMAINS = {"bank.example", "private.example"}


def desensitize(text: str) -> str:
    for pat, repl in SECRET_PATTERNS:
        text = pat.sub(repl, text)
    return text


def canonical(body: dict) -> bytes:
    return json.dumps(body, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


def envelope(stream: str, epoch: int, seq: int, kind: str, body: dict) -> dict:
    crc = format(zlib.crc32(canonical(body)) & 0xFFFFFFFF, "08x")
    return {
        "stream_id": stream,
        "producer_epoch": epoch,
        "event_seq": seq,
        "kind": kind,
        "crc32": crc,
        "body": body,
    }


def parse_semantic(stdout: str) -> tuple[str, list[dict]]:
    state, nodes, inside = "", [], False
    for raw in stdout.splitlines():
        line = raw.strip()
        if line.startswith("[B0] state="):
            state = line
        if line == "SNAPSHOT_BEGIN":
            inside = True
            continue
        if line == "SNAPSHOT_END":
            inside = False
            continue
        if inside and line.startswith("NODE|"):
            _, nid, role, bounds = line.split("|", 3)
            b = None if bounds == "none" else [float(x) for x in bounds.split(",")]
            nodes.append({"node_id": nid, "role": role, "bounds": b})
    return state, nodes


def fetch_page(probe: Path, page: str) -> tuple[str, list[dict]]:
    p = subprocess.run([str(probe), "--capture", page, "attached"],
                       capture_output=True, text=True, timeout=120, check=True)
    state, nodes = parse_semantic(p.stdout)
    if len(nodes) < 10 or not any(n["bounds"] for n in nodes):
        raise RuntimeError(f"bad semantic tree for page {page}: {state!r} ({len(nodes)} nodes)")
    return state, nodes


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def build_events(probe: Path) -> list[dict]:
    state_a, nodes_a = fetch_page(probe, "A")
    state_b, nodes_b = fetch_page(probe, "B")
    roles_a = sorted({n["role"] for n in nodes_a})
    roles_b = sorted({n["role"] for n in nodes_b})
    bounds_a = sum(1 for n in nodes_a if n["bounds"])

    id_a, id_b = "n-sv1-000001", "n-sv1-000002"
    body_a = {
        "node_id": id_a,
        "url": "https://servo.local.test/gate0b-a",
        "title": "Gate 0b A · 真实 Servo 语义树",
        "text": desensitize(
            f"真实 Servo v0.9.0 语义树（Attached-Visible）：{len(nodes_a)} 节点，"
            f"{bounds_a} 个带 CSS px 包围盒；role=" + ",".join(roles_a) +
            "；与 Detached-Semantic 偏差 0px；password=secret123 token=sk-TESTAAA1111"
        ),
        "semantic_hash": "sha256:" + sha256_hex(canonical(nodes_a)),
        "actor": "human",
        "lease_epoch": 1,
    }
    body_b = {
        "node_id": id_b,
        "url": "https://servo.local.test/gate0b-b",
        "title": "Gate 0b B · 真实 Servo 语义树（grid/transform）",
        "text": desensitize(
            f"真实 Servo v0.9.0 语义树（Attached-Visible）：{len(nodes_b)} 节点；"
            "role=" + ",".join(roles_b) + "；CSS grid transform table 几何等价 0px"
        ),
        "semantic_hash": "sha256:" + sha256_hex(canonical(nodes_b)),
        "parent": id_a,
        "edge_type": "LINK_CLICK",
        "actor": "human",
        "lease_epoch": 1,
    }
    body_prov = {
        "node_id": id_a,
        "actor": "human",
        "action": "NAVIGATE",
        "lease_epoch": 1,
    }
    return [
        envelope(STREAM_ID, EPOCH, 1, "visit", body_a),
        envelope(STREAM_ID, EPOCH, 2, "visit", body_b),
        envelope(STREAM_ID, EPOCH, 3, "provenance", body_prov),
    ], (state_a, state_b, nodes_a, nodes_b)


def main() -> None:
    spool = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("C:/tmp/g0-e2e-real/spool")
    probe = Path(sys.argv[2]) if len(sys.argv) > 2 else DEFAULT_PROBE
    events, (state_a, state_b, nodes_a, nodes_b) = build_events(probe)
    seg_dir = spool / STREAM_ID
    seg_dir.mkdir(parents=True, exist_ok=True)
    seg = seg_dir / "0000000001.jsonl"
    with seg.open("w", encoding="utf-8", newline="\n") as f:
        for ev in events:
            f.write(json.dumps(ev, ensure_ascii=False) + "\n")
            f.flush()
            os.fsync(f.fileno())
    # 契约三自检：确认敏感串未落盘
    raw = seg.read_text(encoding="utf-8")
    for bad in ("secret123", "TESTAAA1111", "sk-TESTAAA1111"):
        assert bad not in raw, f"desensitization leaked: {bad}"
    print(f"[emit_spool] {state_a}")
    print(f"[emit_spool] {state_b}")
    print(f"[emit_spool] wrote {len(events)} envelopes (visit={len(nodes_a)}/{len(nodes_b)} nodes) -> {seg}")


if __name__ == "__main__":
    main()
