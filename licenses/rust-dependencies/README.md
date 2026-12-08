# Cargo dependency notices

These are unmodified license/notice files from the registry packages fixed by
`Cargo.lock`. `sources.json` lists the package version, declared SPDX expression,
public crate source and SHA-256 of each retained file. They are copied into both
portable and installed packages. Cargo caches and package source are not shipped.

Runtime serialization uses serde/serde_json and their dependencies. The optional
native Windows feature uses Microsoft's pinned windows-rs bindings and their
COM/Windows support crates; operating-system DLLs are not copied into the package.
The optional
SQLite build uses cc, find-msvc-tools and shlex only during compilation. SQLite
itself remains the separately pinned upstream amalgamation with its existing
public-domain status. The Rust standard-library notices are kept separately in
`../rust-1.93.1/`.
