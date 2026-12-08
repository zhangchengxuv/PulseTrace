# C++ migration oracle

These are test-only copies of mouse, keyboard and packet algorithms from commit
`592964c`, before the Rust migration. Only the namespace and local include paths
have changed. They are compiled into `rust_parity_tests`, never into PulseTrace.

Keep them independent from the Rust implementation. The differential replay
covers capacity limits, reset/removal/copy behavior, invalid input, clock and
retention boundaries, minute rollups, truncated link/IP headers and every packet
classification. All inputs are deterministic synthetic data.
