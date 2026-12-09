# C++ migration oracle

These are test-only snapshots from before the corresponding Rust migration:
mouse, keyboard and packet algorithms from `592964c`; usage/music timelines,
update/rankings/protocol, campus/journal, SQLite and cloud crypto from `6539e36`.
The configuration `.inc` files extract the original defaults and validation
functions; the controller snapshot spells the WinHTTP port alias as `uint16_t`.
Namespaces and local includes isolate the old code from production symbols.
Snapshots compile only into the differential test executables, never PulseTrace.

Core RPC and input-snapshot routines were frozen from `209ab29`. The core query
oracle uses synthetic monitor stubs; its already-validated persistence and campus
APIs remain shared. The input oracle substitutes a controlled clock and retains
the original aggregation/handoff routine. These adapters isolate business parity
from live Windows collection and never intercept another application's input.

Network observations and interface selection were frozen from `27a6ab7`. Their
IP Helper/clock/COM calls are redirected to deterministic synthetic fixtures and
the NDIS capture object is a stub. The original counter, route, event, selection
and status logic stays independent from the Rust model.

NDIS capture was frozen from `0c97ff3`. Its event filters, counter bins, archive
merge, quality and rate logic remain independent. The replay adds a synthetic
event/metadata entry point and redirects clock/control calls; it never starts a
real ETW session. The separate native lifecycle test creates only provider-free
fixture sessions and checks exited-owner cleanup and live/nonmatching retention.

Process traffic was frozen from `075cbf4`. Replay supplies synthetic payloads,
gate state and predetermined TDH schema results without starting ETW. The old
counter/queue code remains independent; native Rust tests separately cover TDH
metadata bounds, callbacks and process-handle lifetime attribution.

Keep them independent from the Rust implementation. The differential replay
covers capacity limits, reset/removal/copy behavior, invalid input, clock and
retention boundaries, minute rollups, truncated link/IP headers and every packet
classification. All inputs are deterministic synthetic data.

Local executable icon extraction was frozen from `483fcc4`. Only the namespace
and its qualification change; both versions use the same Windows GDI+ PNG codec.
The ranking executable compares exact data URIs for the built PulseTrace resource,
synthetic malformed files, Unicode paths and rejected locations. It never runs a
fixture executable or reads a user's traffic or input history.

The Atom version-only fallback was frozen from `5a4eab0`. Its XmlLite parsing,
namespace/path checks and errors remain independent; SemVer uses the separately
validated public model. Feed parity includes original byte encodings, prohibited
DTDs, depth/size limits and stable/preview filtering. No external entity is read.

Installer SHA-256, PE64 and WinTrust primitives were frozen from `85abedf`, with
only namespace isolation and a test accessor for the private PE checker. Native
comparisons use synthetic files and the original revocation/publisher policy;
they never execute an installer or add a certificate to a system trust store.

Update WinHTTP transport was frozen from `d47fc7f`, with namespace isolation.
The default test compares refused URLs and cancellation without network I/O.
The explicit live-read option performs only GitHub release metadata GETs and
checks streaming, response limits, cancellation and sink rejection; no installer
is downloaded or executed and no system proxy/TLS settings are changed.
