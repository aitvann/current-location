use std::fs::File;
use std::io;
use std::path::PathBuf;

use anyhow::{Context, anyhow};
use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::{Shell, generate};

use current_location::{LocationData, process::Pid};

#[derive(Parser)]
#[command(version)]
struct Opts {
    /// If provided, outputs the completion file for given shell
    #[arg(long = "generate", value_enum)]
    generator: Option<Shell>,
    /// Provides active pid which skips requesting it from window manager.
    ///
    /// Use it if your window manager is not supported
    #[arg(short, long, env = "CURRENT_LOCATION_ACTIVE_PID")]
    active_pid: Option<Pid>,
    #[clap(subcommand)]
    subcommand: Option<Subcommands>,
}

/// A tool that help to determine Current Working File of currently active window
#[derive(Subcommand, Clone)]
enum Subcommands {
    /// Get location of currently active window
    Get,
    /// Write location of a specific program to Location Registry
    Write {
        name: String,
        location: PathBuf,
        #[clap(required = true)]
        pids: Vec<Pid>,
        #[clap(long)]
        nvim_pipe: Option<String>,
    },
    /// Clear Location Registry
    Clear,
}

async fn print_location(active_pid: Option<Pid>) -> anyhow::Result<()> {
    let stdout = io::stdout();
    let mut stdout_lock = stdout.lock();
    let Some(path) = current_location::search(active_pid).await? else {
        return serde_json::to_writer(stdout_lock, &LocationData::fallback())
            .context("write fallback location data to stdout");
    };

    // should use `splice`
    // https://doc.rust-lang.org/std/io/fn.copy.html#platform-specific-behavior
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return serde_json::to_writer(stdout_lock, &LocationData::fallback())
                .context("write fallback location data to stdout");
        }
        Err(err) => return Err(anyhow!(err).context("open location file")),
    };

    io::copy(&mut file, &mut stdout_lock).context("copy location file to stdout")?;

    Ok(())
}

// Using `current_thread` for faster startup time
#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    let opts = Opts::parse();

    if let Some(generator) = opts.generator {
        eprintln!("Generating completion file for {generator:?}...");
        let mut cmd = Opts::command();
        let bin_name = cmd.get_name().to_owned();
        generate(generator, &mut cmd, bin_name, &mut io::stdout());
        return Ok(());
    }

    let subcommand = opts.subcommand.ok_or_else(|| {
        use clap::error::*;
        let cmd = Opts::command();
        Error::<RichFormatter>::new(ErrorKind::MissingSubcommand).with_cmd(&cmd)
    })?;

    match subcommand {
        Subcommands::Get => print_location(opts.active_pid)
            .await
            .context("get location data")?,
        Subcommands::Write {
            name,
            pids,
            location,
            nvim_pipe,
        } => current_location::write(name, pids, location, nvim_pipe).context("write location")?,
        Subcommands::Clear => current_location::clear().context("clear location")?,
    }

    Ok(())
}
