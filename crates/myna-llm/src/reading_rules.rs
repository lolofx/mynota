//! Reading rules shared by every summary prompt (speakers, uncertain proper
//! names, the user's notes). The built-in templates carry this paragraph
//! verbatim; a combined report states it once instead of once per section
//! (see `READING_RULES` use in the app's `combined_report`).
//! The only braces are label placeholders (`{label_*}`), filled at render time.

/// One paragraph, no placeholder. Keep it identical in the built-in
/// templates (a test checks it).
pub const READING_RULES: &str = "Reading rules. Speakers: the transcript names its speakers (for example \"Ana: ...\"), or marks them 'Me:' (the user) and 'Others:' (remote participants); unprefixed lines are unattributed. Attribute each statement to the person named, never to someone else. Proper names: the transcription often misspells names of people, companies and products; do not correct an uncertain one, keep it as heard and add {label_to_verify} right after it. User's notes: if the text holds a section of the user's notes, use it to correct names and terms; if the notes contradict the transcript, the transcript prevails and you point out the discrepancy. Fixed labels: the labels of the output formats (such as {label_to_verify}) are given in their final language; write them exactly as given, whatever the response language.";
