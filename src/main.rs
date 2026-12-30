use repeat_receipt::{analyze, exact_retries::exact_retries, parse, report};
use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{self, BufReader, Cursor, Write},
    process::ExitCode,
};

const HELP: &str = concat!(
    "repeat-receipt ",
    env!("CARGO_PKG_VERSION"),
    "\n\
Usage: repeat-receipt <TRACE.jsonl|-> [--output text|json] [--exact-retries] [--fail-on-candidates]\n\
       repeat-receipt --demo [--output text|json] [--exact-retries] [--fail-on-candidates]\n\
Input must be a version-1 normalized trace; - reads standard input.\n\
Exact retries are opt-in candidates from caller-supplied nonempty tool output.\n\
No log discovery or automatic reads. Findings do not change exit status by default.\n\
--fail-on-candidates: exit 1 if findings exist in selected detection modes.\n\
Exit 0: analysis completed; 1: requested gate failed; 2: invalid input or another failure.\n"
);

#[derive(Clone, Copy, PartialEq)]
enum Output {
    Text,
    Json,
}

struct Request {
    input: OsString,
    output: Output,
    exact: bool,
    fail_on_candidates: bool,
}

fn parse_cli(args: impl IntoIterator<Item = OsString>) -> Result<Request, &'static str> {
    let mut args = args.into_iter();
    let input = args.next().ok_or("provide a trace file, -, or --demo")?;
    if input
        .to_str()
        .is_some_and(|arg| arg.starts_with('-') && arg != "--demo" && arg != "-")
    {
        return Err("unknown input option");
    }
    let mut output = None;
    let mut exact = false;
    let mut fail_on_candidates = false;
    while let Some(option) = args.next() {
        match option.to_str() {
            Some("--output") if output.is_none() => {
                output = Some(match args.next().as_deref().and_then(OsStr::to_str) {
                    Some("text") => Output::Text,
                    Some("json") => Output::Json,
                    _ => return Err("--output requires text or json"),
                })
            }
            Some("--exact-retries") if !exact => exact = true,
            Some("--fail-on-candidates") if !fail_on_candidates => fail_on_candidates = true,
            _ => return Err("unexpected or repeated option; use --help"),
        }
    }
    Ok(Request {
        input,
        output: output.unwrap_or(Output::Text),
        exact,
        fail_on_candidates,
    })
}

fn run(args: Vec<OsString>) -> Result<bool, String> {
    if args.len() == 1 {
        match args[0].to_str() {
            Some("--help" | "-h") => print!("{HELP}"),
            Some("--version" | "-V") => println!("repeat-receipt {}", env!("CARGO_PKG_VERSION")),
            _ => return run_analysis(parse_cli(args)?),
        }
        return Ok(false);
    }
    run_analysis(parse_cli(args)?)
}

fn run_analysis(request: Request) -> Result<bool, String> {
    let events = match request.input.to_str() {
        Some("--demo") => parse::parse(Cursor::new(include_bytes!("../fixtures/demo.jsonl"))),
        Some("-") => parse::parse(io::stdin().lock()),
        _ => {
            let path = std::path::Path::new(&request.input);
            let meta = fs::metadata(path).map_err(|_| "cannot access the specified trace file")?;
            if !meta.is_file() {
                return Err(
                    "the specified trace must be a regular file; use - to read standard input"
                        .into(),
                );
            }
            // Recheck the opened descriptor; argument strings and OS paths are never printed.
            let file = fs::File::open(path).map_err(|_| "cannot open the specified trace file")?;
            if !file.metadata().is_ok_and(|item| item.is_file()) {
                return Err("the specified trace is not a readable regular file".into());
            }
            parse::parse(BufReader::new(file))
        }
    }
    .map_err(|err| err.to_string())?;

    let result = analyze(&events);
    let streaks = request.exact.then(|| exact_retries(&events));
    let gate_failed = request.fail_on_candidates
        && (!result.episodes.is_empty() || streaks.as_ref().is_some_and(|s| !s.is_empty()));
    let body = match request.output {
        Output::Text => streaks.as_deref().map_or_else(
            || report::text(&result),
            |value| report::text_with_retries(&result, value),
        ),
        Output::Json => report::json_with_retries(&result, streaks.as_deref())
            .map_err(|_| "could not serialize the numeric report")?,
    };
    let mut stdout = io::stdout().lock();
    let output = stdout.write_all(body.as_bytes()).and_then(|()| {
        if request.fail_on_candidates {
            stdout.flush()
        } else {
            Ok(())
        }
    });
    match output {
        Ok(()) => Ok(gate_failed),
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe && !request.fail_on_candidates => {
            Ok(false)
        }
        Err(_) => Err("cannot write the report".into()),
    }
}

fn main() -> ExitCode {
    match run(env::args_os().skip(1).collect()) {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) => ExitCode::from(1),
        Err(error) => {
            eprintln!("repeat-receipt: {error}");
            ExitCode::from(2)
        }
    }
}
