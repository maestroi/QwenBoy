use crate::cartridge::Mbc1;
use crate::interrupts::{Interrupts, IF_TIMER};
use crate::joypad::Joypad;
use crate::timer::Timer;

/// DMG memory map regions. Unhandled addresses read 0xFF (floating bus) and drop writes.
pub const CART_START: u16 = 0x0000;
pub const CART_END: u16 = 0x7FFF;
pub const VRAM_START: u16 = 0x8000;
pub const VRAM_END: u16 = 0x9FFF;
pub const IO_START: u16 = 0xFF00;
pub const IO_END: u16 = 0xFF7F;
pub const HRAM_START: u16 = 0xFF80;
pub const HRAM_END: u16 = 0xFFFE;

/// Address bus: byte reads/writes by address.
pub trait Bus {
    fn read(&self, addr: u16) -> u8;
    fn write(&mut self, addr: u16, val: u8);
    fn tick(&mut self, _cycles: u32) {}
    /// Press d-pad/button keys (DPAD_*/BTN_* masks, 1 = pressed); no-op without a joypad.
    fn set_keys(&mut self, _dpad: u8, _buttons: u8) {}
}

/// RAM bus: 8 KB WRAM at 0xC000–0xDFFF (mirrored 0xA000–0xBFFF), 8 KB VRAM,
/// 128 B HRAM. OAM/IO stubbed; cart handled by [`RomBus`].
pub struct RamBus {
    ram: [u8; 0x2000],
    vram: [u8; 0x2000],
    hram: [u8; 0x80],
}

impl RamBus {
    pub fn new() -> Self {
        Self {
            ram: [0; 0x2000],
            vram: [0; 0x2000],
            hram: [0; 0x80],
        }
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
            VRAM_START..=VRAM_END => self.vram[(addr.wrapping_sub(VRAM_START)) as usize],
            HRAM_START..=HRAM_END => self.hram[(addr.wrapping_sub(HRAM_START)) as usize],
            // stub: OAM-ish region reads as floating-bus 0xFF
            0xFD00..=0xFE00 => 0xFF,
            _ => 0xFF,
        }
    }

    fn write(&mut self, addr: u16, val: u8) {
        match addr {
            0xA000..=0xDFFF => self.ram[(addr.wrapping_sub(0xA000)) as usize & 0x1FFF] = val,
            VRAM_START..=VRAM_END => self.vram[(addr.wrapping_sub(VRAM_START)) as usize] = val,
            HRAM_START..=HRAM_END => self.hram[(addr.wrapping_sub(HRAM_START)) as usize] = val,
            // stub: OAM/IO writes are dropped
            _ => {}
        }
    }
}

/// ROM + RAM bus: cart reads 0x0000–0x7FFF through the MBC1 bank mapping,
/// joypad at 0xFF00, timer at 0xFF04–0xFF07, everything else delegates to RamBus.
pub struct RomBus {
    rom: Vec<u8>,
    ram: RamBus,
    joypad: Joypad,
    timer: Timer,
    mbc: Mbc1,
    interrupts: Interrupts,
}

impl RomBus {
    pub fn new(rom: Vec<u8>, ram: RamBus) -> Self {
        Self {
            rom,
            ram,
            joypad: Joypad::default(),
            timer: Timer::default(),
            mbc: Mbc1::default(),
            interrupts: Interrupts::default(),
        }
    }
}

impl Bus for RomBus {
    fn read(&self, addr: u16) -> u8 {
        match addr {
            CART_START..=CART_END => self.mbc.read(addr, &self.rom),
            0xFF00 => self.joypad.read(),
            0xFF04..=0xFF07 => self.timer.read(addr as u8),
            0xFF0F => self.interrupts.iflags,
            0xFFFF => self.interrupts.ienable,
            _ => self.ram.read(addr),
        }
    }

    fn write(&mut self, addr: u16, val: u8) {
        match addr {
            CART_START..=0x5FFF => self.mbc.write(addr, val),
            // 0x6000–0x7FFF: cartridge-RAM window — MBC1 cart RAM not implemented yet, dropped.
            0x6000..=CART_END => {}
            0xFF00 => self.joypad.write(val),
            0xFF04..=0xFF07 => self.timer.write(addr as u8, val),
            0xFF0F => self.interrupts.iflags = val & 0x1F,
            0xFFFF => self.interrupts.ienable = val & 0x1F,
            _ => self.ram.write(addr, val),
        }
    }

    fn tick(&mut self, cycles: u32) {
        self.timer.tick(cycles);
        if self.timer.overflow {
            self.timer.overflow = false; // consumed: raise the IF timer bit
            self.interrupts.iflags |= IF_TIMER;
        }
    }

    fn set_keys(&mut self, dpad: u8, buttons: u8) {
        self.joypad.set_dpad(dpad);
        self.joypad.set_buttons(buttons);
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
    fn timer_overflow_raises_if_timer_bit() {
        let mut bus = RomBus::new(vec![], RamBus::new());
        bus.write(0xFF06, 0x10); // TMA
        bus.write(0xFF05, 0xFF); // TIMA one step from wrapping
        bus.write(0xFF07, 0x81); // enabled, 16-cycle rate
        assert_eq!(bus.read(0xFF0F), 0x00); // no request before overflow
        bus.tick(16);
        assert_eq!(bus.read(0xFF05), 0x10); // TIMA wrapped -> TMA reloaded
        assert_eq!(bus.read(0xFF0F) & IF_TIMER, IF_TIMER); // IF timer bit raised
        bus.write(0xFF0F, 0x00);
        assert_eq!(bus.read(0xFF0F), 0x00); // clearable by writing
    }

    #[test]
    fn ie_register_reads_and_writes() {
        let mut bus = RomBus::new(vec![], RamBus::new());
        assert_eq!(bus.read(0xFFFF), 0x00); // disabled at reset
        bus.write(0xFFFF, 0x1F);
        assert_eq!(bus.read(0xFFFF), 0x1F);
        bus.write(0xFFFF, 0xFF); // bits 5–7 ignored, like IF
        assert_eq!(bus.read(0xFFFF), 0x1F);
        assert_eq!(bus.read(0xFF0F), 0x00); // IE and IF are independent
    }

    #[test]
    fn joypad_wired_through_bus() {
        let mut bus = RomBus::new(vec![], RamBus::new());
        assert_eq!(bus.read(0xFF00), 0xCF); // reset: select 0, both groups selected, nothing pressed
        bus.write(0xFF00, 0x20); // d-pad selected
        assert_eq!(bus.read(0xFF00), 0xEF); // 0xC0 | 0x20 | 0x0F
        bus.write(0xFF00, 0x10); // buttons selected
        assert_eq!(bus.read(0xFF00), 0xDF); // 0xC0 | 0x10 | 0x0F
    }

    #[test]
    fn set_keys_through_bus() {
        let mut bus = RomBus::new(vec![], RamBus::new());
        bus.write(0xFF00, 0x20); // d-pad selected (bit 4 low)
        bus.set_keys(crate::joypad::DPAD_UP | crate::joypad::DPAD_LEFT, 0);
        assert_eq!(bus.read(0xFF00), 0xE5); // 0xC0 | 0x20 | ~0x0A & 0x0F
        bus.set_keys(0, crate::joypad::BTN_START); // buttons not selected: both masks drop out
        assert_eq!(bus.read(0xFF00), 0xEF); // 0xC0 | 0x20 | 0x0F
    }

    #[test]
    fn cart_reads_banked_via_bus() {
        // Fake 2-bank ROM (32 KiB): every byte equals its bank number.
        let rom: Vec<u8> = (0..2).flat_map(|b| vec![b as u8; 0x4000]).collect();
        let mut bus = RomBus::new(rom, RamBus::new());
        // Boot: the switchable window serves bank 1 (low bits 0 select bank 1).
        assert_eq!(bus.read(0x4000), 1);
        assert_eq!(bus.read(0x0100), 0); // fixed window stays bank 0
        bus.write(0x2000, 1);
        assert_eq!(bus.read(0x7FFF), 1); // same bank, other offset
        bus.write(0x2000, 2); // bank 2 is past the end of a 32 KiB ROM
        assert_eq!(bus.read(0x4000), 0xFF);
    }

    #[test]
    fn memory_map_regions() {
        let mut bus = RomBus::new(vec![], RamBus::new());
        bus.write(0x8000, 0xAB); // VRAM kept
        assert_eq!(bus.read(0x8000), 0xAB);
        bus.write(0x9FFF, 0xCD);
        assert_eq!(bus.read(0x9FFF), 0xCD);
        bus.write(0xFF80, 0x55); // HRAM kept
        assert_eq!(bus.read(0xFF80), 0x55);
        bus.write(0xFF10, 0x42); // unhandled IO: dropped
        assert_eq!(bus.read(0xFF10), 0xFF);
    }

    #[test]
    fn stub_region() {
        let mut bus = RamBus::new();
        assert_eq!(bus.read(0xFD80), 0xFF); // stubbed region reads 0xFF
        bus.write(0xFD80, 0x55); // dropped, no panic
        assert_eq!(bus.read(0xC000), 0x00); // RAM untouched
    }
}
