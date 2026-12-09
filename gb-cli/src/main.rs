fn main() {
    let mut args = std::env::args().skip(1);
    let mut frames: Option<u32> = None;
    let mut screenshot: Option<String> = None;
    let mut input: Option<String> = None;
    let mut rom: Option<String> = None;
    let mut term = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--frames" => frames = args.next().and_then(|v| v.parse().ok()),
            "--screenshot" => screenshot = args.next(),
            "--input" => input = args.next(),
            "--term" => term = true,
            _ => rom = Some(arg),
        }
    }
    // Parse `frame:key` lines into a per-frame (d-pad, buttons) key-mask map.
    let script: std::collections::BTreeMap<u32, (u8, u8)> = match input {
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
                let (dpad, buttons) = match key_mask(key.trim()) {
                    Some(m) => m,
                    None => {
                        eprintln!("{path}:{}: unknown key {key:?}", i + 1);
                        std::process::exit(1);
                    }
                };
                map.insert(frame, (dpad, buttons));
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
    // Per-frame replay: press this frame's scripted keys, then run one frame's steps.
    use std::io::Write;
    for frame in 0..frames {
        let frame_start = std::time::Instant::now();
        if let Some(&(dpad, buttons)) = script.get(&frame) {
            cpu.set_keys(dpad, buttons); // press-and-hold: keys persist until a later line changes them
        }
        cpu.run(70_224);
        if term {
            let mut ppu = gb_core::ppu::Ppu::default();
            ppu.render_solid_bgp();
            print!("{}", term_frame(&ppu));
            std::io::stdout().flush().ok();
            // Pace at 60 fps: sleep out the remainder of each 1/60 s slot.
            let pace = std::time::Duration::from_secs_f64(1.0 / 60.0);
            if let Some(d) = pace.checked_sub(frame_start.elapsed()) {
                std::thread::sleep(d);
            }
        }
    }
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

/// Render the 160×144 frame as ANSI half-block cells (each cell = 2 stacked pixels:
/// top pixel as fg, bottom as bg, ▀ U+2580), clearing the screen first so frames display.
fn term_frame(ppu: &gb_core::ppu::Ppu) -> String {
    let mut out = String::from("\x1b[2J\x1b[H");
    for y in (0..144).step_by(2) {
        for x in 0..160 {
            let [tr, tg, tb] = ppu.frame[y * 160 + x];
            let [br, bg, bb] = ppu.frame[(y + 1) * 160 + x];
            out.push_str(&format!(
                "\x1b[38;2;{tr};{tg};{tb}m\x1b[48;2;{br};{bg};{bb}m\u{2580}"
            ));
        }
        out.push('\n');
    }
    out.push_str("\x1b[0m\n");
    out
}

/// Scripted key name → (d-pad, buttons) mask; `None` if the name is unknown.
fn key_mask(name: &str) -> Option<(u8, u8)> {
    use gb_core::joypad as j;
    Some(match name.to_ascii_lowercase().as_str() {
        "up" => (j::DPAD_UP, 0),
        "down" => (j::DPAD_DOWN, 0),
        "left" => (j::DPAD_LEFT, 0),
        "right" => (j::DPAD_RIGHT, 0),
        "b" => (0, j::BTN_B),
        "a" => (0, j::BTN_A),
        "select" => (0, j::BTN_SELECT),
        "start" => (0, j::BTN_START),
        _ => return None,
    })
}
