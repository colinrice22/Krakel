use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    match krakel_daemon::spike1::run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("spike1 error: {err:#}");
            ExitCode::FAILURE
        }
    }
}
