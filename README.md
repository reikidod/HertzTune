# HertzTune

**Windows Performance & Latency Toolkit**

![HertzTune application icon](assets/hertztune.ico)

The application, executable, installer and shortcuts use the exact icon supplied for HertzTune. No alternative logo or generated mark is used.

HertzTune is a Rust-based Windows 10/11 utility focused on transparent system tuning, measurement, and reliable rollback.

## Project status

Early development — **not a production optimizer yet**. The first milestone establishes the desktop shell, a reversible registry-tweak engine, local backups, operation history, and Windows x64 CI. No FPS or latency improvement is promised without repeatable measurements.

## Distribution

Each GitHub Release is planned to contain two equivalent versions:

- `HertzTune-Portable-x64.zip` — extract and run `HertzTune.exe`; a marker file makes the application keep its data in the extracted folder.
- `HertzTune-Setup-x64.exe` — Inno Setup installer; application data is stored in the user's AppData directory.

Both packages contain the same application binary and feature set.

## Safety model

- The application requests administrator privileges at startup.
- Every supported registry change captures the previous value before writing.
- Rollback restores the previous registry type and raw bytes, or deletes the value if it did not exist.
- The write is read back and checked before it is reported as successful.
- Unsupported original registry types are rejected rather than overwritten.
- High-risk security changes (Defender, Firewall, VBS/HVCI, Windows Update, BCD) are excluded from the initial milestone.
- Restore points are supplemental; they are not a substitute for per-operation backups.
- Changes are not guaranteed to improve FPS or latency; results must be measured on the target PC.

## Build

On Windows with the stable MSVC Rust toolchain:

```powershell
rustup target add x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc
cargo test --target x86_64-pc-windows-msvc
```

## Current scope

The initial UI contains a dashboard, tuning catalog, operation history, and first-run safety acknowledgement. The first ten catalog entries modify user-level gaming, mouse, desktop, and accessibility settings. They are reversible preferences, not guaranteed FPS optimizations.

## License

MIT. See [LICENSE](LICENSE).
