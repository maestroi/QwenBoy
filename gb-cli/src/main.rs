fn main() {
    let mut args = std::env::args().skip(1);
    let mut frames: Option<u32> = None;
    let mut screenshot: Option<String> = None;
    let mut input: Option<String> = None;
    let mut rom: Option<String> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--frames" => frames = args.next().and_then(|v| v.parse().ok()),
            "--screenshot" => screenshot = args.next(),
            "--input" => input = args.next(),
            _ => rom = Some(arg),
        }
    }
    // Parse `frame:key` lines into a per-frame key map (no replay yet — Phase 5 line 106).
    let _script: std::collections::BTreeMap<u32, String> = match input {
        Some(path) => {
            let text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("cannot read {path}: {e}");
                    std::process::exit(1);
                }
            };
            let mut map = std::collections::BTreeMap::new();
            for (i, line) in text.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let (frame, key) = match line.split_once(':') {
                    Some(pair) => pair,
                    None => {
                        eprintln!("{path}:{}: expected frame:key, got {line:?}", i + 1);
                        std::process::exit(1);
                    }
                };
                let frame: u32 = match frame.trim().parse() {
                    Ok(f) => f,
                    Err(_) => {
                        eprintln!("{path}:{}: bad frame {frame:?}", i + 1);
                        std::process::exit(1);
                    }
                };
                map.insert(frame, key.trim().to_string());
            }
            map
        }
        None => std::collections::BTreeMap::new(),
    };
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
