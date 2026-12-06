# Vendored crates

## smoltcp-0.14.0

The published crate `smoltcp-0.14.0.crate` from crates.io (sha256
`b6f8b28ad56c6e35524a37dd492af5d1a47e31e1a4d175cd12f89c075f01980f`), unpacked as is,
license 0BSD (`LICENSE-0BSD.txt`). `kernel/Cargo.toml` uses it through
`[patch.crates-io]`.

One change (ADR 0029): in `src/socket/tcp.rs`, `RTTE_MIN_RTO` is `200` instead of `1000`
(plus one comment line). smoltcp 0.14 has no setting for it.

Check that nothing else differs:

```sh
tmp=$(mktemp -d)
curl -sL https://static.crates.io/crates/smoltcp/smoltcp-0.14.0.crate | tar xz -C "$tmp"
diff -r "$tmp/smoltcp-0.14.0" kernel/vendor/smoltcp-0.14.0
```

When moving to a newer smoltcp: unpack the new crate here, make the same change, update
the version in `kernel/Cargo.toml`, and re-run `ktest-tcprto` (it fails with smoltcp's own
1 s minimum).
