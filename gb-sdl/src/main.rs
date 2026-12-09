use sdl2::event::Event;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let _window = video.window("qwenboy", 640, 480).build()?;
    let mut pump = sdl.event_pump()?;
    loop {
        for event in pump.poll_iter() {
            if let Event::Quit { .. } = event {
                return Ok(());
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
