/// IF (IO 0xFF0F) and IE (IO 0xFFFF). Bits 0–4: timer, serial, joystick,
/// cartridge. Only the timer bit is raised so far; dispatch comes later.
#[derive(Default)]
pub struct Interrupts {
    pub iflags: u8,
    pub ienable: u8,
}

/// IF bit 0: timer overflow request, raised by the timer hardware on TIMA wrap.
pub const IF_TIMER: u8 = 0x01;
