//! Print pitch/key/duration conversions over a parameter sweep, for
//! cross-checking against the reference Python implementation.

use musx2musicxml::music;

fn main() {
    // Pitch sweep: harm_lev, harm_alt, key, adjust, interval
    for key in [None, Some(0), Some(2), Some(5), Some(255), Some(252), Some(256), Some(259), Some(509)] {
        for harm_lev in -15..=15i64 {
            for harm_alt in [-1i64, 0, 1] {
                for (adjust, interval) in [(0i64, 0i64), (2, 1), (-1, -4), (1, 8)] {
                    let (step, alter, octave) =
                        music::step_alter_octave(harm_lev, harm_alt, key, adjust, interval);
                    println!(
                        "P {} {} {} {} {} -> {} {} {}",
                        harm_lev,
                        harm_alt,
                        key.map_or("N".to_string(), |k| k.to_string()),
                        adjust,
                        interval,
                        step,
                        alter,
                        octave
                    );
                }
            }
        }
    }
    // Key sweep
    for key in (0..=7).chain(120..=135).chain(249..=263).chain(380..=390).chain(505..=511) {
        for adjust in [-2i64, 0, 2] {
            let (mode, fifths) = music::mode_and_fifths(Some(key), adjust);
            println!("K {key} {adjust} -> {mode} {fifths}");
        }
    }
    // Duration sweep
    for dura in (1..4096).step_by(7).chain([1024, 1536, 1792, 2048, 3072, 4096, 6144]) {
        let (t, dots) = music::type_and_dots(dura);
        println!("D {dura} -> {} {dots}", t.unwrap_or("None"));
    }
    // Transpose sweep
    for interval in -15..=15i64 {
        let (d, c, o) = music::transpose(interval);
        println!("T {interval} -> {d} {c} {o}");
    }
}
