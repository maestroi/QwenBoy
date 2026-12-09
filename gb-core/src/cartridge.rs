/// Parsed cartridge header — the fixed fields every Game Boy ROM image carries.
pub struct Header {
    pub title: String,
    pub cart_type: u8,
    pub rom_size: u32,
    pub ram_size: u32,
    pub entry_point: u16,
}

impl Header {
    /// Parse the header fields of a ROM image; out-of-range bytes read as 0.
    pub fn parse(rom: &[u8]) -> Self {
        let get = |addr: usize| rom.get(addr).copied().unwrap_or(0);
        let title_bytes = rom.get(0x134..0x144).unwrap_or(&[]);
        let title_end = title_bytes
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(title_bytes.len());
        Self {
            title: String::from_utf8_lossy(&title_bytes[..title_end]).into_owned(),
            cart_type: get(0x147),
            rom_size: 32_768u32 << get(0x148).min(6),
            ram_size: match get(0x149) {
                1 => 2_048,
                2 => 8_192,
                3 => 32_768,
                _ => 0,
            },
            // The header has no entry-point field: the DMG always boots at 0x0100.
            entry_point: 0x0100,
        }
    }
}

/// MBC1 bank registers, decoded from writes to the 0x0000–0x5FFF window.
#[derive(Default)]
pub struct Mbc1 {
    /// 0x0000–0x1FFF: 0x0A enables RAM, anything else disables it.
    pub ram_enabled: bool,
    /// 0x2000–0x3FFF: low 5 bits of the ROM bank (0 selects bank 1, see mapping).
    pub rom_bank_low: u8,
    /// 0x4000–0x5FFF: upper 2 bits of the ROM/RAM bank select.
    pub ram_bank_high: u8,
}

impl Mbc1 {
    /// Decode one cartridge-window write; addresses outside 0x0000–0x5FFF are ignored.
    pub fn write(&mut self, addr: u16, val: u8) {
        match addr {
            0x0000..=0x1FFF => self.ram_enabled = val & 0x0F == 0x0A,
            0x2000..=0x3FFF => self.rom_bank_low = val & 0x1F,
            0x4000..=0x5FFF => self.ram_bank_high = val & 0x03,
            _ => {}
        }
    }

    /// Map a ROM read through the bank registers; out-of-range reads as 0xFF.
    /// RAM mode (ram_bank_high != 0) is ignored here — flagged for a later increment.
    pub fn read(&self, addr: u16, rom: &[u8]) -> u8 {
        match addr {
            0x0000..=0x3FFF => rom.get(addr as usize).copied().unwrap_or(0xFF),
            0x4000..=0x7FFF => {
                let bank = (self.rom_bank_low as u16) | ((self.ram_bank_high as u16) << 5);
                // Bank 0 is not selectable in the switchable window: 0 selects bank 1.
                let bank = if bank == 0 { 1 } else { bank };
                // Widen before shifting: bank << 14 overflows u16 for bank >= 4.
                rom.get((bank as usize) << 14 | (addr as usize & 0x3FFF))
                    .copied()
                    .unwrap_or(0xFF)
            }
            _ => 0xFF,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_synthetic_header() {
        let mut rom = vec![0; 0x150];
        rom[0x134..0x139].copy_from_slice(b"TEST!");
        rom[0x147] = 0x13; // MBC1 + RAM + BATTERY
        rom[0x148] = 0x01; // 64 KiB
        rom[0x149] = 0x03; // 32 KiB RAM
        let h = Header::parse(&rom);
        assert_eq!(h.title, "TEST!");
        assert_eq!(h.cart_type, 0x13);
        assert_eq!(h.rom_size, 65_536);
        assert_eq!(h.ram_size, 32_768);
        assert_eq!(h.entry_point, 0x0100);
    }

    #[test]
    fn header_edge_cases() {
        // Title stops at the first NUL; garbage size bytes clamp without panicking.
        let mut rom = vec![0; 0x150];
        rom[0x134..0x138].copy_from_slice(b"ABCD");
        rom[0x138] = 0;
        rom[0x139..0x13E].copy_from_slice(b"EFGHI");
        rom[0x148] = 0xFF;
        rom[0x149] = 0xFF;
        let h = Header::parse(&rom);
        assert_eq!(h.title, "ABCD");
        assert_eq!(h.rom_size, 32_768u32 << 6);
        assert_eq!(h.ram_size, 0);
        // Truncated ROM: everything defaults, no panic (size byte 0 = 32 KiB).
        let h = Header::parse(&[]);
        assert_eq!(h.title, "");
        assert_eq!(h.cart_type, 0);
        assert_eq!(h.rom_size, 32_768);
        assert_eq!(h.ram_size, 0);
    }

    #[test]
    fn mbc1_write_decode() {
        let mut mbc = Mbc1::default();
        // RAM enable: only 0x0A in the low nibble turns RAM on.
        mbc.write(0x0000, 0x00);
        assert!(!mbc.ram_enabled);
        mbc.write(0x1FFF, 0x0A);
        assert!(mbc.ram_enabled);
        mbc.write(0x0000, 0x0B);
        assert!(!mbc.ram_enabled);

        // ROM bank low bits: high bits ignored, 0x00 legal (maps to bank 1).
        mbc.write(0x2000, 0x00);
        assert_eq!(mbc.rom_bank_low, 0);
        mbc.write(0x3FFF, 0xFF);
        assert_eq!(mbc.rom_bank_low, 0x1F);
        mbc.write(0x2000, 0x41);
        assert_eq!(mbc.rom_bank_low, 0x01);

        // RAM/ROM bank high bits: only 2 bits kept.
        mbc.write(0x4000, 0x00);
        assert_eq!(mbc.ram_bank_high, 0);
        mbc.write(0x5FFF, 0xFF);
        assert_eq!(mbc.ram_bank_high, 0x03);
        mbc.write(0x4000, 0x04);
        assert_eq!(mbc.ram_bank_high, 0x00);

        // Writes outside the window change nothing.
        mbc.write(0x0000, 0x0A);
        mbc.write(0x6000, 0x0F);
        mbc.write(0x7FFF, 0x1F);
        assert!(mbc.ram_enabled);
        assert_eq!(mbc.rom_bank_low, 0x01);
        assert_eq!(mbc.ram_bank_high, 0x00);
    }

    #[test]
    fn mbc1_bank_switching() {
        // Fake 4-bank ROM: 4 × 16 KiB, every byte equals its bank number.
        let rom: Vec<u8> = (0..4).flat_map(|b| vec![b as u8; 0x4000]).collect();
        let mut mbc = Mbc1::default();

        // Boot: rom_bank_low=0 maps to bank 1 — bank 0's bytes must NOT come back.
        assert_eq!(mbc.read(0x4000, &rom), 1);

        // Switchable bank 2: same bank at different offsets in the window.
        mbc.write(0x2000, 2);
        assert_eq!(mbc.read(0x4000, &rom), 2);
        assert_eq!(mbc.read(0x6000, &rom), 2);

        // Fixed window stays bank 0 even with bank 2 selected.
        assert_eq!(mbc.read(0x0100, &rom), 0);
        assert_eq!(mbc.read(0x3FFF, &rom), 0);

        // RAM-mode high bits: bank 2 | 1<<5 = 34 is OOB → 0xFF.
        mbc.write(0x4000, 1);
        assert_eq!(mbc.read(0x4000, &rom), 0xFF);
    }
}
