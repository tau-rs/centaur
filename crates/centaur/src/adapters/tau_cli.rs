//! The tau touchpoint: classify a row by shelling out to `tau run`.

use centaur_core::{Label, LlmRunner, PipelineError, Row};
use std::path::PathBuf;
use std::process::Command;

/// Render a row into the agent's per-invocation prompt (gap-fix #1: template
/// the item into the prompt; tau has no structured --input yet).
fn render_prompt(row: &Row) -> String {
    format!(
        "Classify this support ticket as exactly 'urgent' or 'normal'. \
         Reply with only the label, nothing else.\n\nTicket: {}",
        row.text
    )
}

#[derive(serde::Deserialize)]
struct RunOutcomeJson {
    outcome: String,
    #[serde(default)]
    final_message: Option<String>,
}

/// Parse the `tau run --json` stdout into a Label. tau prints event lines before
/// the result; the result is the LAST non-empty line.
fn parse_label_from_json(stdout: &str) -> Result<Label, PipelineError> {
    let last = stdout
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .ok_or_else(|| PipelineError::Parse("tau produced no output".into()))?;
    let parsed: RunOutcomeJson = serde_json::from_str(last)
        .map_err(|e| PipelineError::Parse(format!("tau json: {e}; line={last:?}")))?;
    if parsed.outcome != "completed" {
        return Err(PipelineError::Classify(format!(
            "tau run did not complete: outcome={}",
            parsed.outcome
        )));
    }
    let msg = parsed
        .final_message
        .ok_or_else(|| PipelineError::Parse("tau json missing final_message".into()))?;
    // Strict exact-match (after trim/lowercase): the prompt template instructs the
    // agent to reply with only the label, so a chatty live model ("The label is
    // urgent") will surface as a Parse error rather than silently mislabel.
    Label::parse(&msg).map_err(PipelineError::Parse)
}

/// Classifies a row by invoking `tau run <agent> <prompt> --bundle <b> --json`.
/// `project_dir` is the tau project root: `tau run --bundle` requires the cwd's
/// `tau.toml` to be byte-identical to build time, and the mock sandbox env var.
pub struct TauCliRunner {
    pub tau_bin: PathBuf,
    pub agent_id: String,
    pub bundle: PathBuf,
    pub project_dir: PathBuf,
}

impl LlmRunner for TauCliRunner {
    fn classify(&self, row: &Row) -> Result<Label, PipelineError> {
        let prompt = render_prompt(row);
        // Resolve to absolute paths up front: we set the child's cwd to the tau
        // project root, so a relative bundle path would otherwise be resolved
        // against the *changed* cwd and not found.
        let project_dir = std::fs::canonicalize(&self.project_dir).map_err(|e| {
            PipelineError::Classify(format!("project_dir {}: {e}", self.project_dir.display()))
        })?;
        let bundle = std::fs::canonicalize(&self.bundle).map_err(|e| {
            PipelineError::Classify(format!("bundle {}: {e}", self.bundle.display()))
        })?;
        let output = Command::new(&self.tau_bin)
            .current_dir(&project_dir)
            .env("TAU_TESTING_ALLOW_MOCK_SANDBOX", "1")
            .arg("run")
            .arg(&self.agent_id)
            .arg(&prompt)
            .arg("--bundle")
            .arg(&bundle)
            .arg("--json")
            .output()
            .map_err(|e| PipelineError::Classify(format!("spawn tau: {e}")))?;
        if !output.status.success() {
            return Err(PipelineError::Classify(format!(
                "tau exited {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_label_from_json(&stdout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use centaur_core::{Label, Row};

    // Real multi-line `tau run --json` stdout from the spike (resolve_start THEN result).
    const SAMPLE_MULTILINE: &str = "{\"event\":\"resolve_start\",\"installed\":0,\"required\":0,\"to_fetch\":0}\n{\"final_message\":\"urgent\",\"outcome\":\"completed\",\"token_usage\":{\"input_tokens\":0,\"output_tokens\":0},\"total_turns\":1}\n";

    #[test]
    fn renders_row_into_prompt_template() {
        let row = Row { id: "7".into(), text: "Production is down".into() };
        let prompt = render_prompt(&row);
        assert!(prompt.contains("Production is down"));
        assert!(prompt.to_lowercase().contains("urgent"));
        assert!(prompt.to_lowercase().contains("normal"));
    }

    #[test]
    fn parses_label_from_multiline_completed_json() {
        let label = parse_label_from_json(SAMPLE_MULTILINE).unwrap();
        assert_eq!(label, Label::Urgent);
    }

    #[test]
    fn parses_label_from_single_line_json() {
        let json = "{\"final_message\":\"normal\",\"outcome\":\"completed\",\"total_turns\":1,\"token_usage\":{\"input_tokens\":1,\"output_tokens\":1}}";
        assert_eq!(parse_label_from_json(json).unwrap(), Label::Normal);
    }

    #[test]
    fn failed_outcome_is_an_error() {
        let json = "{\"outcome\":\"failed\",\"status\":\"Failed\",\"total_turns\":1,\"token_usage\":{\"input_tokens\":1,\"output_tokens\":0}}";
        assert!(parse_label_from_json(json).is_err());
    }

    #[test]
    fn unparseable_stdout_is_an_error() {
        assert!(parse_label_from_json("not json at all").is_err());
        assert!(parse_label_from_json("").is_err());
    }
}
