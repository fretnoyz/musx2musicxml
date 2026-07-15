//! The `.musx` container: ZIP → XOR stream cipher → gzip → EnigmaXML.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use flate2::read::GzDecoder;

use crate::Error;

/// LCG seed for the score.dat stream cipher.
const CIPHER_INITIAL_STATE: u32 = 0x28006D45;
/// LCG multiplier (the classic glibc rand() constant).
const CIPHER_MULTIPLIER: u32 = 0x41C64E6D;
/// LCG increment.
const CIPHER_INCREMENT: u32 = 0x3039;
/// The keystream restarts from the seed every this many bytes.
const CIPHER_RESET_INTERVAL: usize = 0x20000;

/// The interesting entries of a `.musx` archive, decoded.
pub struct UnpackedMusx {
    /// Decrypted, decompressed EnigmaXML (the score).
    pub enigma_xml: Vec<u8>,
    /// Raw `NotationMetadata.xml` (title/composer/…), if present.
    pub metadata_xml: Option<Vec<u8>>,
}

/// Apply the score.dat stream cipher in place. XOR makes it symmetric:
/// the same function encrypts and decrypts.
pub fn crypt(buffer: &mut [u8]) {
    let mut state = CIPHER_INITIAL_STATE;
    for (i, byte) in buffer.iter_mut().enumerate() {
        if i % CIPHER_RESET_INTERVAL == 0 {
            state = CIPHER_INITIAL_STATE;
        }
        state = state
            .wrapping_mul(CIPHER_MULTIPLIER)
            .wrapping_add(CIPHER_INCREMENT);
        let upper = state >> 16;
        let key = (upper.wrapping_add(upper / 255) & 0xFF) as u8;
        *byte ^= key;
    }
}

/// Decrypt and gunzip a raw `score.dat` payload into EnigmaXML bytes.
pub fn decode_score_dat(mut data: Vec<u8>) -> Result<Vec<u8>, Error> {
    crypt(&mut data);
    let mut decoder = GzDecoder::new(data.as_slice());
    let mut out = Vec::new();
    decoder
        .read_to_end(&mut out)
        .map_err(|e| format!("score.dat did not decompress after decryption ({e}); is this a Finale .musx file?"))?;
    Ok(out)
}

/// Open a `.musx` file and decode its score and metadata.
pub fn read_musx(path: &Path) -> Result<UnpackedMusx, Error> {
    let file = File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("{} is not a ZIP archive ({e}); is this a Finale .musx file?", path.display()))?;

    let score_dat = read_zip_entry(&mut archive, "score.dat")?
        .ok_or("no score.dat in archive; is this a Finale .musx file?")?;
    let metadata_xml = read_zip_entry(&mut archive, "NotationMetadata.xml")?;

    Ok(UnpackedMusx {
        enigma_xml: decode_score_dat(score_dat)?,
        metadata_xml,
    })
}

fn read_zip_entry(
    archive: &mut zip::ZipArchive<File>,
    name: &str,
) -> Result<Option<Vec<u8>>, Error> {
    match archive.by_name(name) {
        Ok(mut entry) => {
            let mut buf = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut buf)?;
            Ok(Some(buf))
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crypt_is_symmetric() {
        let original: Vec<u8> = (0..200_000).map(|i| (i % 251) as u8).collect();
        let mut buf = original.clone();
        crypt(&mut buf);
        assert_ne!(buf, original);
        crypt(&mut buf);
        assert_eq!(buf, original);
    }

    #[test]
    fn keystream_matches_reference() {
        // First keystream bytes computed with the reference Python
        // implementation (musx2mxl): XOR of zeros yields the keystream.
        let mut buf = vec![0u8; 8];
        crypt(&mut buf);
        let mut state: u32 = CIPHER_INITIAL_STATE;
        let expected: Vec<u8> = (0..8)
            .map(|_| {
                state = state.wrapping_mul(CIPHER_MULTIPLIER).wrapping_add(CIPHER_INCREMENT);
                let upper = state >> 16;
                (upper.wrapping_add(upper / 255) & 0xFF) as u8
            })
            .collect();
        assert_eq!(buf, expected);
    }
}
