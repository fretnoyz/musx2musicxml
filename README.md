# musx2musicxml

Convert Finale (`.musx`) music notation files to MusicXML 4.0 (`.musicxml`),
in Rust.

```
cargo build --release
./target/release/musx2musicxml score.musx            # writes score.musicxml
./target/release/musx2musicxml score.musx -o out.musicxml
./target/release/musx2musicxml score.musx --keep-enigmaxml   # also dump the intermediate XML
```

## How it works

A `.musx` file is a ZIP container. The score lives in `score.dat`, which is
encrypted with an XOR stream cipher and then gzip-compressed. The plaintext is
"EnigmaXML" — Finale's internal XML representation, reverse-engineered by the
community (there is no official documentation).

The pipeline is:

1. **Unzip** — read `score.dat` and `NotationMetadata.xml` from the archive.
2. **Decrypt** — XOR with a keystream from a linear congruential generator:
   `state = state × 0x41C64E6D + 0x3039 (mod 2³²)`, seeded with `0x28006D45`
   and re-seeded every `0x20000` bytes; each keystream byte is
   `((state >> 16) + (state >> 16) / 255) & 0xFF`.
3. **Decompress** — gunzip to EnigmaXML.
4. **Translate** — map EnigmaXML's model (staves → `staffSpec`, measures →
   `measSpec`, per-cell layers → `gfhold`/`frameSpec`, linked note entries with
   diatonic `harmLev`/`harmAlt` pitches and bit-flag EDU durations) to MusicXML.

The cipher constants and EnigmaXML interpretation are ported from the
MIT-licensed Python project [musx2mxl](https://github.com/joris-vaneyghen/musx2mxl)
by Joris Van Eyghen. The Rust port's musical output was cross-validated
against that implementation: identical results on a 4,142-case sweep of the
pitch/key/duration/transposition math, and note-for-note identical output on
end-to-end fixture conversions (including tuplets, chords, multiple voices,
key/time changes, repeats, and transposing instruments).

## What is supported

- Multiple staves/parts, part names (Finale styling tags stripped)
- Notes, rests, chords, grace notes, ties, dotted values
- Tuplets (including nested), with `time-modification` and start/stop notations
- Key signatures (major/minor, all keys) and mid-piece key changes
- Time signatures, including compound meters (6/8 …) and common/cut symbols
- Clefs (G/F/C/percussion variants, octave clefs) and clef changes
- Up to four voices per staff (Finale layers) via `backup`
- Repeat barlines, volta endings, double/final barlines
- Transposing instruments (`transpose` + adjusted key/pitch spelling)
- Title/composer from `NotationMetadata.xml`

## Known limitations

- Dynamics, expressions, slurs, articulations, lyrics, and chord symbols are
  not yet translated (the underlying data is parsed structure, welcome to add).
- Piano/grand staves export as two separate parts rather than one two-staff part.
- Tuplet note `<duration>` values follow the reference implementation's
  convention (notated value, with the ratio carried by `time-modification`);
  strict duration-summing validators may flag measures containing tuplets.
- Only `.musx` (Finale 2014+) is supported — not the older binary `.mus` format.

## Development

```
cargo test          # unit + end-to-end tests (a synthetic .musx is built in memory)
cargo clippy
```

`tests/roundtrip.rs` builds a real container (gzip + cipher + zip) and runs the
whole pipeline; `tests/fixtures/complex.enigmaxml` locks the behavior verified
against the reference converter.
