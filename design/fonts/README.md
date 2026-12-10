# Fonts

| File | Family | Weight |
|---|---|---|
| `B612-Regular.ttf` | B612 | 400 |
| `B612-Bold.ttf` | B612 | 700 |
| `B612Mono-Regular.ttf` | B612 Mono | 400 |
| `B612Mono-Bold.ttf` | B612 Mono | 700 |
| `NotoSansSymbols2-Regular.ttf` | Noto Sans Symbols 2 | 400 |

Copyright 2012 The B612 Project Authors, from https://github.com/polarsys/b612 at commit 48ac6ba67ecab8123e8e36d6aa05367db0c7b638, under the SIL Open Font License 1.1 (`OFL.txt`), allowed for font files by ADR-0008. PolarSys, PolarSys B612 and B612 are trademarks of The Eclipse Foundation: ship the files unmodified, never renamed or subset, with `OFL.txt` inside the app bundle (as `Contents/Resources/OFL-B612.txt`).

Noto Sans Symbols 2 is the fallback of every family for symbols B612 lacks, such as ⌘ (U+2318). Copyright 2022 The Noto Project Authors, from https://github.com/notofonts/symbols release `NotoSansSymbols2-v2.008` (https://github.com/notofonts/symbols/releases/download/NotoSansSymbols2-v2.008/NotoSansSymbols2-v2.008.zip, file `NotoSansSymbols2/unhinted/ttf/NotoSansSymbols2-Regular.ttf`), under the SIL Open Font License 1.1 (`OFL-NotoSansSymbols2.txt`, from the same release), allowed for font files by ADR-0008. Ship it unmodified, with `OFL-NotoSansSymbols2.txt` inside the app bundle (as `Contents/Resources/OFL-NotoSansSymbols2.txt`).

`cargo xtask bundle` copies the licences into the bundle and fails when a font in this folder has no licence in its `FONT_LICENCES` table, or when that licence is missing from the built bundle. A new font needs its licence file here and an entry there.

SHA-256 of the shipped files:

```
91749541ac7b2c328b58832b7e2c4df809d7e2ba38d62a3a5aa3f8e38b271814  B612-Bold.ttf
139dce659100a83bf95b48474696e448bee95631ef84fd3d0437ced2bf33cf73  B612-Regular.ttf
b467b1d19fdabed42be51d87e38c86645ceeff2f828f294775188d00d1fd68ca  B612Mono-Bold.ttf
b98cb96cc8a6206dae08c063d60902df7e6d40f86139ebdb97256704253c9c69  B612Mono-Regular.ttf
c4a0a80f0041ce4be81e2478faad22776d23edb98ae3f0d19bd37044820ecf9d  NotoSansSymbols2-Regular.ttf
```
