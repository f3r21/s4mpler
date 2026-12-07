# Rust everywhere, UI drawn with egui

All code is Rust. The UI is egui on eframe, rendered with wgpu (Metal); the menu bar is native through muda and file dialogs through rfd. egui won because egui_kittest lets an agent drive the full app through the accessibility tree and compare image snapshots inside `cargo test`, with no Xcode or WebDriver, and because the three waveform views are custom drawing in any toolkit, so native widgets add nothing there.

## Considered Options

- SwiftUI with a Rust core through UniFFI: native look, but UI tests need Xcode and XCUITest.
- Tauri: needs an embedded WebDriver on macOS and adds TypeScript as a second language.
