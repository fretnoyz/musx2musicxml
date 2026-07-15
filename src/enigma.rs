//! Parse EnigmaXML (Finale's internal score XML) into an owned model.
//!
//! Element/attribute names and their meanings follow the reverse-engineered
//! mapping used by the musx2mxl project. All lookups are by local name so the
//! `http://www.makemusic.com/2012/finale` namespace (present or not) is
//! irrelevant.

use std::collections::HashMap;

use roxmltree::{Document, Node};

use crate::music::remove_styling_tags;
use crate::Error;

/// One staff (Finale `staffSpec`). Becomes a MusicXML part.
pub struct Staff {
    pub cmper: String,
    pub full_name: Option<String>,
    pub abbrv_name: Option<String>,
    /// Key-signature adjustment for transposing instruments.
    pub transp_key_adjust: i64,
    /// Diatonic transposition interval (concert → written).
    pub transp_interval: i64,
}

/// One measure column (Finale `measSpec`), shared by all staves.
pub struct Measure {
    pub cmper: String,
    pub beats: i64,
    pub divbeat: i64,
    pub key: Option<i64>,
    pub barline: String,
    pub for_rep_bar: bool,
    pub bac_rep_bar: bool,
    pub bar_ending: bool,
}

/// A staff/measure cell (Finale `gfhold`): optional clef change plus up to
/// four layers ("frames") of music.
#[derive(Default)]
pub struct GfHold {
    pub clef_id: Option<i64>,
    pub frames: [Option<String>; 4],
}

/// A frame is a linked chain of entries.
pub struct FrameSpec {
    pub start_entry: String,
    pub end_entry: String,
}

/// One note or rest event (Finale `entry`), a node in a linked list.
pub struct Entry {
    pub next: Option<String>,
    /// Duration bit-field in EDUs (1024 = quarter note).
    pub dura: i64,
    pub is_note: bool,
    pub grace: bool,
    pub tuplet_start: bool,
    pub notes: Vec<NoteHead>,
}

/// One notehead within an entry (an entry with several is a chord).
pub struct NoteHead {
    pub harm_lev: i64,
    pub harm_alt: i64,
    pub tie_start: bool,
    pub tie_end: bool,
}

/// Tuplet definition attached to the entry where the tuplet starts.
pub struct TupletDef {
    pub symbolic_num: i64,
    pub symbolic_dur: i64,
    pub ref_num: i64,
    pub ref_dur: i64,
}

/// Clef appearance from `options/clefOptions/clefDef`.
pub struct ClefDef {
    pub sign: &'static str,
    pub line: i64,
    pub octave_change: i64,
}

/// The parts of an EnigmaXML document this converter understands.
pub struct Score {
    pub staves: Vec<Staff>,
    pub measures: Vec<Measure>,
    pub gfholds: HashMap<(String, String), GfHold>,
    /// First clef seen per staff, used for measures with no gfhold.
    pub first_clef_by_staff: HashMap<String, i64>,
    pub frame_specs: HashMap<String, Vec<FrameSpec>>,
    pub entries: HashMap<String, Entry>,
    pub tuplet_defs: HashMap<String, Vec<TupletDef>>,
    pub clef_defs: HashMap<i64, ClefDef>,
    pub time_sig_abrv_common: bool,
    pub time_sig_abrv_cut: bool,
}

fn find_child<'a>(node: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    node.children().find(|c| c.is_element() && c.tag_name().name() == name)
}

fn child_text<'a>(node: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    find_child(node, name).and_then(|c| c.text())
}

fn child_i64(node: Node<'_, '_>, name: &str) -> Option<i64> {
    child_text(node, name).and_then(|t| t.trim().parse().ok())
}

fn has_child(node: Node<'_, '_>, name: &str) -> bool {
    find_child(node, name).is_some()
}

pub fn parse(enigma_xml: &str) -> Result<Score, Error> {
    let doc = Document::parse_with_options(
        enigma_xml,
        roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() },
    )
    .map_err(|e| format!("cannot parse EnigmaXML: {e}"))?;
    let finale = doc.root_element();
    if finale.tag_name().name() != "finale" {
        return Err(format!(
            "unexpected EnigmaXML root element <{}>",
            finale.tag_name().name()
        )
        .into());
    }

    let options = find_child(finale, "options");
    let others = find_child(finale, "others").ok_or("EnigmaXML has no <others> section")?;
    let details = find_child(finale, "details");
    let entries_el = find_child(finale, "entries");
    let texts = find_child(finale, "texts");

    // texts/blockText number → text
    let mut block_texts: HashMap<&str, &str> = HashMap::new();
    if let Some(texts) = texts {
        for bt in texts.children().filter(|c| c.tag_name().name() == "blockText") {
            if let (Some(number), Some(text)) = (bt.attribute("number"), bt.text()) {
                block_texts.insert(number, text);
            }
        }
    }
    // others/textBlock cmper → textID
    let mut text_blocks: HashMap<&str, &str> = HashMap::new();
    for tb in others.children().filter(|c| c.tag_name().name() == "textBlock") {
        if let (Some(cmper), Some(text_id)) = (tb.attribute("cmper"), child_text(tb, "textID")) {
            text_blocks.insert(cmper, text_id);
        }
    }
    let lookup_block_text = |text_block_cmper: &str| -> Option<String> {
        let text_id = text_blocks.get(text_block_cmper)?;
        let raw = block_texts.get(text_id)?;
        let cleaned = remove_styling_tags(raw);
        if cleaned.is_empty() { None } else { Some(cleaned) }
    };

    // Staves. Skip the special cmper 32767 and part-scoped or shared variants;
    // keep the first spec seen per cmper.
    let mut staves: Vec<Staff> = Vec::new();
    for spec in others.children().filter(|c| c.tag_name().name() == "staffSpec") {
        let Some(cmper) = spec.attribute("cmper") else { continue };
        if cmper == "32767" || spec.has_attribute("part") || spec.has_attribute("shared") {
            continue;
        }
        if staves.iter().any(|s| s.cmper == cmper) {
            continue;
        }
        let keysig = find_child(spec, "transposition").and_then(|t| find_child(t, "keysig"));
        staves.push(Staff {
            cmper: cmper.to_string(),
            full_name: child_text(spec, "fullName").and_then(&lookup_block_text),
            abbrv_name: child_text(spec, "abbrvName").and_then(&lookup_block_text),
            transp_key_adjust: keysig.and_then(|k| child_i64(k, "adjust")).unwrap_or(0),
            transp_interval: keysig.and_then(|k| child_i64(k, "interval")).unwrap_or(0),
        });
    }
    if staves.is_empty() {
        return Err("no staves (staffSpec) found in EnigmaXML".into());
    }

    // Measures, in document order.
    let mut measures: Vec<Measure> = Vec::new();
    for spec in others.children().filter(|c| c.tag_name().name() == "measSpec") {
        if spec.has_attribute("shared") || spec.has_attribute("part") {
            continue;
        }
        let Some(cmper) = spec.attribute("cmper") else { continue };
        measures.push(Measure {
            cmper: cmper.to_string(),
            beats: child_i64(spec, "beats").unwrap_or(4),
            divbeat: child_i64(spec, "divbeat").unwrap_or(1024),
            key: find_child(spec, "keySig").and_then(|k| child_i64(k, "key")),
            barline: child_text(spec, "barline").unwrap_or("normal").to_string(),
            for_rep_bar: has_child(spec, "forRepBar"),
            bac_rep_bar: has_child(spec, "bacRepBar"),
            bar_ending: has_child(spec, "barEnding"),
        });
    }
    if measures.is_empty() {
        return Err("no measures (measSpec) found in EnigmaXML".into());
    }

    // Frames.
    let mut frame_specs: HashMap<String, Vec<FrameSpec>> = HashMap::new();
    for spec in others.children().filter(|c| c.tag_name().name() == "frameSpec") {
        let Some(cmper) = spec.attribute("cmper") else { continue };
        if let (Some(start), Some(end)) = (child_text(spec, "startEntry"), child_text(spec, "endEntry")) {
            frame_specs.entry(cmper.to_string()).or_default().push(FrameSpec {
                start_entry: start.to_string(),
                end_entry: end.to_string(),
            });
        }
    }

    // Staff/measure cells and tuplet definitions.
    let mut gfholds: HashMap<(String, String), GfHold> = HashMap::new();
    let mut first_clef_by_staff: HashMap<String, i64> = HashMap::new();
    let mut tuplet_defs: HashMap<String, Vec<TupletDef>> = HashMap::new();
    if let Some(details) = details {
        for node in details.children().filter(|c| c.is_element()) {
            match node.tag_name().name() {
                "gfhold" => {
                    let (Some(c1), Some(c2)) = (node.attribute("cmper1"), node.attribute("cmper2"))
                    else {
                        continue;
                    };
                    let mut hold = GfHold {
                        clef_id: child_i64(node, "clefID"),
                        ..Default::default()
                    };
                    for (i, slot) in hold.frames.iter_mut().enumerate() {
                        *slot = child_text(node, &format!("frame{}", i + 1)).map(str::to_string);
                    }
                    if let Some(clef) = hold.clef_id {
                        first_clef_by_staff.entry(c1.to_string()).or_insert(clef);
                    }
                    gfholds.insert((c1.to_string(), c2.to_string()), hold);
                }
                "tupletDef" => {
                    let Some(entnum) = node.attribute("entnum") else { continue };
                    if !has_child(node, "symbolicNum") {
                        continue;
                    }
                    tuplet_defs.entry(entnum.to_string()).or_default().push(TupletDef {
                        symbolic_num: child_i64(node, "symbolicNum").unwrap_or(1),
                        symbolic_dur: child_i64(node, "symbolicDur").unwrap_or(1024),
                        ref_num: child_i64(node, "refNum").unwrap_or(1),
                        ref_dur: child_i64(node, "refDur").unwrap_or(1024),
                    });
                }
                _ => {}
            }
        }
    }

    // Entries.
    let mut entries: HashMap<String, Entry> = HashMap::new();
    if let Some(entries_el) = entries_el {
        for node in entries_el.children().filter(|c| c.tag_name().name() == "entry") {
            let Some(entnum) = node.attribute("entnum") else { continue };
            let notes = node
                .children()
                .filter(|c| c.tag_name().name() == "note")
                .map(|n| NoteHead {
                    harm_lev: child_i64(n, "harmLev").unwrap_or(0),
                    harm_alt: child_i64(n, "harmAlt").unwrap_or(0),
                    tie_start: has_child(n, "tieStart"),
                    tie_end: has_child(n, "tieEnd"),
                })
                .collect();
            entries.insert(
                entnum.to_string(),
                Entry {
                    next: node.attribute("next").map(str::to_string),
                    dura: child_i64(node, "dura").unwrap_or(0),
                    is_note: has_child(node, "isNote"),
                    grace: has_child(node, "graceNote"),
                    tuplet_start: has_child(node, "tupletStart"),
                    notes,
                },
            );
        }
    }

    // Clef definitions.
    let mut clef_defs: HashMap<i64, ClefDef> = HashMap::new();
    let clef_options = options.and_then(|o| find_child(o, "clefOptions"));
    if let Some(clef_options) = clef_options {
        for def in clef_options.children().filter(|c| c.tag_name().name() == "clefDef") {
            let Some(index) = def.attribute("index").and_then(|i| i.parse::<i64>().ok()) else {
                continue;
            };
            let clef_char = child_i64(def, "clefChar");
            let (sign, octave_change) = crate::music::clef_sign_from_char(clef_char);
            let y_disp = child_i64(def, "clefYDisp").unwrap_or(0);
            clef_defs.insert(
                index,
                ClefDef { sign, line: 5 + y_disp.div_euclid(2), octave_change },
            );
        }
    }

    let time_opts = options.and_then(|o| find_child(o, "timeSignatureOptions"));
    let time_sig_abrv_common = time_opts.is_some_and(|t| has_child(t, "timeSigDoAbrvCommon"));
    let time_sig_abrv_cut = time_opts.is_some_and(|t| has_child(t, "timeSigDoAbrvCut"));

    Ok(Score {
        staves,
        measures,
        gfholds,
        first_clef_by_staff,
        frame_specs,
        entries,
        tuplet_defs,
        clef_defs,
        time_sig_abrv_common,
        time_sig_abrv_cut,
    })
}

/// Title, subtitle, composer from `NotationMetadata.xml`.
#[derive(Default)]
pub struct Metadata {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub composer: Option<String>,
}

pub fn parse_metadata(metadata_xml: &str) -> Metadata {
    let Ok(doc) = Document::parse_with_options(
        metadata_xml,
        roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() },
    ) else {
        return Metadata::default();
    };
    let root = doc.root_element();
    let Some(file_info) = find_child(root, "fileInfo") else {
        return Metadata::default();
    };
    let clean = |name: &str| {
        child_text(file_info, name)
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
    };
    Metadata {
        title: clean("title"),
        subtitle: clean("subtitle"),
        composer: clean("composer"),
    }
}
