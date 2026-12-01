# The showcase's comparison fonts

The fonts the showcase sets its text in when its shots are compared with its approved pictures (`showcase::shots`): a
fontconfig configuration of only this directory (`KOMPOZ_FONTS` on every platform), so no other font of the machine
takes part, and every machine draws the same text. Together they cover every character the showcase writes (its
Devanagari, Hebrew, CJK and emoji samples included), so its pictures show text as a desktop with those fonts would.

All are under the SIL Open Font License 1.1 (`OFL.txt`): Copyright 2022 The Noto Project Authors
(https://github.com/notofonts); Noto Sans CJK Copyright 2014-2021 Adobe (http://www.adobe.com/), with Reserved Font
Name 'Source'; Noto Color Emoji Copyright 2021 Google Inc. None of the others has a Reserved Font Name. Nothing was downloaded: they are subsets of the fonts
installed on the machine they were made on (Arch Linux `noto-fonts 1:2026.11.01-1`: Noto Sans 2.015, Noto
Sans Mono 2.014, Noto Sans Arabic 2.013, Noto Sans Symbols 2.003; 2026-12-02 from the installed noto-fonts,
noto-fonts-cjk and noto-fonts-emoji: Noto Sans Symbols 2, Noto Sans Math 3.000, Noto Sans Hebrew 3.001, Noto Sans
Devanagari 2.007, Noto Sans CJK JP 2.004, Noto Color Emoji 2.057), keeping every table but the characters the
showcase doesn't use (`pyftsubset --layout-features='*'`: an emoji sequence keeps its ligature). KompozR draws the showcase with these subsets exactly as with the whole fonts
(its shots byte for byte the same; checked when they were made).

| File | Size | Characters kept |
| --- | --- | --- |
| `NotoSans-Regular.ttf`, `NotoSans-Medium.ttf`, `NotoSans-Bold.ttf`, `NotoSansMono-Regular.ttf` | 77–92 KB | U+0020–007E, U+00A0–017F (Latin-1, Latin Extended-A: Turkish), U+2010–2027, U+2030–205E (punctuation), U+20A0–20C0 (currency: ₺), U+2190–2193 (arrows), U+2212 |
| `NotoSansArabic-Regular.ttf` | 82 KB | U+0020–007E, U+00A0, U+0600–06FF, U+FE70–FEFF, U+200C–200F |
| `NotoSansSymbols-Regular.ttf` | 7 KB | U+0020, U+2190–21FF (←) |
| `NotoSansSymbols2-Regular.ttf` | 42 KB | U+0020, U+2600–26FF (★), U+25A3, U+2702, U+2713, U+2764 |
| `NotoSansMath-Regular.ttf` | 21 KB | U+0020, U+2211, U+221A, U+22EE (⋮), U+29C9, U+266B |
| `NotoSansHebrew-Regular.ttf` | 11 KB | U+0020, U+05D0–05EA |
| `NotoSansDevanagari-Regular.ttf` | 19 KB | the showcase's Devanagari, U+25CC |
| `NotoSansCJKjp-Regular.otf` | 21 KB | U+0020, 中文 日本語 한국어 |
| `NotoColorEmoji.ttf` | 152 KB | the showcase's emoji and their sequences (ZWJ, flags, tag flags, keycaps, skin tones) |

Made with fontTools 4.68's pyftsubset, each as:

```
pyftsubset /usr/share/fonts/noto/<file> --unicodes="<the characters above>" --layout-features='*' \
    --name-IDs='*' --name-languages='*' --notdef-outline --glyph-names --output-file=<file>
```
