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
}
