# Tiny Synth

A small synthesizer for the browser.

Press <kbd>Space</kbd> to play. The pitch is *f* = 440 × 2<sup>n/12</sup>.

## How a note travels

```mermaid
flowchart LR
  K[Keyboard] --> S[Scale]
  S --> O[Oscillator]
  O --> F{Filter}
  F -->|low| A[Amplifier]
  F -->|high| A
```

## Notes

| Key | Note | Frequency |
|:----|:-----|----------:|
| `A` | La   |    440.00 |
| `S` | Si   |    493.88 |
| `D` | Do   |    523.25 |

- [x] twelve tones
- [ ] a reverb that does not crackle
