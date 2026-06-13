//! The ordered orchestration: Source → Map → Branch → Sink.

use crate::{ClassifiedRow, Label, LlmRunner, PipelineError, RowSink, RowSource, RunReport};

pub struct Pipeline;

impl Pipeline {
    /// Run the full pipeline deterministically. Fail-fast on the first row that
    /// cannot be classified — the sink is not touched until every row succeeds.
    pub fn run(
        source: &dyn RowSource,
        runner: &dyn LlmRunner,
        sink: &dyn RowSink,
    ) -> Result<RunReport, PipelineError> {
        // Source
        let rows = source.rows()?;

        // Map + Branch (partition, preserving input order within each bucket)
        let mut urgent: Vec<ClassifiedRow> = Vec::new();
        let mut normal: Vec<ClassifiedRow> = Vec::new();
        for row in rows {
            let label = runner.classify(&row)?;
            let classified = ClassifiedRow { row, label };
            match label {
                Label::Urgent => urgent.push(classified),
                Label::Normal => normal.push(classified),
            }
        }

        // Sink (only after all rows classified successfully)
        sink.write(Label::Urgent, &urgent)?;
        sink.write(Label::Normal, &normal)?;

        Ok(RunReport { urgent: urgent.len(), normal: normal.len() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClassifiedRow, Label, PipelineError, Row};
    use std::cell::RefCell;

    struct FakeSource(Vec<Row>);
    impl RowSource for FakeSource {
        fn rows(&self) -> Result<Vec<Row>, PipelineError> {
            Ok(self.0.clone())
        }
    }

    /// Classifies by a label lookup keyed on row id.
    struct FakeRunner(std::collections::HashMap<String, Label>);
    impl LlmRunner for FakeRunner {
        fn classify(&self, row: &Row) -> Result<Label, PipelineError> {
            self.0
                .get(&row.id)
                .copied()
                .ok_or_else(|| PipelineError::Classify(format!("no label for {}", row.id)))
        }
    }

    #[derive(Default)]
    struct RecordingSink {
        writes: RefCell<Vec<(Label, Vec<String>)>>, // (label, row ids in order)
    }
    impl RowSink for RecordingSink {
        fn write(&self, label: Label, rows: &[ClassifiedRow]) -> Result<(), PipelineError> {
            let ids = rows.iter().map(|c| c.row.id.clone()).collect();
            self.writes.borrow_mut().push((label, ids));
            Ok(())
        }
    }

    fn row(id: &str) -> Row {
        Row { id: id.into(), text: format!("text-{id}") }
    }

    #[test]
    fn routes_and_preserves_input_order_in_each_bucket() {
        let source = FakeSource(vec![row("1"), row("2"), row("3"), row("4")]);
        let runner = FakeRunner(
            [
                ("1".to_string(), Label::Urgent),
                ("2".to_string(), Label::Normal),
                ("3".to_string(), Label::Urgent),
                ("4".to_string(), Label::Normal),
            ]
            .into_iter()
            .collect(),
        );
        let sink = RecordingSink::default();

        let report = Pipeline::run(&source, &runner, &sink).unwrap();

        assert_eq!(report, RunReport { urgent: 2, normal: 2 });
        let writes = sink.writes.borrow();
        assert_eq!(writes[0], (Label::Urgent, vec!["1".to_string(), "3".to_string()]));
        assert_eq!(writes[1], (Label::Normal, vec!["2".to_string(), "4".to_string()]));
    }

    #[test]
    fn fails_fast_when_a_row_cannot_be_classified() {
        let source = FakeSource(vec![row("1"), row("missing")]);
        let runner = FakeRunner([("1".to_string(), Label::Urgent)].into_iter().collect());
        let sink = RecordingSink::default();

        let err = Pipeline::run(&source, &runner, &sink).unwrap_err();
        assert!(matches!(err, PipelineError::Classify(_)));
        // Sink must not have been written when classification fails partway.
        assert!(sink.writes.borrow().is_empty());
    }
}
