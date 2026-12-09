use crate::apu::Apu;
use crate::cartridge::Mbc1;
use crate::interrupts::{Interrupts, IF_TIMER};
use crate::joypad::Joypad;
use crate::ppu::Ppu;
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
    /// Render one frame into the PPU frame buffer; no-op without a PPU.
    fn render(&mut self) {}
    /// The bus's PPU, if it has one.
    fn ppu(&self) -> Option<&Ppu> {
        None
    }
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
/// joypad at 0xFF00, timer at 0xFF04–0xFF07, APU at 0xFF10–0xFF2F, PPU registers at 0xFF40–0xFF4B
/// and OAM at 0xFE00–0xFE9F, everything else delegates to RamBus.
pub struct RomBus {
    rom: Vec<u8>,
    ram: RamBus,
    joypad: Joypad,
    timer: Timer,
    mbc: Mbc1,
    interrupts: Interrupts,
    ppu: Ppu,
    apu: Apu,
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
            ppu: Ppu::default(),
            apu: Apu::default(),
        }
    }

    /// PPU IO registers 0xFF40–0xFF4B; unassigned gaps (0xFF46 DMA, 0xFF4E–4F)
    /// read floating-bus 0xFF and drop writes, like the rest of IO.
    fn ppu_reg_read(&self, addr: u16) -> u8 {
        match addr {
            0xFF40 => self.ppu.lcdc,
            0xFF41 => self.ppu.stat,
            0xFF42 => self.ppu.scy,
            0xFF43 => self.ppu.scx,
            0xFF44 => self.ppu.ly,
            0xFF45 => self.ppu.lyc,
            0xFF47 => self.ppu.bgp,
            0xFF48 => self.ppu.obp0,
            0xFF49 => self.ppu.obp1,
            0xFF4A => self.ppu.wy,
            0xFF4B => self.ppu.wx,
            _ => 0xFF, // 0xFF46 DMA, 0xFF4E–4F: unimplemented
        }
    }

    fn ppu_reg_write(&mut self, addr: u16, val: u8) {
        match addr {
            0xFF40 => self.ppu.lcdc = val,
            0xFF41 => self.ppu.stat = val,
            0xFF42 => self.ppu.scy = val,
            0xFF43 => self.ppu.scx = val,
            0xFF44 => self.ppu.ly = val,
            0xFF45 => self.ppu.lyc = val,
            0xFF47 => self.ppu.bgp = val,
            0xFF48 => self.ppu.obp0 = val,
            0xFF49 => self.ppu.obp1 = val,
            0xFF4A => self.ppu.wy = val,
            0xFF4B => self.ppu.wx = val,
            _ => {}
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
            0xFF40..=0xFF4B => self.ppu_reg_read(addr),
            0xFE00..=0xFE9F => self.ppu.oam[(addr.wrapping_sub(0xFE00)) as usize],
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
            0xFF10..=0xFF2F => self.apu.write(addr, val),
            0xFF0F => self.interrupts.iflags = val & 0x1F,
            0xFFFF => self.interrupts.ienable = val & 0x1F,
            0xFF40..=0xFF4B => self.ppu_reg_write(addr, val),
            0xFE00..=0xFE9F => self.ppu.oam[(addr.wrapping_sub(0xFE00)) as usize] = val,
            _ => self.ram.write(addr, val),
        }
    }

    fn tick(&mut self, cycles: u32) {
        self.timer.tick(cycles);
        for _ in 0..cycles {
            self.ppu.tick(); // one dot per cycle: LY/mode advance with the CPU
        }
        if self.timer.overflow {
            self.timer.overflow = false; // consumed: raise the IF timer bit
            self.interrupts.iflags |= IF_TIMER;
        }
    }

    fn render(&mut self) {
        let oam = self.ppu.oam; // copy: closures below borrow `ram`, not `self`
        let ram = &self.ram;
        self.ppu.render_bg(|a| ram.read(a));
        self.ppu.render_sprites(&oam, |a| ram.read(a));
    }

    fn ppu(&self) -> Option<&Ppu> {
        Some(&self.ppu)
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
    fn apu_registers_wired_through_bus() {
        let mut bus = RomBus::new(vec![], RamBus::new());
        bus.write(0xFF11, 0x3F); // NR11: length data 63
        bus.write(0xFF12, 0x17); // NR12: rate 1, sweep up, initial volume 7
        bus.write(0xFF13, 0x34); // NR13: freq low byte
        bus.write(0xFF14, 0x82); // NR14: trigger + freq high bits 2
        assert_eq!(bus.apu.ch1.length, 0x3F);
        assert_eq!(bus.apu.ch1.volume, 0x17);
        assert_eq!(bus.apu.ch1.freq, 0x234); // low 0x34 | high 2 << 8
        assert!(bus.apu.ch1.active()); // trigger loaded length: 64 - 63 = 1 tick
        assert_eq!(bus.apu.ch1.env_volume, 7); // envelope reloaded on trigger
        bus.write(0xFF18, 0x01); // NR23: ch2 freq low
        assert_eq!(bus.apu.ch2.freq, 1);
        bus.write(0xFF19, 0x80); // NR24: trigger ch2 only
        assert!(bus.apu.ch2.active());
        assert_eq!(bus.apu.sample(), -7); // ch1 vol 7 (level low), ch2 muted (vol 0)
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
    fn ppu_wired_through_bus() {
        let mut bus = RomBus::new(vec![], RamBus::new());
        // LCDC: LCD on (bit 7), unsigned tiles (bit 3 → 0x8000), BG on (bit 0);
        // BG map stays 0x9800 (bit 4 clear — this codebase's bit layout, not Pandocs').
        bus.write(0xFF40, 0x89);
        bus.write(0xFF47, 0xE4); // BGP: colour 1 = light grey (170)
        bus.write(0x8000, 0x55); // tile 0 hi byte: pixels 0–3 = colour 1
        bus.write(0x9800, 0x00); // map entry 0 -> tile 0
        bus.write(0xFE00, 0x7B); // one OAM byte
        bus.render();
        // Old code: IO/OAM writes dropped -> LCDC 0 -> solid white 255.
        assert_eq!(bus.ppu().unwrap().frame[0], [170, 170, 170]); // BGP colour 1
        assert_eq!(bus.read(0xFE00), 0x7B); // OAM round-trips through the bus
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
