# Tests live at five seams only

Tests are written only at these seams, each through its public interface (the file name keeps its original "four"; ADR-0012 added the fifth on 2026-12-07):

1. **Engine offline render**: a Project state plus timed events goes in, an audio buffer comes out, compared with golden WAV files within a stated tolerance.
2. **Analysis**: audio goes in, Source Tempo and Source Key come out, measured against generated material whose answers are known.
3. **Project and Export**: saving and loading returns an equal Project; each kind of Export produces files whose contents are checked.
4. **App with a simulated audio device**: egui_kittest drives the real app through its accessibility tree and image snapshots, and a custom cpal host captures the audio it would play.
5. **Widgets in isolation**: every story in `s4mpler-gallery` (ADR-0012) is rendered by egui_kittest and compared with its approved image snapshot.

Fewer seams keep tests stable across refactors and let every test name an acceptance criterion. A test at any other seam needs the maintainer's approval first.
