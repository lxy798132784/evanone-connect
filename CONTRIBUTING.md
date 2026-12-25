# Contributing

Thanks for your interest in Evanone Connect.

## Before you start

- **New client adapter:** open an issue first with the tool's official config path, file format and a sample (with keys removed). Adapter writes must merge rather than overwrite user settings.
- **Bug reports:** include your Windows build, Evanone Connect version, the card ID, and the error dialog details (keys are redacted automatically).

## Development setup

1. Install Rust 1.88+ and Node.js 18+.
2. `npm install`
3. `cd src-tauri && cargo test`
4. `python dev/gen_preview.py` and run the `dev/verify_*.py` UI checks when changing `ui/`.

Keep changes scoped: one adapter or one fix per PR, with a short description of what was verified on a real machine.

## Pull request checklist

- `cargo test` passes and no new compiler warnings.
- Screenshots/previews regenerated if `ui/` changed.
- No secrets, personal API keys or absolute local paths in commits.
- Documentation updated when adding or renaming a card.

By contributing you agree that your contributions are licensed under the [MIT License](LICENSE).
