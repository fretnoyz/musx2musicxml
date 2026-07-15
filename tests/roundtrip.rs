//! End-to-end test: build a synthetic .musx in memory (gzip + stream cipher
//! + zip, exactly as Finale packages it), convert it, and check the MusicXML.

use std::io::Write;

use musx2musicxml::{container, convert};

/// A minimal but structurally faithful EnigmaXML score:
/// one staff, two measures in C major, 4/4.
/// Measure 1: quarter C4, quarter D4, half E4 (tied into m2).
/// Measure 2: tied half E4, then a half rest.
const ENIGMA_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<finale xmlns="http://www.makemusic.com/2012/finale" version="27.3">
  <options>
    <clefOptions>
      <clefDef index="0">
        <clefChar>38</clefChar>
        <clefYDisp>-6</clefYDisp>
      </clefDef>
    </clefOptions>
    <timeSignatureOptions>
      <timeSigDoAbrvCommon/>
    </timeSignatureOptions>
  </options>
  <others>
    <textBlock cmper="1">
      <textID>1</textID>
      <textTag>block</textTag>
    </textBlock>
    <staffSpec cmper="1">
      <fullName>1</fullName>
      <instUuid>ab3fc62c-9de9-4018-adf7-58a9d4441a1a</instUuid>
      <defaultClef>0</defaultClef>
    </staffSpec>
    <measSpec cmper="1">
      <width>600</width>
      <keySig><key>0</key></keySig>
      <beats>4</beats>
      <divbeat>1024</divbeat>
      <barline>normal</barline>
      <leftBarline>default</leftBarline>
    </measSpec>
    <measSpec cmper="2">
      <width>600</width>
      <keySig><key>0</key></keySig>
      <beats>4</beats>
      <divbeat>1024</divbeat>
      <barline>final</barline>
      <leftBarline>default</leftBarline>
    </measSpec>
    <frameSpec cmper="1">
      <startEntry>1</startEntry>
      <endEntry>3</endEntry>
    </frameSpec>
    <frameSpec cmper="2">
      <startEntry>4</startEntry>
      <endEntry>5</endEntry>
    </frameSpec>
  </others>
  <details>
    <gfhold cmper1="1" cmper2="1">
      <clefID>0</clefID>
      <frame1>1</frame1>
    </gfhold>
    <gfhold cmper1="1" cmper2="2">
      <clefID>0</clefID>
      <frame1>2</frame1>
    </gfhold>
  </details>
  <entries>
    <entry entnum="1" prev="0" next="2">
      <dura>1024</dura>
      <numNotes>1</numNotes>
      <isValid/>
      <isNote/>
      <note id="1"><harmLev>0</harmLev><harmAlt>0</harmAlt><isValid/></note>
    </entry>
    <entry entnum="2" prev="1" next="3">
      <dura>1024</dura>
      <numNotes>1</numNotes>
      <isValid/>
      <isNote/>
      <note id="1"><harmLev>1</harmLev><harmAlt>0</harmAlt><isValid/></note>
    </entry>
    <entry entnum="3" prev="2" next="4">
      <dura>2048</dura>
      <numNotes>1</numNotes>
      <isValid/>
      <isNote/>
      <note id="1"><harmLev>2</harmLev><harmAlt>0</harmAlt><isValid/><tieStart/></note>
    </entry>
    <entry entnum="4" prev="3" next="5">
      <dura>2048</dura>
      <numNotes>1</numNotes>
      <isValid/>
      <isNote/>
      <note id="1"><harmLev>2</harmLev><harmAlt>0</harmAlt><isValid/><tieEnd/></note>
    </entry>
    <entry entnum="5" prev="4" next="0">
      <dura>2048</dura>
      <numNotes>0</numNotes>
      <isValid/>
    </entry>
  </entries>
  <texts>
    <blockText number="1">^fontTxt(Times,4096)Voice</blockText>
  </texts>
</finale>
"#;

const METADATA_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<metadata xmlns="http://www.makemusic.com/2012/NotationMetadata" version="27.3">
  <fileInfo>
    <title>Test Song</title>
    <composer>A. Tester</composer>
  </fileInfo>
</metadata>
"#;

fn build_musx() -> Vec<u8> {
    // gzip the EnigmaXML
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(ENIGMA_XML.as_bytes()).unwrap();
    let mut score_dat = encoder.finish().unwrap();
    // encrypt (the cipher is its own inverse)
    container::crypt(&mut score_dat);
    // zip it up like Finale does
    let mut zip_buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut zip_buf);
        let opts: zip::write::SimpleFileOptions = Default::default();
        zip.start_file("score.dat", opts).unwrap();
        zip.write_all(&score_dat).unwrap();
        zip.start_file("NotationMetadata.xml", opts).unwrap();
        zip.write_all(METADATA_XML.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    zip_buf.into_inner()
}

#[test]
fn converts_synthetic_musx_end_to_end() {
    let dir = std::env::temp_dir().join(format!("musx2musicxml-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("test.musx");
    let output = dir.join("test.musicxml");
    std::fs::write(&input, build_musx()).unwrap();

    musx2musicxml::convert_musx_file(&input, &output, false).unwrap();
    let xml = std::fs::read_to_string(&output).unwrap();
    std::fs::remove_dir_all(&dir).ok();

    // Document shell
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xml.contains("<!DOCTYPE score-partwise"));
    assert!(xml.contains("<score-partwise version=\"4.0\">"));

    // Metadata
    assert!(xml.contains("<work-title>Test Song</work-title>"));
    assert!(xml.contains("<creator type=\"composer\">A. Tester</creator>"));

    // Part list: styling tags stripped from the staff name
    assert!(xml.contains("<part-name>Voice</part-name>"));

    // Attributes: divisions 16, C major, common time, treble clef
    assert!(xml.contains("<divisions>16</divisions>"));
    assert!(xml.contains("<fifths>0</fifths>"));
    assert!(xml.contains("<mode>major</mode>"));
    assert!(xml.contains("<time symbol=\"common\">"));
    assert!(xml.contains("<beats>4</beats>"));
    assert!(xml.contains("<beat-type>4</beat-type>"));
    assert!(xml.contains("<sign>G</sign>"));
    assert!(xml.contains("<line>2</line>"));

    // Notes: C4 quarter, D4 quarter, E4 half tied to E4 half, half rest
    assert!(xml.contains("<step>C</step>"));
    assert!(xml.contains("<step>D</step>"));
    assert!(xml.contains("<step>E</step>"));
    assert!(xml.contains("<octave>4</octave>"));
    assert!(xml.contains("<duration>16</duration>")); // quarter at 16 div
    assert!(xml.contains("<duration>32</duration>")); // half at 16 div
    assert!(xml.contains("<tie type=\"start\"/>"));
    assert!(xml.contains("<tie type=\"stop\"/>"));
    assert!(xml.contains("<rest/>"));

    // Barlines: final barline on the last measure
    assert!(xml.contains("<bar-style>light-heavy</bar-style>"));

    // Both measures present
    assert!(xml.contains("<measure number=\"1\">"));
    assert!(xml.contains("<measure number=\"2\">"));
}

#[test]
fn convert_reports_helpful_error_for_non_musx() {
    let dir = std::env::temp_dir().join(format!("musx2musicxml-test-bad-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("bad.musx");
    let output = dir.join("bad.musicxml");
    std::fs::write(&input, b"this is not a zip file").unwrap();

    let err = musx2musicxml::convert_musx_file(&input, &output, false).unwrap_err();
    std::fs::remove_dir_all(&dir).ok();
    assert!(err.to_string().contains("Finale .musx"));
}

#[test]
fn direct_convert_of_enigmaxml() {
    // Exercise the converter without the container for tighter checks.
    let xml = convert::convert(ENIGMA_XML, Some(METADATA_XML)).unwrap();

    // The tied half note appears with both tie element and tied notation.
    assert!(xml.contains("<tied type=\"start\"/>"));
    assert!(xml.contains("<tied type=\"stop\"/>"));

    // Durations inside measure 1 sum to a full 4/4 bar: 16 + 16 + 32 = 64.
    let m1 = xml
        .split("<measure number=\"1\">")
        .nth(1)
        .unwrap()
        .split("</measure>")
        .next()
        .unwrap();
    let total: i64 = m1
        .match_indices("<duration>")
        .map(|(i, _)| {
            let rest = &m1[i + "<duration>".len()..];
            rest.split('<').next().unwrap().parse::<i64>().unwrap()
        })
        .sum();
    assert_eq!(total, 64);
}

#[test]
fn complex_fixture_matches_reference_behavior() {
    // Two staves, tuplets, a chord, two voices, key/time changes, repeats,
    // and a transposing instrument. Expected values were verified against
    // the reference Python converter (musx2mxl) on the same input.
    let enigma = include_str!("fixtures/complex.enigmaxml");
    let xml = convert::convert(enigma, None).unwrap();

    // Transposing staff: D major (2 sharps) + adjust 2 = 4 sharps written.
    assert!(xml.contains("<fifths>4</fifths>"));
    // Untransposed staff keeps 2 sharps; measure 2 goes to F major (-1) / written 1.
    assert!(xml.contains("<fifths>2</fifths>"));
    assert!(xml.contains("<fifths>1</fifths>"));
    assert!(xml.contains("<fifths>-1</fifths>"));
    // Written transposition element.
    assert!(xml.contains("<diatonic>-1</diatonic>"));
    assert!(xml.contains("<chromatic>-2</chromatic>"));

    // Time signatures: 3/4 then compound 6/8.
    assert!(xml.contains("<beats>3</beats>"));
    assert!(xml.contains("<beats>6</beats>"));
    assert!(xml.contains("<beat-type>8</beat-type>"));

    // Bass clef from clefChar 63 with clefYDisp -2 → F line 4.
    assert!(xml.contains("<sign>F</sign>"));
    assert!(xml.contains("<line>4</line>"));

    // Triplet: start/stop notations and 3:2 time modification.
    assert!(xml.contains("<tuplet number=\"1\" type=\"start\"/>"));
    assert!(xml.contains("<tuplet number=\"1\" type=\"stop\"/>"));
    assert!(xml.contains("<actual-notes>3</actual-notes>"));
    assert!(xml.contains("<normal-notes>2</normal-notes>"));

    // Chord second note.
    assert!(xml.contains("<chord/>"));

    // Second voice enters after a full-measure backup (6/8 = 48 divisions).
    assert!(xml.contains("<backup>"));
    assert!(xml.contains("<duration>48</duration>"));
    assert!(xml.contains("<voice>2</voice>"));

    // Repeat barlines.
    assert!(xml.contains("<repeat direction=\"forward\"/>"));
    assert!(xml.contains("<repeat direction=\"backward\" winged=\"none\"/>"));
}
