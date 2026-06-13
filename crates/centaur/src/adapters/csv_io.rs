//! CSV adapters implementing the RowSource / RowSink ports.

use centaur_core::{ClassifiedRow, Label, PipelineError, Row, RowSink, RowSource};
use std::path::{Path, PathBuf};

/// Reads rows from a CSV with header `id,text`.
pub struct CsvRowSource {
    path: PathBuf,
}

impl CsvRowSource {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self { path: path.as_ref().to_path_buf() }
    }
}

#[derive(serde::Deserialize)]
struct CsvRowRecord {
    id: String,
    text: String,
}

impl RowSource for CsvRowSource {
    fn rows(&self) -> Result<Vec<Row>, PipelineError> {
        let mut reader = csv::Reader::from_path(&self.path)
            .map_err(|e| PipelineError::Source(format!("open {}: {e}", self.path.display())))?;
        let mut out = Vec::new();
        for rec in reader.deserialize::<CsvRowRecord>() {
            let rec = rec.map_err(|e| PipelineError::Source(format!("parse row: {e}")))?;
            out.push(Row { id: rec.id, text: rec.text });
        }
        Ok(out)
    }
}

/// Writes labeled rows to `<out_dir>/<label>.csv` with header `id,text`.
pub struct CsvRowSink {
    out_dir: PathBuf,
}

impl CsvRowSink {
    pub fn new(out_dir: impl AsRef<Path>) -> Self {
        Self { out_dir: out_dir.as_ref().to_path_buf() }
    }
}

impl RowSink for CsvRowSink {
    fn write(&self, label: Label, rows: &[ClassifiedRow]) -> Result<(), PipelineError> {
        std::fs::create_dir_all(&self.out_dir)
            .map_err(|e| PipelineError::Sink(format!("create {}: {e}", self.out_dir.display())))?;
        let path = self.out_dir.join(format!("{}.csv", label.as_str()));
        let mut writer = csv::Writer::from_path(&path)
            .map_err(|e| PipelineError::Sink(format!("open {}: {e}", path.display())))?;
        writer
            .write_record(["id", "text"])
            .map_err(|e| PipelineError::Sink(format!("header: {e}")))?;
        for c in rows {
            writer
                .write_record([&c.row.id, &c.row.text])
                .map_err(|e| PipelineError::Sink(format!("row {}: {e}", c.row.id)))?;
        }
        writer.flush().map_err(|e| PipelineError::Sink(format!("flush: {e}")))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use centaur_core::RowSource;
    use std::io::Write;

    fn temp_csv(contents: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("centaur-csvtest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("in.csv");
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(contents.as_bytes()).unwrap();
        path
    }

    #[test]
    fn reads_rows_in_file_order() {
        let path = temp_csv("id,text\n1,hello\n2,world\n");
        let source = CsvRowSource::new(&path);
        let rows = source.rows().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "1");
        assert_eq!(rows[0].text, "hello");
        assert_eq!(rows[1].id, "2");
        assert_eq!(rows[1].text, "world");
    }

    #[test]
    fn missing_file_is_a_source_error() {
        let source = CsvRowSource::new("/no/such/file.csv");
        assert!(source.rows().is_err());
    }

    #[test]
    fn writes_labeled_rows_to_named_file() {
        let dir = std::env::temp_dir().join(format!("centaur-sinktest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sink = CsvRowSink::new(&dir);

        let rows = vec![
            ClassifiedRow { row: Row { id: "1".into(), text: "a".into() }, label: Label::Urgent },
            ClassifiedRow { row: Row { id: "3".into(), text: "c".into() }, label: Label::Urgent },
        ];
        sink.write(Label::Urgent, &rows).unwrap();

        let written = std::fs::read_to_string(dir.join("urgent.csv")).unwrap();
        assert_eq!(written, "id,text\n1,a\n3,c\n");
    }

    #[test]
    fn writes_normal_file_name() {
        let dir = std::env::temp_dir().join(format!("centaur-sinktest2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sink = CsvRowSink::new(&dir);
        sink.write(Label::Normal, &[]).unwrap();
        // empty bucket still writes a header-only file
        let written = std::fs::read_to_string(dir.join("normal.csv")).unwrap();
        assert_eq!(written, "id,text\n");
    }
}
