//! Music math ported from the reference converter: Finale's key numbers,
//! diatonic pitch levels, duration bit-flags, clef glyphs, and barline styles.

/// Order in which sharps (front) and flats (back) accumulate.
const SHARPS_AND_FLATS: [char; 7] = ['F', 'C', 'G', 'D', 'A', 'E', 'B'];

const NOTE_STEPS: [char; 7] = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];

/// Duration bit-flags in EDUs (1024 = quarter note). The highest set bit is
/// the note type; each contiguous lower bit is an augmentation dot.
const FLAG_TO_TYPE: [(i64, &str); 14] = [
    (32768, "maxima"),
    (16384, "long"),
    (8192, "breve"),
    (4096, "whole"),
    (2048, "half"),
    (1024, "quarter"),
    (512, "eighth"),
    (256, "16th"),
    (128, "32nd"),
    (64, "64th"),
    (32, "128th"),
    (16, "256th"),
    (8, "512th"),
    (4, "1024th"),
];

/// Finale key number → (mode, fifths). Key 0–7 are major sharp keys,
/// 255 down to 249 major flat keys; 256 offsets the same scheme for minor.
/// `transp_key_adjust` shifts for transposing instruments.
pub fn mode_and_fifths(key: Option<i64>, transp_key_adjust: i64) -> (&'static str, i64) {
    let mode = match key {
        Some(k) if k >= 256 => "minor",
        _ => "major",
    };
    let mut fifths = match key {
        None => 0,
        Some(k) if k > 384 => k - 512,
        Some(k) if k > 128 => k - 256,
        Some(k) => k,
    };
    fifths += transp_key_adjust;
    if fifths > 7 {
        fifths -= 12;
    }
    if fifths < -7 {
        fifths += 12;
    }
    (mode, fifths)
}

/// Accidental implied by the key signature for a given step letter.
fn alter_from_key(step: char, fifths: i64) -> i64 {
    if fifths == 0 {
        0
    } else if fifths > 0 {
        let sharps = &SHARPS_AND_FLATS[..fifths.min(7) as usize];
        if sharps.contains(&step) {
            1
        } else {
            0
        }
    } else {
        let start = (7 + fifths).max(0) as usize;
        let flats = &SHARPS_AND_FLATS[start..];
        if flats.contains(&step) {
            -1
        } else {
            0
        }
    }
}

/// Convert Finale's diatonic pitch (harmLev relative to the key's tonic at
/// the middle-C octave, harmAlt chromatic offset) to MusicXML step/alter/octave.
pub fn step_alter_octave(
    harm_lev: i64,
    harm_alt: i64,
    key: Option<i64>,
    transp_key_adjust: i64,
    transp_interval: i64,
) -> (char, i64, i64) {
    let (mode, fifths) = mode_and_fifths(key, transp_key_adjust);
    let harm_lev = if mode == "minor" { harm_lev - 2 } else { harm_lev };
    let index = (harm_lev + 4 * fifths).rem_euclid(7) as usize;
    let step = NOTE_STEPS[index];
    let (_, fifths_no_adjust) = mode_and_fifths(key, 0);
    let octave = 4 + (harm_lev + (4 * fifths_no_adjust).rem_euclid(7) + transp_interval).div_euclid(7);
    let octave = octave.clamp(0, 9);
    let alter = harm_alt + alter_from_key(step, fifths);
    (step, alter, octave)
}

/// Decode a duration bit-field into (note type, number of dots).
/// Returns `None` for the type when the value has no recognized flag.
pub fn type_and_dots(dura: i64) -> (Option<&'static str>, u32) {
    let mut note_type = None;
    let mut dots = 0;
    for (flag, name) in FLAG_TO_TYPE {
        if dura & flag != 0 {
            if note_type.is_none() {
                note_type = Some(name);
            } else {
                dots += 1;
            }
        } else if note_type.is_some() {
            break;
        }
    }
    (note_type, dots)
}

/// Map an Engraver-font clef glyph codepoint to (sign, octave change).
pub fn clef_sign_from_char(clef_char: Option<i64>) -> (&'static str, i64) {
    match clef_char {
        Some(38) => ("G", 0),
        Some(63) => ("F", 0),
        Some(66) => ("C", 0),
        Some(86) => ("G", -1),
        Some(116) => ("F", -1),
        Some(160) => ("G", 1),
        Some(139) | Some(214) => ("percussion", 0),
        Some(230) => ("F", 1),
        Some(57424) => ("G", 0),
        Some(57425) => ("G", -2),
        Some(57426) => ("G", -1),
        Some(57427) => ("G", 1),
        Some(57428) => ("G", 2),
        Some(57429) => ("G", -1),
        Some(57430..=57435) => ("G", 0),
        Some(57436) => ("C", 0),
        Some(57437) => ("C", -1),
        Some(57438..=57441) => ("C", 0),
        Some(57442) => ("F", 0),
        Some(57443) => ("F", -2),
        Some(57444) => ("F", -1),
        Some(57445) => ("F", 1),
        Some(57446) => ("F", 2),
        Some(57447) | Some(57448) => ("F", 0),
        Some(57449..=57452) => ("percussion", 0),
        Some(61478) | Some(61503) => ("F", 0),
        _ => ("G", 0),
    }
}

/// Finale barline keyword → MusicXML bar-style.
pub fn bar_style(bar_line_type: &str, bac_rep_bar: bool, bar_ending: bool) -> &'static str {
    if bac_rep_bar || bar_ending {
        return "light-heavy";
    }
    match bar_line_type {
        "none" => "none",
        "normal" => "regular",
        "double" => "light-light",
        "final" => "light-heavy",
        "solid" => "heavy",
        "dash" => "dashed",
        "partial" => "tick",
        _ => "regular",
    }
}

/// Translate a Finale transposition interval (concert → written) into
/// MusicXML `<transpose>` values (written → concert): (diatonic, chromatic,
/// octave-change).
pub fn transpose(interval: i64) -> (i64, i64, i64) {
    let (is_up, interval) = if interval < 0 { (true, -interval) } else { (false, interval) };
    let octave_change = interval / 7;
    let diatonic = interval % 7;
    let chromatic = if diatonic > 2 { diatonic * 2 - 1 } else { diatonic * 2 };
    if is_up {
        (diatonic, chromatic, octave_change)
    } else {
        (-diatonic, -chromatic, -octave_change)
    }
}

/// Strip Finale inline styling commands like `^fontTxt(...)`, `^size(...)`,
/// `^nfx(...)` from text.
pub fn remove_styling_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == '^' {
            // Look for ^word( ... )
            let mut j = i + 1;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == '_') {
                j += 1;
            }
            if j > i + 1 && j < bytes.len() && bytes[j] == '(' {
                if let Some(close) = bytes[j..].iter().position(|&c| c == ')') {
                    i = j + close + 1;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values in these tests were generated with the reference
    // Python implementation (musx2mxl.helper).

    #[test]
    fn keys_major_and_minor() {
        assert_eq!(mode_and_fifths(None, 0), ("major", 0));
        assert_eq!(mode_and_fifths(Some(0), 0), ("major", 0));
        assert_eq!(mode_and_fifths(Some(2), 0), ("major", 2)); // D major
        assert_eq!(mode_and_fifths(Some(255), 0), ("major", -1)); // F major
        assert_eq!(mode_and_fifths(Some(249), 0), ("major", -7)); // Cb major
        assert_eq!(mode_and_fifths(Some(256), 0), ("minor", 0)); // A minor
        assert_eq!(mode_and_fifths(Some(257), 0), ("minor", 1)); // E minor
        assert_eq!(mode_and_fifths(Some(511), 0), ("minor", -1)); // D minor
        // Bb instrument (adjust 2) in concert Eb major (-3) reads F major (-1)
        assert_eq!(mode_and_fifths(Some(253), 2), ("major", -1));
    }

    #[test]
    fn pitch_c_major() {
        // harmLev 0 in C major is middle C
        assert_eq!(step_alter_octave(0, 0, Some(0), 0, 0), ('C', 0, 4));
        assert_eq!(step_alter_octave(1, 0, Some(0), 0, 0), ('D', 0, 4));
        assert_eq!(step_alter_octave(6, 0, Some(0), 0, 0), ('B', 0, 4));
        assert_eq!(step_alter_octave(7, 0, Some(0), 0, 0), ('C', 0, 5));
        assert_eq!(step_alter_octave(-1, 0, Some(0), 0, 0), ('B', 0, 3));
        // chromatic alteration
        assert_eq!(step_alter_octave(3, 1, Some(0), 0, 0), ('F', 1, 4));
    }

    #[test]
    fn pitch_in_keys() {
        // D major (2 sharps): harmLev 0 is the tonic D; F and C carry sharps.
        assert_eq!(step_alter_octave(0, 0, Some(2), 0, 0), ('D', 0, 4));
        assert_eq!(step_alter_octave(2, 0, Some(2), 0, 0), ('F', 1, 4));
        // F major (1 flat): harmLev 3 lands on Bb.
        assert_eq!(step_alter_octave(3, 0, Some(255), 0, 0), ('B', -1, 4));
        // A minor: harmLev 0 is A below middle C.
        assert_eq!(step_alter_octave(0, 0, Some(256), 0, 0), ('A', 0, 3));
    }

    #[test]
    fn durations() {
        assert_eq!(type_and_dots(1024), (Some("quarter"), 0));
        assert_eq!(type_and_dots(1024 + 512), (Some("quarter"), 1));
        assert_eq!(type_and_dots(1024 + 512 + 256), (Some("quarter"), 2));
        assert_eq!(type_and_dots(1024 + 512 + 128), (Some("quarter"), 1));
        assert_eq!(type_and_dots(4096), (Some("whole"), 0));
        assert_eq!(type_and_dots(512), (Some("eighth"), 0));
        assert_eq!(type_and_dots(0), (None, 0));
    }

    #[test]
    fn transposition() {
        // From the reference: calculate_transpose(1) == (-1, -2, 0)
        assert_eq!(transpose(1), (-1, -2, 0));
        assert_eq!(transpose(-1), (1, 2, 0));
        assert_eq!(transpose(5), (-5, -9, 0));
        assert_eq!(transpose(0), (0, 0, 0));
    }

    #[test]
    fn styling_tags() {
        assert_eq!(
            remove_styling_tags("^fontMus(EngraverTextT,8191)^size(12)^nfx(0)Allegro"),
            "Allegro"
        );
        assert_eq!(remove_styling_tags("plain text"), "plain text");
    }
}
