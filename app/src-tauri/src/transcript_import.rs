//! Parsers for transcripts exported by other tools (P7): WebVTT (Teams) and
//! plain text (copied from the Teams Transcript pane, or `[hh:mm:ss] Name: text`
//! lines). Pure: text in, cues out. Timestamps are relative to the start of
//! the source transcript, not of the mynota recording.

/// One spoken passage of an imported transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub start_sec: u32,
    pub speaker: Option<String>,
    pub text: String,
}

/// Why a text could not be read as a transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    Empty,
    /// Nothing in the text looks like a known transcript format.
    Unrecognized,
}

/// Reads `text` in the format it appears to be in (WebVTT when it starts with
/// `WEBVTT`, else tolerant plain text).
pub fn parse(text: &str) -> Result<Vec<Cue>, ImportError> {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Err(ImportError::Empty);
    }
    let cues = if text.trim_start().starts_with("WEBVTT") {
        parse_vtt(text)
    } else {
        parse_txt(text)
    };
    if cues.is_empty() {
        Err(ImportError::Unrecognized)
    } else {
        Ok(cues)
    }
}

/// `hh:mm:ss`, `mm:ss` or `h:mm:ss` (a fraction is dropped) as seconds.
fn clock_seconds(raw: &str) -> Option<u32> {
    let raw = raw.trim().replace(',', ".");
    let raw = raw.split('.').next()?;
    let parts: Vec<&str> = raw.split(':').collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|p| p.is_empty() || p.len() > 3) {
        return None;
    }
    let mut total = 0u32;
    for part in &parts {
        total = total * 60 + part.parse::<u32>().ok()?;
    }
    Some(total)
}

/// Decodes the HTML entities a transcript export may carry: numeric
/// (`&#233;`, `&#xE9;`) and the usual named ones (`&amp;`, `&quot;`...). An
/// unknown or malformed entity is left as written. One pass: `&amp;#233;`
/// becomes `&#233;`, not `é`.
pub fn decode_entities(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let decoded = tail
            .find(';')
            .filter(|end| *end <= 10)
            .and_then(|end| entity(&tail[1..end]).map(|c| (c, end + 1)));
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &tail[len..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    if let Some(num) = name.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse::<u32>().ok()?,
        };
        return char::from_u32(code).filter(|c| *c != '\0');
    }
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => None,
    }
}

/// Whether `name` is a placeholder for a speaker the export could not name
/// (`@1`, `@12`): it is kept in the transcript but never listed as a person.
pub fn is_unresolved_speaker(name: &str) -> bool {
    name.trim()
        .strip_prefix('@')
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// Removes WebVTT inline tags (`<v Name>`, `</v>`, `<c.x>`, `<00:00:01.000>`)
/// and decodes the entities (A4).
fn strip_tags(raw: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in raw.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode_entities(&out)
}

/// Speaker named by a `<v Name>` voice tag at the start of a cue line.
fn voice_of(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix("<v")?;
    // `<v.loud Name>`: classes come before the space.
    let end = rest.find('>')?;
    let (head, _) = rest.split_at(end);
    let name = head.split_once(' ').map_or("", |(_, n)| n).trim();
    (!name.is_empty()).then(|| strip_tags(name))
}

/// WebVTT. Cue identifiers, `NOTE`, `STYLE` and `REGION` blocks are skipped;
/// consecutive cues of one speaker are merged into one passage.
pub fn parse_vtt(text: &str) -> Vec<Cue> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut cues: Vec<Cue> = Vec::new();
    for block in text.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        let Some(at) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        if lines[..at]
            .iter()
            .any(|l| l.starts_with("NOTE") || l.starts_with("STYLE") || l.starts_with("REGION"))
        {
            continue;
        }
        let Some(start) = lines[at].split("-->").next().and_then(clock_seconds) else {
            continue;
        };
        let mut speaker = None;
        let mut parts: Vec<String> = Vec::new();
        for line in &lines[at + 1..] {
            if speaker.is_none() {
                speaker = voice_of(line);
            }
            let clean = strip_tags(line);
            let clean = clean.trim();
            if !clean.is_empty() {
                parts.push(clean.to_string());
            }
        }
        if parts.is_empty() {
            continue;
        }
        push_merged(&mut cues, start, speaker, &parts.join(" "));
    }
    cues
}

/// Appends a passage, joining it to the previous one of the same speaker.
fn push_merged(cues: &mut Vec<Cue>, start: u32, speaker: Option<String>, text: &str) {
    if let Some(last) = cues.last_mut() {
        if last.speaker == speaker && speaker.is_some() {
            last.text.push(' ');
            last.text.push_str(text);
            return;
        }
    }
    cues.push(Cue {
        start_sec: start,
        speaker,
        text: text.to_string(),
    });
}

/// `[hh:mm:ss] Name: text` or `[hh:mm:ss] text`.
fn bracket_line(line: &str) -> Option<Cue> {
    let rest = line.trim().strip_prefix('[')?;
    let (clock, rest) = rest.split_once(']')?;
    let start_sec = clock_seconds(clock)?;
    let rest = rest.trim();
    let (speaker, text) = match rest.split_once(": ") {
        Some((name, text)) if is_name(name) => (Some(name.trim().to_string()), text.trim()),
        _ => (None, rest),
    };
    Some(Cue {
        start_sec,
        speaker,
        text: text.to_string(),
    })
}

/// A plausible display name: short, no sentence punctuation.
fn is_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && name.chars().count() <= 60 && !name.contains(['.', '!', '?', '[', ']'])
}

/// `Name  0:03` (Teams pane copy): a name, then a clock, alone on the line.
fn header_line(line: &str) -> Option<(String, u32)> {
    let line = line.trim();
    let (name, clock) = line.rsplit_once(char::is_whitespace)?;
    let start = clock_seconds(clock)?;
    let name = name.trim();
    is_name(name).then(|| (name.to_string(), start))
}

/// Tolerant plain text. Two shapes, mixed freely: `[hh:mm:ss] Name: text`
/// lines, and Teams pane copies (a `Name  0:03` line, then the text lines up
/// to the next header or blank line). Lines before any header are ignored.
pub fn parse_txt(text: &str) -> Vec<Cue> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut cues: Vec<Cue> = Vec::new();
    let mut open: Option<Cue> = None;
    let flush = |open: &mut Option<Cue>, cues: &mut Vec<Cue>| {
        if let Some(cue) = open.take() {
            if !cue.text.trim().is_empty() {
                push_merged(cues, cue.start_sec, cue.speaker, cue.text.trim());
            }
        }
    };
    for line in text.lines() {
        if let Some(cue) = bracket_line(line) {
            flush(&mut open, &mut cues);
            open = Some(cue);
        } else if let Some((name, start)) = header_line(line) {
            flush(&mut open, &mut cues);
            open = Some(Cue {
                start_sec: start,
                speaker: Some(name),
                text: String::new(),
            });
        } else if line.trim().is_empty() {
            flush(&mut open, &mut cues);
        } else if let Some(cue) = open.as_mut() {
            if !cue.text.is_empty() {
                cue.text.push(' ');
            }
            cue.text.push_str(line.trim());
        }
    }
    flush(&mut open, &mut cues);
    for cue in &mut cues {
        cue.text = decode_entities(&cue.text);
        cue.speaker = cue.speaker.as_deref().map(decode_entities);
    }
    cues
}

/// Name a source from a file name: `Réunion équipe.vtt` -> `reunion-equipe`
/// is too lossy, so only the characters a block id cannot carry are replaced.
/// Empty or unusable: `import`.
pub fn source_id(label: &str) -> String {
    let mut out = String::new();
    for c in label.trim().chars() {
        if c.is_alphanumeric() || c == '-' || c == '_' {
            out.extend(c.to_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() || out == "audio" {
        "import".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(start: u32, who: Option<&str>, text: &str) -> Cue {
        Cue {
            start_sec: start,
            speaker: who.map(str::to_string),
            text: text.to_string(),
        }
    }

    const VTT: &str = "WEBVTT\n\n1f3a2b/1-0\n00:00:03.000 --> 00:00:06.500\n<v Alice Martin>Bonjour à tous.</v>\n\n1f3a2b/2-0\n00:00:06.600 --> 00:00:09.000\n<v Alice Martin>On commence.</v>\n\n1f3a2b/3-0\n00:00:10.000 --> 00:00:12.000\n<v Bob>Oui &amp; merci.</v>\n";

    #[test]
    fn vtt_reads_speakers_ignores_ids_and_merges_same_speaker() {
        assert_eq!(
            parse(VTT).unwrap(),
            vec![
                cue(3, Some("Alice Martin"), "Bonjour à tous. On commence."),
                cue(10, Some("Bob"), "Oui & merci."),
            ]
        );
    }

    #[test]
    fn entities_are_decoded_once_numeric_and_named() {
        assert_eq!(
            decode_entities("Th&#233;o &amp; L&#xE9;a &quot;ok&quot;"),
            "Théo & Léa \"ok\""
        );
        assert_eq!(decode_entities("&amp;#233;"), "&#233;");
        assert_eq!(
            decode_entities("AT&T, 5 & 6, &inconnu; &#99999999;"),
            "AT&T, 5 & 6, &inconnu; &#99999999;"
        );
    }

    #[test]
    fn vtt_and_text_imports_decode_names_and_text() {
        let vtt = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n<v Andr&#233; P&#233;tillant>Caf&#233; &#233;co</v>\n";
        assert_eq!(
            parse(vtt).unwrap(),
            vec![cue(1, Some("André Pétillant"), "Café éco")]
        );
        let txt = "[00:00:05] Z&#233;lie: &#171; ok &#187;";
        assert_eq!(parse(txt).unwrap(), vec![cue(5, Some("Zélie"), "« ok »")]);
    }

    #[test]
    fn an_escaped_entity_is_decoded_once_in_vtt_and_text() {
        let vtt = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n<v A&amp;#233;>Tapez &amp;#233; &amp; &#233;</v>\n";
        assert_eq!(
            parse(vtt).unwrap(),
            vec![cue(1, Some("A&#233;"), "Tapez &#233; & é")]
        );
        let txt = "[00:00:05] Z: &amp;#233; &#233;";
        assert_eq!(parse(txt).unwrap(), vec![cue(5, Some("Z"), "&#233; é")]);
    }

    #[test]
    fn unresolved_speaker_placeholders_are_recognised() {
        assert!(is_unresolved_speaker("@1"));
        assert!(is_unresolved_speaker(" @12 "));
        assert!(!is_unresolved_speaker("@"));
        assert!(!is_unresolved_speaker("@alice"));
        assert!(!is_unresolved_speaker("Alice"));
    }

    #[test]
    fn vtt_tolerates_crlf_bom_notes_and_cues_without_voice() {
        let raw = "\u{feff}WEBVTT\r\n\r\nNOTE un commentaire\r\n\r\n00:01:00.000 --> 00:01:02.000\r\nsans voix\r\n";
        assert_eq!(parse(raw).unwrap(), vec![cue(60, None, "sans voix")]);
    }

    #[test]
    fn vtt_two_line_cue_and_hour_clock() {
        let raw = "WEBVTT\n\n01:02:03.000 --> 01:02:05.000\n<v Bob>ligne un\nligne deux</v>\n";
        assert_eq!(
            parse(raw).unwrap(),
            vec![cue(3723, Some("Bob"), "ligne un ligne deux")]
        );
    }

    #[test]
    fn txt_teams_pane_copy() {
        let raw = "Alice Martin  0:03\nBonjour à tous.\n\nBob  0:10\nOui.\nMerci.\n\nAlice Martin  1:02:05\nFin.\n";
        assert_eq!(
            parse(raw).unwrap(),
            vec![
                cue(3, Some("Alice Martin"), "Bonjour à tous."),
                cue(10, Some("Bob"), "Oui. Merci."),
                cue(3725, Some("Alice Martin"), "Fin."),
            ]
        );
    }

    #[test]
    fn txt_pane_copy_with_hh_mm_ss_and_no_blank_lines() {
        let raw = "Alice  00:00:03\nBonjour\nBob  00:00:10\nSalut\n";
        assert_eq!(
            parse(raw).unwrap(),
            vec![
                cue(3, Some("Alice"), "Bonjour"),
                cue(10, Some("Bob"), "Salut")
            ]
        );
    }

    #[test]
    fn txt_bracket_lines() {
        let raw = "[00:00:03] Alice: Bonjour: tout le monde\n[00:00:10] Bob: Oui\n[00:00:12] une ligne sans nom\n";
        assert_eq!(
            parse(raw).unwrap(),
            vec![
                cue(3, Some("Alice"), "Bonjour: tout le monde"),
                cue(10, Some("Bob"), "Oui"),
                cue(12, None, "une ligne sans nom"),
            ]
        );
    }

    #[test]
    fn a_sentence_with_a_colon_is_not_a_name() {
        let raw = "[00:00:03] Il a dit voilà. Oui: bien\n";
        assert_eq!(parse(raw).unwrap()[0].speaker, None);
    }

    #[test]
    fn unrecognized_and_empty() {
        assert_eq!(parse("  \n"), Err(ImportError::Empty));
        assert_eq!(
            parse("juste du texte\nsans horodatage"),
            Err(ImportError::Unrecognized)
        );
        assert_eq!(parse("WEBVTT\n\n"), Err(ImportError::Unrecognized));
    }

    #[test]
    fn a_bad_clock_is_not_a_header() {
        assert_eq!(parse("Alice  99:xx\ntexte"), Err(ImportError::Unrecognized));
    }

    #[test]
    fn source_ids() {
        assert_eq!(source_id("Teams"), "teams");
        assert_eq!(source_id("Réunion équipe 12"), "réunion-équipe-12");
        assert_eq!(source_id("  "), "import");
        assert_eq!(source_id("audio"), "import");
        assert_eq!(source_id("a/b:c"), "a-b-c");
    }
}
