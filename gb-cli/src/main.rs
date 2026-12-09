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
    if let Some(path) = screenshot {
        // PPU is not bus-wired yet: solid BGP colour for any ROM (Phase 4 lines below do real rendering).
        let mut ppu = gb_core::ppu::Ppu::default();
        ppu.render_solid_bgp();
        let mut data = b"P6\n160 144\n255\n".to_vec();
        for px in &ppu.frame {
            data.extend_from_slice(px);
        }
        if let Err(e) = std::fs::write(&path, &data) {
            eprintln!("cannot write {path}: {e}");
            std::process::exit(1);
        }
    }
}
