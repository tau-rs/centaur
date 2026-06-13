//! Domain types for the triage pipeline.

/// One input row: a support ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub text: String,
}

/// The routing label produced by the LLM leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Label {
    Urgent,
    Normal,
}

impl Label {
    /// Parse a label from raw agent output. Trims, lowercases, exact-matches.
    /// Returns an error string (echoing the input) on anything unrecognized.
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "urgent" => Ok(Label::Urgent),
            "normal" => Ok(Label::Normal),
            _ => Err(format!("unrecognized label: {raw:?}")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Label::Urgent => "urgent",
            Label::Normal => "normal",
        }
    }
}

/// A row paired with its routing label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassifiedRow {
    pub row: Row,
    pub label: Label,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_canonical_labels() {
        assert_eq!(Label::parse("urgent").unwrap(), Label::Urgent);
        assert_eq!(Label::parse("normal").unwrap(), Label::Normal);
    }

    #[test]
    fn parse_is_case_and_whitespace_insensitive() {
        assert_eq!(Label::parse("  URGENT\n").unwrap(), Label::Urgent);
        assert_eq!(Label::parse("Normal ").unwrap(), Label::Normal);
    }

    #[test]
    fn parse_rejects_unknown_label() {
        let err = Label::parse("maybe").unwrap_err();
        assert!(err.contains("maybe"), "error should echo the bad input: {err}");
    }

    #[test]
    fn label_as_str_roundtrips() {
        assert_eq!(Label::Urgent.as_str(), "urgent");
        assert_eq!(Label::Normal.as_str(), "normal");
    }
}
