use clap::Parser;
use stategap::app;
use stategap::cli::Cli;

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    match app::run(cli.command).await {
        Ok(code) => std::process::exit(code),
        Err(err) => {
            eprintln!("error: {err}");
            std::process::exit(err.exit_code());
        }
    }
}
