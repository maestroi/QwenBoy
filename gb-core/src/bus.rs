/// Address bus: byte reads/writes by address.
pub trait Bus {
    fn read(&self, addr: u16) -> u8;
    fn write(&mut self, addr: u16, val: u8);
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
    fn stub_region() {
        let mut bus = RamBus::new();
        assert_eq!(bus.read(0xFD80), 0xFF); // stubbed region reads 0xFF
        bus.write(0xFD80, 0x55); // dropped, no panic
        assert_eq!(bus.read(0xC000), 0x00); // RAM untouched
    }
}
