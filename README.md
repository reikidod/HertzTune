# HertzTune

**Windows Performance & Latency Toolkit**

HertzTune is a Rust-based Windows 10/11 utility focused on transparent system tuning, measurement, and reliable rollback.

## Project status

Early development — **not a production optimizer yet**. The first milestone establishes the desktop shell, a reversible registry-tweak engine, local backups, operation history, and Windows x64 CI. No FPS or latency improvement is promised without repeatable measurements.

## Distribution

Two equivalent release artifacts are planned:

- `HertzTune-Portable-x64.exe` — standalone executable.
- `HertzTune-Setup-x64.exe` — Inno Setup installer wrapping the same application binary.

The installer and portable build will use the same source and feature set.

## Safety model

- Every supported registry change must capture the previous value before writing.
- Rollback restores the exact previous registry type and data, or deletes the value if it did not exist.
- A failed write must not be reported as successful.
- High-risk security changes (Defender, Firewall, VBS/HVCI, Windows Update, BCD) are deliberately excluded from the initial milestone.
- Restore points are supplemental; they are not a substitute for per-operation backups.
- Run elevated only when a requested operation actually requires it. The UI can inspect permissions and explain elevation needs.

## Build

On Windows with the stable MSVC Rust toolchain:

```powershell
rustup target add x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc
cargo test
```

## Current scope

The initial UI contains a dashboard, tuning catalog, operation history, and safety information. Registry-backed options are user-level preferences and game capture settings; they are reversible but are not advertised as guaranteed FPS optimizations.

## License

MIT. See [LICENSE](LICENSE).
