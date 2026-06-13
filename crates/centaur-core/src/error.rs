//! Typed errors at the port boundary, plus the run summary.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PipelineError {
    #[error("source error: {0}")]
    Source(String),
    #[error("classification error: {0}")]
    Classify(String),
    #[error("parse error: {0}")]
    Parse(String),
    #[error("sink error: {0}")]
    Sink(String),
}

/// Summary of a completed pipeline run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunReport {
    pub urgent: usize,
    pub normal: usize,
}

impl RunReport {
    pub fn total(&self) -> usize {
        self.urgent + self.normal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_messages_are_descriptive() {
        let e = PipelineError::Classify("boom".into());
        assert!(e.to_string().contains("boom"));
        assert!(e.to_string().to_lowercase().contains("classif"));
    }

    #[test]
    fn run_report_counts() {
        let r = RunReport { urgent: 2, normal: 3 };
        assert_eq!(r.total(), 5);
    }
}
