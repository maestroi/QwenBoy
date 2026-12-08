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
    if screenshot.is_some() {
        // scripts/evidence.sh tolerates only this message; keep skipping until the PPU lands.
        println!("not implemented");
        std::process::exit(1);
    }
    let (frames, rom) = match (frames, rom) {
        (Some(f), Some(r)) => (f, r),
        _ => {
            eprintln!("usage: gb-cli --frames N <rom>");
            std::process::exit(1);
        }
    };
    let bytes = match std::fs::read(&rom) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("cannot read {rom}: {e}");
            std::process::exit(1);
        }
    };
    let mut cpu = gb_core::cpu::Cpu::new(gb_core::bus::RomBus::new(
        bytes,
        gb_core::bus::RamBus::new(),
    ));
    cpu.run(frames as u64 * 70_224);
    println!("{}", String::from_utf8_lossy(&cpu.serial));
}
