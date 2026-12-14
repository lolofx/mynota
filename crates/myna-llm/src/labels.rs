//! Language of the fixed labels of the summary prompts (`Acté` / `Settled`,
//! `Qui :` / `Owner:`...). Everything technical in a prompt stays English;
//! only these labels, which end up in the user's reports, follow the user's
//! choice (French by default). It is independent of the output language
//! (`{language}`): the labels keep their exact spelling whatever it is.

use serde::{Deserialize, Serialize};

/// Language of the fixed labels. French unless the user picked English.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LabelLanguage {
    #[default]
    Fr,
    En,
}

/// `(placeholder, French, English)`. Labels with a colon carry it, so the
/// French space before `:` stays in the label.
const LABELS: [(&str, &str, &str); 7] = [
    ("{label_settled}", "Acté", "Settled"),
    ("{label_pending}", "En attente", "Pending"),
    ("{label_reason}", "Raison :", "Reason:"),
    ("{label_confirm_by}", "À confirmer par :", "To confirm by:"),
    ("{label_owner}", "Qui :", "Owner:"),
    ("{label_due}", "Échéance :", "Due:"),
    ("{label_to_verify}", "(à vérifier)", "(to verify)"),
];

/// The label placeholders, for [`crate::PLACEHOLDERS`]-style checks.
pub const LABEL_PLACEHOLDERS: [&str; 7] = [
    LABELS[0].0,
    LABELS[1].0,
    LABELS[2].0,
    LABELS[3].0,
    LABELS[4].0,
    LABELS[5].0,
    LABELS[6].0,
];

impl LabelLanguage {
    /// `"fr"` or `"en"`.
    pub fn code(self) -> &'static str {
        match self {
            Self::Fr => "fr",
            Self::En => "en",
        }
    }

    /// Anything but `"en"` (any case, spaces allowed) is French, the default.
    pub fn from_code(code: Option<&str>) -> Self {
        match code.map(|c| c.trim().to_ascii_lowercase()).as_deref() {
            Some("en") => Self::En,
            _ => Self::Fr,
        }
    }

    /// `text` with every label placeholder replaced by its label.
    pub fn apply(self, text: &str) -> String {
        LABELS
            .iter()
            .fold(text.to_string(), |acc, (token, fr, en)| {
                acc.replace(token, if self == Self::En { en } else { fr })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn french_is_the_default_and_only_en_switches() {
        assert_eq!(LabelLanguage::default(), LabelLanguage::Fr);
        assert_eq!(LabelLanguage::from_code(None), LabelLanguage::Fr);
        assert_eq!(LabelLanguage::from_code(Some("de")), LabelLanguage::Fr);
        assert_eq!(LabelLanguage::from_code(Some(" EN ")), LabelLanguage::En);
        assert_eq!(LabelLanguage::En.code(), "en");
        assert_eq!(LabelLanguage::Fr.code(), "fr");
    }

    #[test]
    fn every_placeholder_is_replaced_in_both_languages() {
        let text = LABEL_PLACEHOLDERS.join(" | ");

        for lang in [LabelLanguage::Fr, LabelLanguage::En] {
            let out = lang.apply(&text);
            assert!(!out.contains("{label_"), "{out}");
        }
        assert_eq!(
            LabelLanguage::Fr.apply("{label_owner} x {label_due} y"),
            "Qui : x Échéance : y"
        );
        assert_eq!(
            LabelLanguage::En.apply("{label_owner} x {label_due} y"),
            "Owner: x Due: y"
        );
    }

    #[test]
    fn the_serialized_form_is_the_lowercase_code() {
        assert_eq!(serde_json::to_string(&LabelLanguage::En).unwrap(), "\"en\"");
        let back: LabelLanguage = serde_json::from_str("\"fr\"").unwrap();
        assert_eq!(back, LabelLanguage::Fr);
    }
}
