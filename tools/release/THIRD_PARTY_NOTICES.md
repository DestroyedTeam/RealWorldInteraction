# Third-Party Notices

This Real World Interaction (RWI) release bundle statically links open-source
Rust crates declared in `Cargo.toml` / `Cargo.lock`. Key runtime dependencies
and their upstream licenses include:

- **`jpeg-encoder`** (JPEG overview preview encoder in `rwi-imaging`): dual-licensed `MIT OR Apache-2.0`
- **`png`** (lossless PNG capture & crop encoder/decoder in `rwi-imaging`): dual-licensed `MIT OR Apache-2.0`
- **`rmcp`** (Model Context Protocol SDK in `rwi-mcp`): `MIT`
- **`tokio`**, **`serde`**, **`serde_json`**, **`schemars`**, **`uuid`**, **`base64`**, **`sha2`**: `MIT OR Apache-2.0`
- **`rustls`**, **`rustls-webpki`**, **`tokio-rustls`**: `Apache-2.0 OR ISC OR MIT`
- **`ring`**: `ISC` / OpenSSL / BoringSSL permissive license (see crate LICENSE)
- **`rquickjs`**: `MIT` (QuickJS: `MIT`)
- **`core-graphics`**, **`core-foundation`**, **`objc2`** (macOS native bindings): `MIT OR Apache-2.0`
- **`windows`** (Windows Win32/UIA bindings): `MIT OR Apache-2.0`

Exact pinned crate versions and checksums are recorded in the repository's
`Cargo.lock` for the commit recorded in `MANIFEST.json`.
