use crate::timer::Timer;

/// Address bus: byte reads/writes by address.
pub trait Bus {
    fn read(&self, addr: u16) -> u8;
    fn write(&mut self, addr: u16, val: u8);
    fn tick(&mut self, _cycles: u32) {}
}

/// Test bus: 8 KB RAM at 0xC000–0xDFFF, mirrored at 0xA000–0xBFFF.
/// Everything else is stubbed.
pub struct RamBus {
    ram: [u8; 0x2000],
}

impl RamBus {
    pub fn new() -> Self {
        Self { ram: [0; 0x2000] }
    }
}

impl Default for RamBus {
    fn default() -> Self {
        Self::new()
    }
}

impl Bus for RamBus {
    fn read(&self, addr: u16) -> u8 {
        match addr {
            0xA000..=0xDFFF => self.ram[(addr.wrapping_sub(0xA000)) as usize & 0x1FFF],
            // stub: OAM/VRAM-ish region reads as floating-bus 0xFF
            0xFD00..=0xFE00 => 0xFF,
            _ => 0xFF,
        }
    }

    fn write(&mut self, addr: u16, val: u8) {
        // stub: writes outside RAM (OAM/VRAM/IO) are dropped
        if let 0xA000..=0xDFFF = addr {
            self.ram[(addr.wrapping_sub(0xA000)) as usize & 0x1FFF] = val;
        }
    }
}

/// ROM + RAM bus: cart reads 0x0000–0x7FFF, everything else delegates to RamBus.
pub struct RomBus {
    rom: Vec<u8>,
    ram: RamBus,
    timer: Timer,
}

impl RomBus {
    pub fn new(rom: Vec<u8>, ram: RamBus) -> Self {
        Self {
            rom,
            ram,
            timer: Timer::default(),
        }
    }
}

impl Bus for RomBus {
    fn read(&self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x7FFF => self.rom.get(addr as usize).copied().unwrap_or(0xFF),
            0xFF04..=0xFF07 => self.timer.read(addr as u8),
            _ => self.ram.read(addr),
        }
    }

    fn write(&mut self, addr: u16, val: u8) {
        match addr {
            // cart writes dropped (no MBC yet)
            0x0000..=0x7FFF => {}
            0xFF04..=0xFF07 => self.timer.write(addr as u8, val),
            _ => self.ram.write(addr, val),
        }
    }

    fn tick(&mut self, cycles: u32) {
        self.timer.tick(cycles);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_write_ram() {
        let mut bus = RamBus::new();
        bus.write(0xC123, 0x42);
        assert_eq!(bus.read(0xC123), 0x42);
        assert_eq!(bus.read(0xC000), 0x00);
    }

    #[test]
    fn mirror_a000_bfff() {
        let mut bus = RamBus::new();
        bus.write(0xC100, 0x77);
        assert_eq!(bus.read(0xA100), 0x77); // 0xA000–0xBFFF mirrors RAM
        bus.write(0xBFFF, 0x99);
        assert_eq!(bus.read(0xDFFF), 0x99); // same RAM cell from the other end
    }

    #[test]
    fn rom_read_ram_delegation() {
        let mut rom = vec![0; 0x200];
        rom[0x0100] = 0x42;
        let mut bus = RomBus::new(rom, RamBus::new());
        assert_eq!(bus.read(0x0100), 0x42); // ROM byte at PC entry
        assert_eq!(bus.read(0x0000), 0x00); // in-range ROM byte
        bus.write(0x0000, 0xFF); // cart write dropped
        assert_eq!(bus.read(0x0000), 0x00);
        bus.write(0xC123, 0x42); // RAM r/w delegates to RamBus
        assert_eq!(bus.read(0xC123), 0x42);
    }

    #[test]
    fn timer_wired_through_bus() {
        let mut bus = RomBus::new(vec![], RamBus::new());
        bus.write(0xFF07, 0x87); // TAC: timer enabled, 256-cycle rate
        bus.tick(256);
        assert_eq!(bus.read(0xFF05), 0x01); // TIMA incremented once
        bus.write(0xFF04, 0x00);
        assert_eq!(bus.read(0xFF04), 0x00); // DIV write clears DIV
    }

    #[test]
    fn stub_region() {
        let mut bus = RamBus::new();
        assert_eq!(bus.read(0xFD80), 0xFF); // stubbed region reads 0xFF
        bus.write(0xFD80, 0x55); // dropped, no panic
        assert_eq!(bus.read(0xC000), 0x00); // RAM untouched
    }
}
