//! Translate a parsed EnigmaXML [`Score`] into MusicXML 4.0 (partwise).

use crate::enigma::{self, Entry, Measure, Score, Staff};
use crate::music;
use crate::xmlout::{render_document, El};
use crate::Error;

/// MusicXML divisions per quarter note. EnigmaXML durations are in EDUs
/// (1024 per quarter), so `duration = dura * DIVISIONS / 1024 = dura / 64`.
const DIVISIONS: i64 = 16;

fn edu_to_duration(dura: i64) -> i64 {
    (dura * DIVISIONS) / 1024
}

/// Convert EnigmaXML text (plus optional NotationMetadata.xml text) to a
/// MusicXML document string.
pub fn convert(enigma_xml: &str, metadata_xml: Option<&str>) -> Result<String, Error> {
    let score = enigma::parse(enigma_xml)?;
    let metadata = metadata_xml.map(enigma::parse_metadata).unwrap_or_default();

    let mut root = El::new("score-partwise").attr("version", "4.0");

    if let Some(title) = &metadata.title {
        root.push(El::new("work").child(El::leaf("work-title", title.clone())));
    }
    let mut identification = El::new("identification");
    if let Some(composer) = &metadata.composer {
        identification.push(El::leaf("creator", composer.clone()).attr("type", "composer"));
    }
    identification.push(El::new("encoding").child(El::leaf(
        "software",
        format!("musx2musicxml {}", env!("CARGO_PKG_VERSION")),
    )));
    root.push(identification);
    if let Some(subtitle) = &metadata.subtitle {
        root.push(
            El::new("credit")
                .attr("page", "1")
                .child(El::leaf("credit-type", "subtitle"))
                .child(El::leaf("credit-words", subtitle.clone())),
        );
    }

    // Part list: one part per staff.
    let mut part_list = El::new("part-list");
    for (i, staff) in score.staves.iter().enumerate() {
        let part_id = format!("P{}", i + 1);
        let name = staff.full_name.clone().unwrap_or_else(|| format!("Part {}", i + 1));
        let mut score_part = El::new("score-part").attr("id", part_id).child(El::leaf("part-name", name));
        if let Some(abbrv) = &staff.abbrv_name {
            score_part.push(El::leaf("part-abbreviation", abbrv.clone()));
        }
        part_list.push(score_part);
    }
    root.push(part_list);

    for (i, staff) in score.staves.iter().enumerate() {
        root.push(convert_part(&score, staff, &format!("P{}", i + 1)));
    }

    Ok(render_document(&root))
}

fn convert_part(score: &Score, staff: &Staff, part_id: &str) -> El {
    let mut part = El::new("part").attr("id", part_id.to_string());

    // Sentinel that always differs from the first measure's key.
    let mut current_key: Option<i64> = Some(i64::MIN);
    let mut current_time: Option<(i64, i64)> = None;
    let mut current_clef: Option<i64> = None;
    let mut ending_count = 0u32;
    let last_index = score.measures.len().saturating_sub(1);

    for (meas_idx, meas) in score.measures.iter().enumerate() {
        let mut measure = El::new("measure").attr("number", meas.cmper.clone());

        let barline_kind = if meas_idx == last_index { "final" } else { meas.barline.as_str() };

        // Attributes: divisions, key, time, clef — emitted when they change.
        let mut attributes = El::new("attributes");
        if meas_idx == 0 {
            attributes.push(El::leaf("divisions", DIVISIONS.to_string()));
        }
        let mut key_changed = false;
        if meas.key != current_key {
            let (mode, fifths) = music::mode_and_fifths(meas.key, staff.transp_key_adjust);
            attributes.push(
                El::new("key")
                    .child(El::leaf("fifths", fifths.to_string()))
                    .child(El::leaf("mode", mode)),
            );
            current_key = meas.key;
            key_changed = true;
        }
        if current_time != Some((meas.beats, meas.divbeat)) {
            if let Some(time) = time_signature(meas, score) {
                attributes.push(time);
            }
            current_time = Some((meas.beats, meas.divbeat));
        }

        // Music for this staff/measure cell.
        let hold = score.gfholds.get(&(staff.cmper.clone(), meas.cmper.clone()));
        let clef_id = match hold {
            Some(h) => h.clef_id.or(current_clef),
            None => current_clef.or_else(|| score.first_clef_by_staff.get(&staff.cmper).copied()),
        };
        if clef_id != current_clef {
            if let Some(id) = clef_id {
                attributes.push(clef_element(score, id));
            }
            current_clef = clef_id;
        }
        // Written transposition, restated whenever the key is restated.
        if key_changed && staff.transp_interval != 0 {
            let (diatonic, chromatic, octave_change) = music::transpose(staff.transp_interval);
            let mut transpose = El::new("transpose")
                .child(El::leaf("diatonic", diatonic.to_string()))
                .child(El::leaf("chromatic", chromatic.to_string()));
            if octave_change != 0 {
                transpose.push(El::leaf("octave-change", octave_change.to_string()));
            }
            attributes.push(transpose);
        }
        if attributes.has_children() {
            measure.push(attributes);
        }

        // Left barline: repeat start and/or volta ending start.
        if meas.for_rep_bar || meas.bar_ending {
            let mut left = El::new("barline").attr("location", "left");
            if meas.bar_ending {
                ending_count += 1;
                left.push(
                    El::new("ending")
                        .attr("number", ending_count.to_string())
                        .attr("type", "start")
                        .text(format!("{ending_count}.")),
                );
            }
            if meas.for_rep_bar {
                left.push(El::leaf("bar-style", "heavy-light"));
                left.push(El::new("repeat").attr("direction", "forward"));
            }
            measure.push(left);
        }

        match hold {
            Some(hold) => {
                let measure_duration = edu_to_duration(meas.beats * meas.divbeat);
                let mut wrote_frame = false;
                for (frame_idx, frame_cmper) in hold.frames.iter().enumerate() {
                    let Some(frame_cmper) = frame_cmper else { continue };
                    if wrote_frame {
                        measure.push(
                            El::new("backup")
                                .child(El::leaf("duration", measure_duration.to_string())),
                        );
                    }
                    let voice = frame_idx as i64 + 1;
                    if let Some(specs) = score.frame_specs.get(frame_cmper) {
                        for spec in specs {
                            write_frame_entries(
                                score,
                                staff,
                                meas,
                                &mut measure,
                                &spec.start_entry,
                                &spec.end_entry,
                                voice,
                            );
                        }
                    }
                    wrote_frame = true;
                }
                if !wrote_frame {
                    measure.push(whole_measure_rest(meas));
                }
            }
            None => measure.push(whole_measure_rest(meas)),
        }

        // Right barline.
        let mut right = El::new("barline").attr("location", "right");
        right.push(El::leaf(
            "bar-style",
            music::bar_style(barline_kind, meas.bac_rep_bar, meas.bar_ending),
        ));
        if meas.bar_ending {
            right.push(
                El::new("ending")
                    .attr("number", ending_count.to_string())
                    .attr("type", "stop")
                    .text(format!("{ending_count}.")),
            );
        }
        if meas.bac_rep_bar {
            right.push(
                El::new("repeat")
                    .attr("direction", "backward")
                    .attr("winged", "none"),
            );
        }
        measure.push(right);

        part.push(measure);
    }

    part
}

fn whole_measure_rest(meas: &Measure) -> El {
    El::new("note")
        .child(El::new("rest").attr("measure", "yes"))
        .child(El::leaf(
            "duration",
            edu_to_duration(meas.beats * meas.divbeat).to_string(),
        ))
        .child(El::leaf("voice", "1"))
}

fn time_signature(meas: &Measure, score: &Score) -> Option<El> {
    let mut time = El::new("time");
    if meas.divbeat % 1536 == 0 {
        // Compound meter: divbeat is a dotted value; express in eighths.
        time.push(El::leaf("beats", (meas.beats * 3 * meas.divbeat / 1536).to_string()));
        time.push(El::leaf("beat-type", "8"));
    } else if meas.divbeat > 0 && 4096 % meas.divbeat == 0 {
        time.push(El::leaf("beats", meas.beats.to_string()));
        time.push(El::leaf("beat-type", (4096 / meas.divbeat).to_string()));
        if meas.beats == 4 && meas.divbeat == 1024 && score.time_sig_abrv_common {
            time.push_attr("symbol", "common");
        }
        if meas.beats == 2 && meas.divbeat == 2048 && score.time_sig_abrv_cut {
            time.push_attr("symbol", "cut");
        }
    } else {
        eprintln!("warning: unsupported divbeat {} in measure {}", meas.divbeat, meas.cmper);
        return None;
    }
    Some(time)
}

fn clef_element(score: &Score, clef_id: i64) -> El {
    let (sign, line, octave_change) = match score.clef_defs.get(&clef_id) {
        Some(def) => (def.sign, def.line, def.octave_change),
        None => ("G", 2, 0),
    };
    let mut clef = El::new("clef")
        .child(El::leaf("sign", sign))
        .child(El::leaf("line", line.to_string()));
    if octave_change != 0 {
        clef.push(El::leaf("clef-octave-change", octave_change.to_string()));
    }
    clef
}

/// State of one open tuplet while walking an entry chain.
struct TupletState {
    number: i64,
    symbolic_num: i64,
    symbolic_dur: i64,
    ref_num: i64,
    count: f64,
}

/// Walk a frame's linked entry chain from start to end, appending notes.
#[allow(clippy::too_many_arguments)]
fn write_frame_entries(
    score: &Score,
    staff: &Staff,
    meas: &Measure,
    measure: &mut El,
    start_entnum: &str,
    end_entnum: &str,
    voice: i64,
) {
    let mut tuplets: Vec<TupletState> = Vec::new();
    let mut current = start_entnum.to_string();
    // Bounded loop guards against a corrupt `next` cycle.
    for _ in 0..100_000 {
        let Some(entry) = score.entries.get(&current) else { return };
        write_entry(score, staff, meas, measure, &current, entry, voice, &mut tuplets);
        if current == end_entnum {
            return;
        }
        match &entry.next {
            Some(next) if !next.is_empty() && next != "0" => current = next.clone(),
            _ => return,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn write_entry(
    score: &Score,
    staff: &Staff,
    meas: &Measure,
    measure: &mut El,
    entnum: &str,
    entry: &Entry,
    voice: i64,
    tuplets: &mut Vec<TupletState>,
) {
    let (type_name, dots) = music::type_and_dots(entry.dura);
    let duration = edu_to_duration(entry.dura);

    if entry.is_note && !entry.notes.is_empty() {
        for (idx, head) in entry.notes.iter().enumerate() {
            let mut note = El::new("note");
            if entry.grace {
                note.push(El::new("grace").attr("slash", "no"));
            }
            if idx > 0 {
                note.push(El::new("chord"));
            }
            let (step, alter, octave) = music::step_alter_octave(
                head.harm_lev,
                head.harm_alt,
                meas.key,
                staff.transp_key_adjust,
                staff.transp_interval,
            );
            let mut pitch = El::new("pitch").child(El::leaf("step", step.to_string()));
            if alter != 0 {
                pitch.push(El::leaf("alter", alter.to_string()));
            }
            pitch.push(El::leaf("octave", octave.to_string()));
            note.push(pitch);
            if !entry.grace {
                note.push(El::leaf("duration", duration.to_string()));
            }
            if head.tie_start {
                note.push(El::new("tie").attr("type", "start"));
            }
            if head.tie_end {
                note.push(El::new("tie").attr("type", "stop"));
            }
            note.push(El::leaf("voice", voice.to_string()));
            if let Some(type_name) = type_name {
                note.push(El::leaf("type", type_name));
                for _ in 0..dots {
                    note.push(El::new("dot"));
                }
            }

            let mut notations = El::new("notations");
            if head.tie_start {
                notations.push(El::new("tied").attr("type", "start"));
            }
            if head.tie_end {
                notations.push(El::new("tied").attr("type", "stop"));
            }
            if idx == 0 {
                apply_tuplets(score, entnum, entry, tuplets, &mut note, &mut notations);
            }
            if notations.has_children() {
                note.push(notations);
            }
            measure.push(note);
        }
    } else {
        // Rest.
        let mut note = El::new("note").child(El::new("rest"));
        note.push(El::leaf("duration", duration.to_string()));
        note.push(El::leaf("voice", voice.to_string()));
        if let Some(type_name) = type_name {
            note.push(El::leaf("type", type_name));
            for _ in 0..dots {
                note.push(El::new("dot"));
            }
        }
        let mut notations = El::new("notations");
        apply_tuplets(score, entnum, entry, tuplets, &mut note, &mut notations);
        if notations.has_children() {
            note.push(notations);
        }
        measure.push(note);
    }
}

/// Open new tuplets starting at this entry, account this entry's duration
/// against all open tuplets, emit `<time-modification>`, and close any
/// tuplet that has consumed its symbolic count.
fn apply_tuplets(
    score: &Score,
    entnum: &str,
    entry: &Entry,
    tuplets: &mut Vec<TupletState>,
    note: &mut El,
    notations: &mut El,
) {
    if entry.tuplet_start {
        if let Some(defs) = score.tuplet_defs.get(entnum) {
            let mut next_number = tuplets.iter().map(|t| t.number).max().unwrap_or(0);
            for def in defs {
                next_number += 1;
                let mut tuplet_el = El::new("tuplet")
                    .attr("number", next_number.to_string())
                    .attr("type", "start");
                if next_number > 1 {
                    let (actual_type, _) = music::type_and_dots(def.symbolic_dur);
                    let (normal_type, _) = music::type_and_dots(def.ref_dur);
                    tuplet_el = tuplet_el
                        .child(
                            El::new("tuplet-actual")
                                .child(El::leaf("tuplet-number", def.symbolic_num.to_string()))
                                .child(El::leaf("tuplet-type", actual_type.unwrap_or("quarter"))),
                        )
                        .child(
                            El::new("tuplet-normal")
                                .child(El::leaf("tuplet-number", def.ref_num.to_string()))
                                .child(El::leaf("tuplet-type", normal_type.unwrap_or("quarter"))),
                        );
                }
                notations.push(tuplet_el);
                tuplets.push(TupletState {
                    number: next_number,
                    symbolic_num: def.symbolic_num,
                    symbolic_dur: def.symbolic_dur,
                    ref_num: def.ref_num,
                    count: 0.0,
                });
            }
        }
    }

    if tuplets.is_empty() {
        return;
    }

    let is_nested = tuplets.len() > 1;

    // Account this entry's duration against every open tuplet, innermost last.
    let mut refactor = 1.0;
    for state in tuplets.iter_mut().rev() {
        state.count += refactor * entry.dura as f64 / state.symbolic_dur as f64;
        refactor *= state.ref_num as f64 / state.symbolic_num as f64;
    }

    let mut actual_notes: i64 = 1;
    let mut normal_notes: i64 = 1;
    for state in tuplets.iter() {
        actual_notes *= state.symbolic_num;
        normal_notes *= state.ref_num;
    }

    // Close tuplets that are complete.
    let mut i = 0;
    while i < tuplets.len() {
        if (tuplets[i].count - tuplets[i].symbolic_num as f64).abs() < 1e-6 {
            notations.push(
                El::new("tuplet")
                    .attr("number", tuplets[i].number.to_string())
                    .attr("type", "stop"),
            );
            tuplets.remove(i);
        } else {
            i += 1;
        }
    }

    let mut time_modification = El::new("time-modification")
        .child(El::leaf("actual-notes", actual_notes.to_string()))
        .child(El::leaf("normal-notes", normal_notes.to_string()));
    if is_nested && !tuplets.is_empty() {
        if let (Some(normal_type), _) = music::type_and_dots(tuplets[0].symbolic_dur) {
            time_modification.push(El::leaf("normal-type", normal_type));
        }
    }
    note.push(time_modification);
}
