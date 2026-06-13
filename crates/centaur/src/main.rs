mod adapters;

use adapters::csv_io::{CsvRowSink, CsvRowSource};
use adapters::tau_cli::TauCliRunner;
use anyhow::Context;
use centaur_core::Pipeline;
use clap::Parser;
use std::path::PathBuf;

/// centaur — read tickets, classify each via a tau agent, route to CSVs.
#[derive(Parser)]
#[command(name = "centaur")]
struct Args {
    /// Input CSV (header: id,text)
    #[arg(long)]
    input: PathBuf,
    /// Path to the compiled tau bundle (classifier.tau)
    #[arg(long)]
    bundle: PathBuf,
    /// The tau project root (cwd for `tau run --bundle`)
    #[arg(long)]
    project_dir: PathBuf,
    /// Output directory for urgent.csv / normal.csv
    #[arg(long, default_value = "out")]
    out_dir: PathBuf,
    /// Path to the `tau` binary
    #[arg(long, default_value = "tau")]
    tau_bin: PathBuf,
    /// Agent id inside the bundle
    #[arg(long, default_value = "classifier")]
    agent: String,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();

    let source = CsvRowSource::new(&args.input);
    let runner = TauCliRunner {
        tau_bin: args.tau_bin,
        agent_id: args.agent,
        bundle: args.bundle,
        project_dir: args.project_dir,
    };
    let sink = CsvRowSink::new(&args.out_dir);

    let report = Pipeline::run(&source, &runner, &sink)
        .context("pipeline run failed")?;

    println!(
        "done: {} urgent, {} normal ({} total) -> {}",
        report.urgent,
        report.normal,
        report.total(),
        args.out_dir.display()
    );
    Ok(())
}
