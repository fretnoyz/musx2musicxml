use std::path::PathBuf;
use std::process::ExitCode;

fn usage() -> ! {
    eprintln!(
        "Convert Finale .musx files to MusicXML.\n\n\
         Usage: musx2musicxml <input.musx> [options]\n\n\
         Options:\n  \
         -o, --output <file>    Output path (default: input with .musicxml extension)\n  \
         --keep-enigmaxml       Also write the decoded intermediate EnigmaXML\n  \
         -h, --help             Show this help"
    );
    std::process::exit(2);
}

fn main() -> ExitCode {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut keep_enigmaxml = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => usage(),
            "-o" | "--output" => match args.next() {
                Some(path) => output = Some(PathBuf::from(path)),
                None => usage(),
            },
            "--keep-enigmaxml" => keep_enigmaxml = true,
            _ if arg.starts_with('-') => {
                eprintln!("unknown option: {arg}\n");
                usage();
            }
            _ if input.is_none() => input = Some(PathBuf::from(arg)),
            _ => usage(),
        }
    }

    let Some(input) = input else { usage() };
    let output = output.unwrap_or_else(|| input.with_extension("musicxml"));

    match musx2musicxml::convert_musx_file(&input, &output, keep_enigmaxml) {
        Ok(()) => {
            println!("Wrote {}", output.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
