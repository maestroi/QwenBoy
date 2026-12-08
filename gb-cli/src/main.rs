fn main() {
    let mut args = std::env::args().skip(1);
    let mut frames: Option<u32> = None;
    let mut screenshot: Option<String> = None;
    let mut rom: Option<String> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--frames" => frames = args.next().and_then(|v| v.parse().ok()),
            "--screenshot" => screenshot = args.next(),
            _ => rom = Some(arg),
        }
    }
    if frames.is_none() || screenshot.is_none() || rom.is_none() {
        eprintln!("usage: gb-cli --frames N --screenshot PATH <rom>");
        std::process::exit(1);
    }
    println!("not implemented");
    std::process::exit(1);
}
