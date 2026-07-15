//! Convert Finale `.musx` files to MusicXML.
//!
//! A `.musx` file is a ZIP container. The score itself lives in `score.dat`,
//! which is an XOR stream cipher over gzip-compressed "EnigmaXML" — Finale's
//! internal XML representation. This crate unpacks that container and
//! translates a core subset of EnigmaXML into MusicXML 4.0 (partwise).
//!
//! The cipher constants and the EnigmaXML mapping are ported from the
//! MIT-licensed Python project `musx2mxl` by Joris Van Eyghen
//! (<https://github.com/joris-vaneyghen/musx2mxl>).

pub mod container;
pub mod convert;
pub mod enigma;
pub mod music;
pub mod xmlout;

use std::path::Path;

pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// Convert a `.musx` file on disk to a `.musicxml` file on disk.
///
/// If `keep_enigmaxml` is set, the intermediate decoded EnigmaXML is written
/// next to the output with an `.enigmaxml` extension (useful for debugging).
pub fn convert_musx_file(input: &Path, output: &Path, keep_enigmaxml: bool) -> Result<(), Error> {
    let unpacked = container::read_musx(input)?;

    if keep_enigmaxml {
        let dump = output.with_extension("enigmaxml");
        std::fs::write(&dump, &unpacked.enigma_xml)?;
    }

    let enigma_text = String::from_utf8_lossy(&unpacked.enigma_xml);
    let metadata_text = unpacked
        .metadata_xml
        .as_deref()
        .map(|b| String::from_utf8_lossy(b).into_owned());

    let musicxml = convert::convert(&enigma_text, metadata_text.as_deref())?;
    std::fs::write(output, musicxml)?;
    Ok(())
}
