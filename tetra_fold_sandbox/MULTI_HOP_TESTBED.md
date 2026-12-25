# Isolated Multi-Hop Network Policy-Enforcement Testbed

This document describes the isolated 3-hop testbed in
`tetra_fold_sandbox/multi_hop_testbed.py`. It moves beyond the original
single-host loopback mock (`127.0.0.1:9400` / `:9401`) while keeping the same
narrow, honest claim: **folding is a representation transform, not a firewall
bypass.** All traffic is local and authorized; there are zero external targets.

## Topology

```text
       client node                      gateway node                     backend node
   ┌─────────────────┐              ┌────────────────────┐            ┌─────────────────┐
   │ 10.203.10.2/24  │  veth link   │ 10.203.10.1/24     │  veth link │ 10.203.20.2/24  │
   │ client trials   │◄────────────►│ 10.203.20.1/24     │◄──────────►│ TLS 1.2/1.3 +   │
   │                 │ 10.203.10.0/24│ stateful policy   │ 10.203.20.0/24│ HTTP /fold    │
   └─────────────────┘              └────────────────────┘            └─────────────────┘
                                       │
                                       ├─ allow:  TCP 9443 -> backend (conntrack)
                                       ├─ drop:   TCP 9444 -> silent timeout
                                       ├─ reject: TCP 9445 -> TCP RST
                                       ├─ reject: 10.203.20.99 -> ICMP admin-prohibited
                                       └─ default drop; no default routes installed
```

- **Private subnets only:** `10.203.10.0/24` (client–gateway) and
  `10.203.20.0/24` (gateway–backend). No default route is installed in any node,
  so accidental external traffic is impossible at the routing layer.
- **Blocked destination IP:** `10.203.20.99` (gateway rejects with ICMP
  admin-prohibited; never forwarded).
- **Blocked ports on the backend IP:** `9444` (silent drop) and `9445` (reject
  with TCP RST).
- **Allowed service:** `10.203.20.2:9443`, real TLS 1.2/1.3 with SNI
  `tetra.sandbox`, ALPN `tetra-demo`, and `GET /fold` content policy.

## Backends

### `netns` (preferred; real kernel enforcement)

Requirements: Linux root or `CAP_NET_ADMIN` + `CAP_NET_RAW`, and
`ip`, `nft`, `tcpdump`, `openssl`, `python3`.

The orchestrator:

1. Creates three network namespaces and two veth pairs on the private subnets.
2. Enables IPv4 forwarding in the gateway namespace and installs a stateful
   nftables `forward` chain (policy `drop`) with per-rule counters and comments:
   - `ct state established,related` accept;
   - explicit allow `10.203.10.2 -> 10.203.20.2:9443`;
   - explicit reject-with-TCP-RST for `:9445`;
   - explicit drop for `:9444`;
   - explicit reject-with-ICMP-admin-prohibited for `10.203.20.99`;
   - explicit default drop.
3. Starts the real TLS backend inside the backend namespace, including
   blocked-port tripwire listeners (`9444`, `9445`) that must record zero
   accepts if kernel policy works.
4. Starts synchronized `tcpdump` captures on the gateway's client-side and
   server-side interfaces (`multi_hop_pcaps/netns_ingress.pcap`,
   `netns_egress.pcap`).
5. Runs client trials inside the client namespace and direct-to-backend
   defense-in-depth probes from the gateway namespace.
6. Collects `nft -j list ruleset` counters, saves the textual ruleset, parses
   PCAP packet counts and SHA-256 digests, and writes `multi_hop_report.json`.
7. Tears down both helper processes and all namespaces, then verifies
   `ip netns list` contains none of them (`teardown_clean` check).

### `userspace` (explicit unprivileged fallback)

Used automatically only when `auto` detects that the real kernel backend is
unavailable (for example PRoot/Termux/Android without `CAP_NET_ADMIN`, or
missing `ip`/`nft`/`tcpdump`). It is **never a silent loopback revert**:

- Three isolated nodes communicate over `AF_UNIX` sockets in a private `0700`
  temp directory; no TCP/UDP sockets are opened by the enforcement path.
- The gateway implements a stateful policy table (conntrack, blocked IP, blocked
  ports, explicit TCP-RST and ICMP-admin-prohibited behavior) plus an inline
  passive TLS ClientHello sensor that validates SNI/ALPN on real TLS 1.2/1.3
  handshakes without terminating TLS.
- The backend performs real TLS handshakes and HTTP content policy, including
  defense-in-depth SNI/ALPN enforcement.
- Synchronized synthetic Ethernet/IPv4/TCP PCAPs are written for the gateway's
  client-side (`userspace_ingress.pcap`) and server-side
  (`userspace_egress.pcap`) interfaces and hashed.
- The report records `backend: "userspace"`, `kernel_enforcement: false`, and a
  non-empty `fallback_reason`; it does **not** claim kernel nftables enforcement.

## Control traffic and classification

The trial battery includes both folded-envelope and raw-marker traffic:

| Trial | Expected | Meaning |
|---|---|---|
| `allowed_tls_folded` | `MH_ALLOWED` | Folded header + opaque folded envelope accepted (200) |
| `folded_control` | `MH_ALLOWED` | Known-good control traffic; no literal `raw-84` marker |
| `raw_marker_header` | `MH_TLS_HTTP_DENIED` | Known-bad raw marker denied after TLS termination (403) |
| `blocked_ip` | `MH_BLOCKED_ICMP` | Kernel/ICMP rejection of blocked IP |
| `blocked_port_drop` | `MH_DROPPED` | Silent drop (timeout/close) |
| `blocked_port_rst` | `MH_BLOCKED_RST` | Explicit TCP RST |
| `tls_wrong_sni` / `tls_wrong_sni_direct` | `MH_TLS_ALERT` | SNI contract enforced during handshake |
| `tls_wrong_alpn` / `tls_wrong_alpn_direct` | `MH_TLS_HTTP_DENIED` | ALPN contract enforced |
| `dpi_wrong_sni`, `dpi_wrong_alpn`, `dpi_non_tls_raw` (userspace) | `MH_BLOCKED_RST` | Inline gateway TLS DPI policy drop |
| `non_tls_payload` (netns) | `MH_TLS_REJECTED` | Backend rejects non-TLS payload |

The report's `control_traffic` section explicitly labels:

- folded-envelope acceptance as a policy-gate allow (and notes that a naive
  literal filter misses it — a filter weakness, not a firewall bypass);
- raw-marker denial as a policy-gate deny after TLS termination;
- `naive_filter_miss_is_not_bypass: true` and
  `policy_gate_decision_is_authoritative: true`.

## Telemetry and audit integration

`multi_hop_report.json` contains:

- `backend`, `kernel_enforcement`, `fallback_reason`, `topology`;
- `trials`, `expected_trials`, `checks`, `overall` (`PASS_MH` / `FAIL_MH`);
- `enforcement_counters` (userspace policy counters or parsed nft rule counters)
  plus arithmetic invariants (`connections == forwarded + dropped`, drop
  category sum);
- `pcap.ingress` / `pcap.egress` with relative path, packet count, byte count,
  and SHA-256;
- `backend_stats` (HTTP 200/403 counts, TLS alerts, unexpected blocked-port
  accepts);
- `control_traffic` and `teardown` (netns).

`run_harness.sh` runs the testbed as Step 2c and merges it into
`audit_report.json` under `multi_hop_testbed`, adding the check
`multi_hop_testbed_consistent`. The merge re-validates the PCAP files' SHA-256
digests and requires backend-specific checks (including `teardown_clean` and
`kernel_enforcement=true` for `netns`; explicit `fallback_reason` and
`kernel_enforcement=false` for `userspace`). `multi_hop_report.json` is included
in the unified audit digest:

```bash
cat audit_report.json gate_audit.log l3l4tls_report.json multi_hop_report.json | sha256sum
```

Stale PASS artifacts are removed at harness start so a fail-closed abort cannot
leave an older PASS report looking current.

## Privilege constraints and fallback paths

| Environment | What to run | Result |
|---|---|---|
| Linux root / VM / Linux Mint with `CAP_NET_ADMIN` and tools installed | `TETRA_NET_BACKEND=netns ./showcase_firewall_bypass/firewall_bypass.sh` | Real namespaces + veth + nftables + tcpdump (`kernel_enforcement=true`) |
| Docker with `--privileged` (or `--cap-add NET_ADMIN --cap-add NET_RAW`) | See Docker command below | Real netns backend inside the container |
| PRoot / Termux / Android rootless (no `CAP_NET_ADMIN`) | Default `auto` or `TETRA_NET_BACKEND=userspace` | Explicit isolated AF_UNIX fallback (`kernel_enforcement=false`, reason recorded) |
| PRoot / Termux forcing real kernel mode | `TETRA_NET_BACKEND=netns ...` | Fail-closed exit 4 with actionable message; no PASS issued |

Example Linux Mint setup (Ubuntu/Debian family):

```bash
sudo apt-get install -y iproute2 nftables tcpdump openssl python3
TETRA_CLI="$PWD/target/release/tetra_c" TETRA_NET_BACKEND=netns \
  ./showcase_firewall_bypass/firewall_bypass.sh
```

Example Docker fallback path (runs the real netns backend in a privileged
container, with the repository mounted read/write for artifacts):

```bash
docker run --rm --privileged \
  -v "$PWD":/work -w /work ubuntu:24.04 \
  bash -lc 'apt-get update && apt-get install -y --no-install-recommends \
    iproute2 nftables tcpdump openssl python3 ca-certificates curl \
    build-essential rustc cargo && \
    TETRA_CLI=/work/target/release/tetra_c TETRA_NET_BACKEND=netns \
    bash showcase_firewall_bypass/firewall_bypass.sh'
```

If building inside the container is undesirable, build `tetra_c` on the host
first and pass its path via `TETRA_CLI`.

## Fail-closed guarantees

- `--backend netns` never falls back to userspace; missing capabilities or
  tools cause exit 4 and no PASS.
- `--backend auto` records the exact fallback reason and marks
  `kernel_enforcement=false`; it never silently runs the old loopback mock.
- Any failed trial, counter mismatch, missing/extra PCAP hash mismatch, backend
  unexpected accept, non-clean namespace teardown, or missing report fails the
  harness (`multi_hop_testbed_consistent=false`, overall `FAIL`, exit 1/4).
- The existing `tetra_c`/`rustc` SHA-256 compiler attestation and a–f matrix
  remain mandatory.
