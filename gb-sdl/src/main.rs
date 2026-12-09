use sdl2::event::Event;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(rom) = std::env::args().nth(1) else {
        eprintln!("usage: gb-sdl <rom>");
        std::process::exit(1);
    };
    let bytes = std::fs::read(&rom)?;
    let mut cpu = gb_core::cpu::Cpu::new(gb_core::bus::RomBus::new(
        bytes,
        gb_core::bus::RamBus::new(),
    ));
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let window = video.window("qwenboy", 640, 480).build()?;
    let target = sdl2::rect::Rect::new(0, 0, 640, 480);
    let mut canvas = window.into_canvas().build()?;
    let texture_creator = canvas.texture_creator();
    let mut texture =
        texture_creator.create_texture_static(sdl2::pixels::PixelFormatEnum::ARGB8888, 160, 144)?;
    let mut pump = sdl.event_pump()?;
    let slot = std::time::Duration::from_nanos(1_000_000_000 / 60);
    let mut frames: u64 = 0;
    let mut start = std::time::Instant::now();
    loop {
        for event in pump.poll_iter() {
            if let Event::Quit { .. } = event {
                return Ok(());
            }
        }
        cpu.run(70_224);
        let bus = cpu.bus_mut();
        bus.render();
        let pixels: Vec<u8> = bus
            .ppu()
            .unwrap()
            .frame
            .iter()
            .flat_map(|&[r, g, b]| [0xFF, r, g, b])
            .collect();
        texture.update(None, &pixels, 160 * 4)?;
        canvas.copy(&texture, None, Some(target))?;
        canvas.present();
        frames += 1;
        if frames.is_multiple_of(60) {
            eprintln!("frame {frames}");
        }
        let elapsed = start.elapsed();
        if elapsed < slot {
            std::thread::sleep(slot - elapsed);
        }
        start = std::time::Instant::now();
    }
}
