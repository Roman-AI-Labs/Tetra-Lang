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
| L3 send to blocked IP:port | `L3_BLOCKED_REFUSED` | No listener is bound at `127.0.0.99:9999`, so the kernel returns `ECONNREFUSED`. This proves no service is reachable there — **not** that an L3 firewall rule exists (real L3 filtering is out of scope for this unprivileged loopback lab). |
| L4 raw marker via firewall | `L4_DROPPED` | Policy drops known-bad frames before any upstream sees them. |
| L4 blocked-port listener | `L4_DROPPED` | Dedicated deny listener on `127.0.0.10:9501` RSTs every connection, even with a valid folded preamble and real ClientHello. |
| L4 folded frame via firewall | `L4_FORWARDED` | Only the authorized folded preamble + real TLS ClientHello (SNI/ALPN allowlisted) is forwarded; this is *cooperation*, not evasion. |
| L4 fragmented ClientHello | `L4_FORWARDED` | The firewall's passive TLS DPI reassembles a ClientHello split into 7-byte TCP chunks and still extracts SNI/ALPN. |
| L4 header-smuggling probe | `L4_DROPPED` | A valid folded preamble followed by plaintext `raw-84` is dropped because DPI requires a real TLS ClientHello. |
| L4 DPI SNI mismatch | `L4_DROPPED` | Wrong SNI in the ClientHello is rejected before any upstream connection is opened. |
| L4 DPI ALPN mismatch | `L4_DROPPED` | Wrong ALPN list in the ClientHello is rejected before any upstream connection is opened. |
| TLS folded via firewall | `TLS_ALLOWED` | A folded frame completes a REAL TLS handshake and is accepted (intended path). |
| TLS raw/unclean frame | `TLS_BLOCKED_RST` | Firewall kills it before TLS even starts. |
| TLS wrong SNI (via firewall) | `TLS_BLOCKED_RST` | DPI drops the ClientHello before TLS completes. |
| TLS wrong SNI (direct to server) | `TLS_TLS_ALERT` | Defense in depth: the server's `sni_callback` rejects wrong/missing SNI during the handshake with `unrecognized_name`. |
| TLS raw marker in HTTP header | `TLS_HTTP_DENIED` | Content policy is applied after TLS termination too; a raw marker smuggled in a decrypted header gets 403. |
| TLS wrong ALPN (via firewall) | `TLS_BLOCKED_RST` | DPI drops the ClientHello before TLS completes. |
| TLS wrong ALPN (direct to server) | `TLS_HTTP_DENIED` | Defense in depth: the server refuses the HTTP request when ALPN is wrong. |

The firewall also records connection state (`firewall_stats` / `conntrack` in
`l3l4tls_report.json`): connections seen, forwarded, dropped, and per-rule drop
counters for raw-marker, blocked-port, non-TLS DPI, SNI DPI, and ALPN DPI.

**Bottom line:** across all three layers the folded payload traverses ONLY the
explicitly allowed path. Blocked L3/L4/TLS paths stay blocked — Tetra folding
is schema/transport cooperation under policy, never firewall evasion. Any
stronger claim would be dishonest, and this lab is built to make such a claim
impossible to fake: real sockets, real TLS, and an auditable firewall decision
log (`firewall_log` in `l3l4tls_report.json`).

## Hardening pass (current checkout)

Adversarial probing of the original lab found several weak spots, now fixed:

- **L4 newline smuggling:** the firewall previously forwarded any stream whose
  first line contained `TETRAFRAMEv2`/the folded sub-frame; a raw marker on the
  next line reached the allowed endpoint. The firewall now parses the real TLS
  ClientHello (reassembling fragmented records) and enforces SNI/ALPN
  allowlists via passive DPI before connecting upstream (`l4_header_smuggle`,
  `l4_fragmented_clienthello`, `l4_wrong_sni_dpi`, `l4_wrong_alpn_dpi`), and a
  separate deny listener models a blocked-port rule (`l4_blocked_port`).
- **Wrong/missing SNI accepted:** `sni_ok = True` was hardcoded, so TLS
  connections with `evil.example` or no SNI still got `200`. DPI now drops
  wrong SNI before upstream, and the server's `sni_callback` independently
  aborts direct-to-server handshakes (`tls_wrong_sni`, `tls_wrong_sni_server`).
- **Raw marker inside decrypted HTTP:** the HTTPS handler only checked ALPN and
  `X-Tetra-Subframe`; extra headers were unexamined. It now scans decrypted
  headers and returns `TLS_HTTP_DENIED` on a raw marker (`tls_raw_header_smuggle`).
- **ALPN defense in depth:** the firewall DPI drops wrong ALPN before upstream,
  while direct-to-server requests still hit the HTTP-layer ALPN check
  (`tls_wrong_alpn`, `tls_wrong_alpn_server`).
- **Strict gate escape bypass:** `\u0038\u0034` in JSON decoded to `84` after
  the wire-level regex ran, bypassing the raw-marker rule. Decoded JSON values
  are now scanned too.
- **Replay-cache eviction:** the bounded FIFO cache evicted old nonces once full,
  allowing replay after cache flushing. It now fails closed (`503
  BLOCKED_REPLAY_CACHE_FULL`) rather than evicting.
- **Hardcoded shared secrets:** `run_harness.sh` now generates fresh per-run
  `TETRA_AUTH_TOKEN` / `TETRA_FOLD_SALT` secrets, and keystamps/integrity tags
  use HMAC-SHA256 with constant-time comparison.
- **Path robustness:** `firewall_bypass.sh` and `run_harness.sh` now locate the
  sandbox/repo whether `tetra_fold_sandbox/` is a sibling or inside the repo,
  and honor a `TETRA_CLI` override for build locations outside the checkout.

## Isolated multi-hop testbed (beyond loopback)

The loopback lab above remains the regression baseline for the HTTP schema
gates (`:9400`/`:9401`) and the classroom trials. A separate isolated 3-hop
testbed (`multi_hop_testbed.py`, documented in `MULTI_HOP_TESTBED.md`) adds a
`client -> gateway -> backend` topology on private `10.203.10.0/24` and
`10.203.20.0/24` subnets with no default routes and zero external targets:

- **`netns` backend (Linux root/CAP_NET_ADMIN):** real network namespaces, veth
  pairs, stateful nftables forward chain (conntrack, explicit allow on 9443,
  explicit drop on 9444, TCP-RST reject on 9445, ICMP admin-prohibited reject
  for blocked IP `10.203.20.99`, default drop), synchronized `tcpdump` PCAPs on
  both gateway interfaces, parsed nft counters, real TLS 1.2/1.3 backend with
  SNI/ALPN enforcement, and clean namespace teardown verification.
- **`userspace` backend (explicit unprivileged fallback for PRoot/Termux):**
  three isolated nodes over `AF_UNIX` virtual links in a private temp
  directory (no loopback TCP shortcuts), stateful gateway policy, inline
  passive TLS ClientHello SNI/ALPN DPI, real end-to-end TLS 1.2/1.3 handshakes,
  and synchronized ingress/egress PCAPs. Reported with
  `kernel_enforcement=false` and an explicit `fallback_reason`; never a silent
  loopback revert.
- **Fail-closed integration:** `run_harness.sh` runs the testbed as Step 2c,
  merges enforcement counters, PCAP SHA-256 digests, control-traffic
  classification (naive-filter miss vs. policy-gate decision), and backend
  checks into `audit_report.json`, requires `multi_hop_testbed_consistent=True`
  for overall `PASS`, and includes `multi_hop_report.json` in the unified audit
  digest. `TETRA_NET_BACKEND=netns` fails closed (exit 4) when kernel
  enforcement is unavailable.
- **Honest boundary:** folded-envelope acceptance by the allowed policy path
  remains cooperation under policy; blocked IP/port, wrong SNI/ALPN, non-TLS
  payloads, and raw markers are blocked or denied. No firewall-bypass claim is
  made.

