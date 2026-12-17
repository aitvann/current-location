use std::fs::File;
use std::io;
use std::path::PathBuf;

use anyhow::{Context, anyhow};
use clap::{Arg, ArgMatches, Command};
use clap_complete::{Shell, generate};

use current_location::{LocationData, process::Pid};

// A tool that help to determine Current Working File of currently active window
const ABOUT: &str = "A tool that help to determine Current Working File of currently active window";

fn build_cli() -> Command {
    Command::new(env!("CARGO_PKG_NAME"))
        .version(env!("CARGO_PKG_VERSION"))
        .about(ABOUT)
        .arg(
            Arg::new("generate")
                .long("generate")
                .value_name("SHELL")
                .value_parser(clap::value_parser!(Shell))
                .help("If provided, outputs the completion file for given shell"),
        )
        .arg(
            Arg::new("active-pid")
                .short('a')
                .long("active-pid")
                .value_name("PID")
                .value_parser(clap::value_parser!(Pid))
                .env("CURRENT_LOCATION_ACTIVE_PID")
                .help("Provides active pid which skips requesting it from window manager.\n\nUse it if your window manager is not supported"),
        )
        .subcommand(Command::new("get").about("Get location of currently active window"))
        .subcommand(
            Command::new("write")
                .about("Write location of a specific program to Location Registry")
                .arg(
                    Arg::new("name")
                        .required(true)
                        .value_name("NAME")
                        .help("Name of the program"),
                )
                .arg(
                    Arg::new("location")
                        .required(true)
                        .value_name("LOCATION")
                        .value_parser(clap::value_parser!(PathBuf))
                        .help("Location of the working file"),
                )
                .arg(
                    Arg::new("pids")
                        .required(true)
                        .num_args(1..)
                        .value_name("PID")
                        .value_parser(clap::value_parser!(Pid))
                        .help("Pids of the program"),
                )
                .arg(
                    Arg::new("nvim-pipe")
                        .long("nvim-pipe")
                        .value_name("PIPE")
                        .value_parser(clap::value_parser!(String))
                        .help("Neovim pipe address"),
                ),
        )
        .subcommand(Command::new("clear").about("Clear Location Registry"))
}

struct Opts {
    active_pid: Option<Pid>,
    subcommand: Subcommands,
}

enum Subcommands {
    Get,
    Write {
        name: String,
        location: PathBuf,
        pids: Vec<Pid>,
        nvim_pipe: Option<String>,
    },
    Clear,
}

impl Opts {
    fn from_matches(matches: &ArgMatches) -> Self {
        let (name, _) = matches.subcommand().expect("checked by caller");
        let subcommand = match name {
            "get" => Subcommands::Get,
            "clear" => Subcommands::Clear,
            "write" => {
                let m = matches
                    .subcommand_matches("write")
                    .expect("write subcommand");
                Subcommands::Write {
                    name: m.get_one::<String>("name").expect("required").clone(),
                    location: m.get_one::<PathBuf>("location").expect("required").clone(),
                    pids: m
                        .get_many::<Pid>("pids")
                        .expect("required")
                        .copied()
                        .collect(),
                    nvim_pipe: m.get_one::<String>("nvim-pipe").cloned(),
                }
            }
            _ => unreachable!("unknown subcommand {name}"),
        };

        Self {
            active_pid: matches.get_one::<Pid>("active-pid").copied(),
            subcommand,
        }
    }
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
    let cmd = build_cli();
    let matches = cmd.try_get_matches()?;

    if let Some(generator) = matches.get_one::<Shell>("generate") {
        eprintln!("Generating completion file for {generator:?}...");
        let mut cmd = build_cli();
        let bin_name = cmd.get_name().to_owned();
        generate(*generator, &mut cmd, bin_name, &mut io::stdout());
        return Ok(());
    }

    if matches.subcommand().is_none() {
        use clap::error::*;
        return Err(Error::<RichFormatter>::new(ErrorKind::MissingSubcommand)
            .with_cmd(&build_cli())
            .into());
    }

    let opts = Opts::from_matches(&matches);

    match opts.subcommand {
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
