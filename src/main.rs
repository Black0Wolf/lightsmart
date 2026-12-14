//! `lightsmart` command line interface.

use clap::Parser;

use lightsmart::cli;

fn main() {
    let cli = cli::Cli::parse();

    #[cfg(feature = "audio")]
    if matches!(cli.command, cli::Cmd::Audio(_)) {
        if let Err(err) = lightsmart::audio::run_blocking(&cli) {
            eprintln!("error: {:#}", err);
            std::process::exit(1);
        }
        return;
    }

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("error: could not start the async runtime: {}", err);
            std::process::exit(1);
        }
    };

    if let Err(err) = runtime.block_on(cli::run(cli)) {
        eprintln!("error: {:#}", err);
        std::process::exit(1);
    }
}
