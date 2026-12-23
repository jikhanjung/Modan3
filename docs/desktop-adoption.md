# Desktop guidelines → Modan3 (Rust)

`.guides/desktop/README.md` is written for Python + Qt + PyInstaller. This page maps its
prioritized checklist to this repository and records what is deliberately not done, so a
choice can be told apart from a gap.

| # | Guideline item | In Modan3 | Status |
|---|---|---|---|
| 1 | Cross-platform CI matrix + headless smoke | `test.yml`: {ubuntu, windows, macos} × {MSRV 1.85, pinned 1.100.1}; runs `modan3 --version` | ✅ |
| 2 | Lint + tests gating | No `continue-on-error`; clippy `-D warnings`. Branch protection after CI is green | ⏳ protection |
| 3 | One linter/formatter, version-pinned | rustfmt + clippy, pinned by `rust-toolchain.toml` (one place, used locally and in CI) | ✅ |
| 4 | `filterwarnings = error` | Rust equivalent: warnings are errors in CI (`-D warnings`) | ✅ |
| 5 | Hashed lockfiles + `--require-hashes` + audit | `Cargo.lock` committed (checksummed), `--locked` everywhere, `cargo audit` job | ✅ |
| 6 | `guard_slot` + global excepthook | Panic hook in `main.rs`; per-callback guarding depends on the GUI toolkit | ⏳ with GUI |
| 7 | Coverage gate | Not yet (solo scale: measure later, maybe don't gate) | ⚪ deliberately later |
| 8 | Static type checking | Built into Rust | ✅ n/a |
| 9 | Version single source + consistency test | `[workspace.package] version`; `tests/version.rs` checks the binary and CHANGELOG | ✅ |
| 10 | Packaged-artifact smoke, signing | `release.yml` unpacks the archives and runs `--self-test` on 3 OS (prototypes); signing deferred | ✅ smoke / ⏳ signing |
| 11 | Property-based / fuzz tests for parsers and numerics | The TPS and OBJ parsers have example-based tests only; property tests are still missing | ⏳ |
| 12 | File locations + installer identity | Identifiers fixed in `identity.rs` (new AppId GUID, not Modan2's); directories later | ✅ ids / ⏳ dirs |
| 13 | Verify each gate sees what you think | Run once against known-bad input after the first CI run | ⏳ |

## Deliberately not done (solo scale)

- Code signing / notarization: deferred until there are outside users.
- Dependabot / Renovate: not for now (commit-to-main, noisy).
- Per-push packaging builds: `release.yml` runs on `release/**` branches and `v*` tags only.
