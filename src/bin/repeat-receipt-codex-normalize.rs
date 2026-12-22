//! Anonymous JSONL conversion from an explicit live stdin pipe.
use repeat_receipt::normalize::normalize_live;
use std::{env, io, process::ExitCode};

const HELP: &str = "Usage: repeat-receipt-codex-normalize --live\n\
Reads one live, explicitly supplied `codex exec --json` stream from stdin. It never starts Codex.\n\
Output is normalized LoopReceipt JSONL with capture-local equality labels, not command text or output.\n\
Timing reflects receipt on this pipe, not historical or tool execution times. Do not replay saved logs.\n";

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    if args.len() != 1 || args[0] != "--live" {
        eprintln!("{HELP}");
        return ExitCode::from(2);
    }
    let input = io::stdin();
    let output = io::stdout();
    match normalize_live(input.lock(), output.lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cannot normalize live input: {error}");
            ExitCode::from(2)
        }
    }
}
