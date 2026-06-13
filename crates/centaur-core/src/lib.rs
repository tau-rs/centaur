//! centaur-core — the pure hexagon interior: domain types, ports, pipeline.

pub mod model;

pub use model::{ClassifiedRow, Label, Row};

pub mod error;

pub use error::{PipelineError, RunReport};

pub mod ports;

pub use ports::{LlmRunner, RowSink, RowSource};

pub mod pipeline;

pub use pipeline::Pipeline;
