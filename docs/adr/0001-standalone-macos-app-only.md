# Standalone macOS app only, no plugin in v1

s4mpler v1 ships as a standalone app, not as an AU, VST3 or CLAP plugin. A standalone app drops the plugin shell (clack, clap-wrapper and its C++ SDKs), three format validators and DAW-compatibility testing, and an unsigned app can be opened with macOS "Open Anyway" while an unsigned plugin needs Terminal. The engine sits in its own crate with no UI or device dependencies, so a plugin can wrap it later.

## Considered Options

- CLAP-first plugin with AU v2 and VST3 through clap-wrapper: brings C++ into the build and host testing into every release.
- The truce framework (all formats from Rust): one apparent maintainer, seven major versions in about six months.
