# No paid Apple Developer Program: ad-hoc signing, no notarization

The project does not pay for the Apple Developer Program, so it has no Developer ID and cannot notarize. Every bundle is ad-hoc signed (`codesign -s -`), which Apple Silicon requires to run any code. Releases are a zipped `.app` on GitHub Releases that users open once through System Settings > Privacy & Security > Open Anyway, or a build from source, which macOS never quarantines.

## Consequences

- No Homebrew cask: Homebrew disabled casks that fail Gatekeeper in September 2026.
- No AU v3 if a plugin is ever added: AU v3 rejects ad-hoc signing.
- macOS ties privacy permissions (microphone, system audio) to the code signature. The designated requirement of an ad-hoc build is its cdhash, so every rebuild and every release asks for them again. Apple's TN3127 says so for the microphone, and the M0 system-audio spike (#6) saw it for system audio; the M4 spec lists what follows.
- Signing lives in one `xtask` step, so a Developer ID can be swapped in later without other changes.
