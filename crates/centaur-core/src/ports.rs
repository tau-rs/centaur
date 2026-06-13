//! Ports: the seams the binary's adapters implement.

use crate::{ClassifiedRow, Label, PipelineError, Row};

/// Source: yields input rows in deterministic order.
pub trait RowSource {
    fn rows(&self) -> Result<Vec<Row>, PipelineError>;
}

/// Map leaf: the ONLY tau touchpoint. Classifies one row.
pub trait LlmRunner {
    fn classify(&self, row: &Row) -> Result<Label, PipelineError>;
}

/// Sink: writes the rows routed to a given label.
pub trait RowSink {
    fn write(&self, label: Label, rows: &[ClassifiedRow]) -> Result<(), PipelineError>;
}
