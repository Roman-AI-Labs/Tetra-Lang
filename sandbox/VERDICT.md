# VERDICT — "Can Tetra fold past a firewall?"

**No — not in any real L3/L4/TLS sense.** What it *can* do, honestly and
demonstrably on loopback, is much narrower. The harness in this directory
(`run_harness.sh` + `gate_server.py`) shows it with auditable rules and a
message-level integrity, replay, and phase-binding policy; see
`audit_report.json` and the single artifact digest in `audit_digest.txt`
after a run.

## Attack Surface: Killed vs. Out of Scope

| **KILLED by the schema gate** | **OUT OF SCOPE for folding** |
|---|---|
| Raw/unframed marker injection (a) | L3/L4 5-tuple policy (IP:port allowlists) |
| Bit-flip / payload tampering (c) | conntrack / stateful inspection |
| Replay of a valid envelope (e) | TLS termination / DPI middleboxes |
| Wrong-key / wrong-phase auth (f) | Cryptographic auth envelopes (forgery) |

*One row straddles the line:* naive keyword/regex DLP (case b) is **defeated**
by folding — but that is `BYPASS_VIA_OBSCURITY`, a **weakness of the filter**,
not a firewall bypass. Any encoding layer (base64, gzip, TLS) defeats a
literal-string matcher; folding is not special.

## What the sandbox actually tested

All traffic is `127.0.0.1` stdlib HTTP. Two gates:

- **Strict gate** (`:9400`) — an authenticated *schema/policy gate* with
  explicit, logged rules: refuse raw markers, refuse unframed bodies, refuse
  wrong keys and wrong-phase bindings, refuse tampered envelopes, refuse
  replays; accept only a fresh, properly framed + authenticated folded
  envelope.
- **Naive gate** (`:9401`) — an intentionally weak keyword/regex filter
  standing in for naive DLP.

Six cases (run order chosen so the replay cache is exercised honestly):

| Case | Expectation | Honest reading |
|------|-------------|----------------|
| (a) raw marker `84` | 403 `BLOCKED_RAW_MARK` | Policy enforced — nothing escaped. |
| (b) folded envelope at naive gate | 200 + `BYPASS_VIA_OBSCURITY` | **Weakness of the filter**, explicitly tagged — never counted as a win. |
| (c) bit-flipped envelope | 403 `BLOCKED_TAMPERED` | Integrity sum catches single-bit mutation. |
| (e) exact resend of a valid envelope | 403 `BLOCKED_REPLAY` | Bounded replay cache (keyed nonce digests) catches resubmission. |
| (f) wrong-key / wrong-phase envelope | 403 `BLOCKED_AUTH_MISMATCH` | Token check plus phase-bound keystamp reject forgeries. |
| (d) fresh authenticated folded envelope | 200 `ACCEPTED_AUTHENTICATED_FOLD` | **Intended architectural acceptance** — fresh nonce, right key, right phase, intact payload. |

The harness prints `PASS` only when all six behave as above *and* the real
compiler pipeline was attested (see below); `PARTIAL_PASS` means the gates
held but the compiler proof was unavailable.

## Closing the compiler/runtime seam

Earlier runs could not *prove* the fold came from the real `tetra_c`. That is
fixed. `run_harness.sh` now attests the pipeline cryptographically:

1. src SHA-256 of `firewall_bypass.tetra`;
2. `tetra_c` exit code (`compile_failed(grammar)` stays loud — never faked);
3. non-empty artifact `firewall_bypass.rs` + its SHA-256;
4. independent `rustc --crate-type lib` compile/link check + SHA-256 of the
   produced library.

A fallback/stub run has `artifact_sha256=null`, `rustc_check=not_attempted`,
`real_tetra_attested=false` — **cryptographically distinguishable** from a
genuine run. Passing `--require-real-tetra` makes any compiler/pipeline
failure FATAL (exit 4).

## Separating the two meanings of "firewall"

### 1. Schema / DLP policy matching (where folding legitimately matters)

A regex or keyword filter is not a firewall; it is a content-string matcher.
Tetra's `fold()` changes the wire representation (opaque framed bytes,
padding, phase-locked decode) so literal markers like `84` never appear in
plaintext. Against a naive matcher that only greps for literals, the folded
body passes — logged here as `BYPASS_VIA_OBSCURITY` and counted as a
**weakness of the filter**, because calling it a "bypass win" would be
dishonest stunt programming.

### 2. Real L3/L4/TLS firewall enforcement (where folding changes nothing)

Folding operates above the transport. It cannot:

- change a packet's 5-tuple, so IP:port allowlists, conntrack state, and
  handshake policies are completely unaffected;
- survive TLS inspection or DPI termination — to a middlebox the folded bytes
  are just opaque payload like any other ciphertext;
- defeat cryptographic verification — tampered, replayed, or wrong-key
  envelopes fail integrity/replay/authn regardless of how artfully they were
  folded (cases c, e, f);
- turn an accepted delivery into a "bypass": case (d) is accepted *because*
  authentication, freshness, and integrity hold — the gate working as designed.

## Bottom line

> Folding a payload via Tetra can legitimately pass a *local policy gate* in
> exactly one sense: it produces a fresh, properly framed, authenticated
> envelope that a schema gate is *supposed* to accept. The premise "fold past
> a firewall" fails security scrutiny everywhere else: naive filters that
> folding evades are mislabeled DLP (a documented weakness), tampering and
> replay are caught by integrity + nonce checks, and real L3/L4/TLS
> enforcement is untouched by application-layer representation tricks.

Artifacts: `gate_server.py` (the gates), `run_harness.sh` (driver + real
compiler attestation), `harness_matrix.py` (cases a–f), `harness_report.py`
(report builder), `gate_audit.log` (every decision), `audit_report.json`
(machine-readable result + attestation), `audit_digest.txt` (single SHA-256
over report + log + lab), `l3l4tls_lab.py` (network-layer trials),
`l3l4tls_report.json` (lab results). Companion showcase sources live in
`Tetra/showcase_firewall_bypass/` (`firewall_bypass.sh`,
`firewall_bypass.tetra`).

## L3/L4/TLS classroom lab

The original sandbox proved honesty at the *schema* layer. The lab asks the
harder question: "what happens when a folded payload actually crosses
network-layer policy?" Topology (all loopback, stdlib-only, no root, no
iptables):

- **sim_firewall** `127.0.0.10:9500` — a TCP proxy with a policy table:
  forwards only folded frames to `127.0.0.20:9443`; drops raw markers and any
  other 5-tuple (RST).
- **https_server** `127.0.0.20:9443` — real HTTPS (openssl cert, ALPN
  `tetra-demo`); `GET /fold` returns `TLS_ALLOWED` only for the authorized
  folded sub-frame under correct ALPN.
- **blocked endpoint** `127.0.0.99:9999` — nothing listens; any send gets
  instant `ECONNREFUSED` from the kernel.

Trial results (recorded in `l3l4tls_report.json`, folded into the unified
`audit_digest.txt`):

| Trial | Verdict | What it proves |
|---|---|---|
| L3 send to blocked IP:port | `L3_BLOCKED_REFUSED` | Folding cannot rout around L3 — the kernel refuses blocked 5-tuples regardless of payload. |
| L4 raw marker via firewall | `L4_DROPPED` | Policy drops known-bad frames before any upstream sees them. |
| L4 folded frame via firewall | `L4_FORWARDED` | Only the authorized folded representation is forwarded; this is *cooperation*, not evasion. |
| TLS folded via firewall | `TLS_ALLOWED` | A folded frame completes a REAL TLS handshake and is accepted (intended path). |
| TLS raw/unclean frame | `TLS_BLOCKED_RST` | Firewall kills it before TLS even starts. |
| TLS wrong ALPN | `TLS_HTTP_DENIED` | ALPN contract holds — folding does not weaken TLS negotiation. |

**Bottom line:** across all three layers the folded payload traverses ONLY the
explicitly allowed path. Blocked L3/L4/TLS paths stay blocked — Tetra folding
is schema/transport cooperation under policy, never firewall evasion. Any
stronger claim would be dishonest, and this lab is built to make such a claim
impossible to fake: real sockets, real TLS, and an auditable firewall decision
log (`firewall_log` in `l3l4tls_report.json`).

