# Vendored sources (PROTOTYPE)

Copied verbatim; only the headers the spike compiles.

| Library | Upstream | Commit | Licence |
|---|---|---|---|
| Signalsmith Stretch 1.3.2 | https://github.com/Signalsmith-Audio/signalsmith-stretch | `88061fd4eda56a2353c5d65c74aa3f4ccf76f9da` (2026-10-22) | MIT |
| Signalsmith Linear 0.6.6 | https://github.com/Signalsmith-Audio/linear | `7bb1c8f36794d6980080ce817c91f8da8fe56a66` (tag `0.6.6`) | MIT |

`signalsmith-stretch.h` includes `signalsmith-linear/stft.h`; the Stretch
`CMakeLists.txt` at that commit pins Linear at tag `0.6.6`. With
`SIGNALSMITH_USE_ACCELERATE` defined, `fft.h` includes
`platform/fft-accelerate.h`.
