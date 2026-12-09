/// DMG PPU: registers, LCDC decode, 160×144 RGB frame buffer.
/// Rendering (tiles, palettes, sprites) is layered on top in later increments.
pub type Rgb = [u8; 3];
pub const WIDTH: usize = 160;
pub const HEIGHT: usize = 144;
pub const DOTS_PER_LINE: u16 = 456;
pub const VBLANK_LINES: u8 = 10;
/// STAT mode values: 0 vblank, 1 pixel, 2 OAM, 3 pixel transfer (VRAM fetch).
pub const MODE_VBLANK: u8 = 0;
pub const MODE_PIXEL: u8 = 1;
pub const MODE_OAM: u8 = 2;
pub const MODE_PIXEL_TRANSFER: u8 = 3;

pub struct Ppu {
    // PPU registers (IO 0xFF40–0xFF4B)
    pub lcdc: u8,        // 0xFF40 LCD control
    pub stat: u8,        // 0xFF41 status / mode
    pub scy: u8,         // 0xFF42 scroll Y
    pub scx: u8,         // 0xFF43 scroll X
    pub ly: u8,          // 0xFF44 current scanline
    pub dot: u16,        // dots into the current scanline (drives the STAT machine)
    pub mode: u8,        // STAT bits 0–1
    pub lyc: u8,         // 0xFF45 LYC compare
    pub wy: u8,          // 0xFF4A window Y
    pub wx: u8,          // 0xFF4B window X
    pub wly: u8,         // internal window line counter (not an IO register)
    pub bgp: u8,         // 0xFF47 BG palette
    pub obp0: u8,        // 0xFF48 OBJ palette 0
    pub obp1: u8,        // 0xFF49 OBJ palette 1
    pub oam: [u8; 0xA0], // sprite attribute memory (IO 0xFE00–0xFE9F)
    pub frame: Vec<Rgb>,
    pub bg_index: Vec<u8>, // BG/window colour index per pixel (OBJ priority)
}

impl Default for Ppu {
    fn default() -> Self {
        Self {
            lcdc: 0,
            stat: 0,
            scy: 0,
            scx: 0,
            ly: 0,
            dot: 0,
            mode: MODE_OAM,
            lyc: 0,
            wy: 0,
            wx: 0,
            wly: 0,
            bgp: 0,
            obp0: 0,
            obp1: 0,
            oam: [0; 0xA0],
            frame: vec![[0, 0, 0]; WIDTH * HEIGHT],
            bg_index: vec![0; WIDTH * HEIGHT],
        }
    }
}

impl Ppu {
    /// Advance one dot: modes cycle 2 (OAM) → 3 (pixel transfer) → 1, and the
    /// last 10 lines are vblank (mode 0). STAT bits 0–1 track the mode.
    pub fn tick(&mut self) {
        self.dot = (self.dot + 1) % DOTS_PER_LINE;
        if self.dot == 0 {
            self.ly = if self.ly + 1 >= HEIGHT as u8 + VBLANK_LINES {
                0
            } else {
                self.ly + 1
            };
        }
        self.mode = if self.ly >= HEIGHT as u8 {
            MODE_VBLANK
        } else if self.dot < 80 {
            MODE_OAM
        } else if self.dot < 160 {
            MODE_PIXEL_TRANSFER
        } else {
            MODE_PIXEL
        };
        self.stat = (self.stat & 0xFC) | self.mode;
    }
    // LCDC bit decode (bit 7..0)
    pub fn lcd_on(&self) -> bool {
        self.lcdc & 0x80 != 0
    }
    pub fn window_map_9c00(&self) -> bool {
        self.lcdc & 0x40 != 0
    }
    pub fn window_enable(&self) -> bool {
        self.lcdc & 0x20 != 0
    }
    pub fn bg_map_9c00(&self) -> bool {
        self.lcdc & 0x10 != 0
    }
    /// Bit 3: 0 = signed tile indices (0x8800 method), 1 = unsigned 0x8000–0x8FFF.
    pub fn bg_unsigned_tiles(&self) -> bool {
        self.lcdc & 0x08 != 0
    }
    pub fn obj_8x16(&self) -> bool {
        self.lcdc & 0x04 != 0
    }
    pub fn obj_enable(&self) -> bool {
        self.lcdc & 0x02 != 0
    }
    /// Bit 0: BG & window enable (DMG).
    pub fn bg_enable(&self) -> bool {
        self.lcdc & 0x01 != 0
    }

    pub fn pixel(&self, x: usize, y: usize) -> Rgb {
        self.frame[y * WIDTH + x]
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, rgb: Rgb) {
        self.frame[y * WIDTH + x] = rgb;
    }

    /// DMG palette: 2 bits per entry; 0 white, 1 light grey, 2 dark grey, 3 black.
    pub fn palette_color(&self, bgp: u8, idx: u8) -> Rgb {
        match (bgp >> (idx * 2)) & 0x03 {
            0 => [255, 255, 255],
            1 => [170, 170, 170],
            2 => [85, 85, 85],
            _ => [0, 0, 0],
        }
    }

    /// Address of tile `tile_idx` row `row` (2 bytes). LCDC bit 4: 0 = signed
    /// (0x9000 + idx*16, tiles 128–255 land at 0x8800–0x8FFF), 1 = unsigned
    /// (0x8000 + idx*16).
    pub fn tile_row_addr(&self, tile_idx: u8, row: u8) -> u16 {
        let base = if self.bg_unsigned_tiles() {
            0x8000u16 + u16::from(tile_idx) * 16
        } else {
            0x9000u16.wrapping_add((i16::from(tile_idx as i8) * 16) as u16)
        };
        base + u16::from(row) * 2
    }

    /// Fetch one tile row as 8 colour indices (x=0 is bit 15 of the hi byte).
    pub fn fetch_tile_row(&self, tile_idx: u8, row: u8, read: impl Fn(u16) -> u8) -> [u8; 8] {
        let addr = self.tile_row_addr(tile_idx, row);
        let row16 = ((read(addr) as u16) << 8) | read(addr.wrapping_add(1)) as u16;
        self.fetch_row_bits(row16)
    }

    /// Decode 8 colour indices from a tile-row hi/lo pair (x=0 is bit 15).
    fn fetch_row_bits(&self, row16: u16) -> [u8; 8] {
        let mut pixels = [0u8; 8];
        for (x, px) in pixels.iter_mut().enumerate() {
            *px = ((row16 >> (14 - 2 * x)) & 3) as u8;
        }
        pixels
    }

    /// Minimal render pass: fill the whole frame with BG colour 0 via BGP.
    pub fn render_solid_bgp(&mut self) {
        let rgb = self.palette_color(self.bgp, 0);
        for px in self.frame.iter_mut() {
            *px = rgb;
        }
    }

    /// BG layer: 32×32 tilemap (LCDC bit 4: 0 = 0x9800, 1 = 0x9C00) indexes
    /// tiles fetched through `read`; SCX/SCY scroll the map, each pixel goes
    /// through BGP. LCDC bit 0 clear = BG off (DMG: white). When LCDC bit 5
    /// (window enable) is set and `ly >= wy`, the window replaces BG for
    /// `x >= wx - 7`, using its own map (bit 6) and the internal `wly` counter,
    /// which increments once per line the window was rendered.
    pub fn render_bg(&mut self, read: impl Fn(u16) -> u8) {
        if !self.bg_enable() {
            for px in self.frame.iter_mut() {
                *px = [255, 255, 255];
            }
            self.bg_index.fill(0);
            return;
        }
        let map_base = if self.bg_map_9c00() {
            0x9C00u16
        } else {
            0x9800u16
        };
        let win_base = if self.window_map_9c00() {
            0x9C00u16
        } else {
            0x9800u16
        };
        // WX includes a 7px offset: WX=7 → window starts at screen x=0.
        let win_x_start = self.wx.saturating_sub(7) as usize;
        for y in 0..HEIGHT {
            let window_line = self.window_enable() && y as u8 >= self.wy;
            for x in 0..WIDTH {
                let (base, map_y, map_x) = if window_line && x >= win_x_start {
                    (win_base, self.wly as u16, (x - win_x_start) as u16)
                } else {
                    (
                        map_base,
                        (y as u16 + u16::from(self.scy)) & 255,
                        (x as u16 + u16::from(self.scx)) & 255,
                    )
                };
                let entry = base + (map_y / 8) * 32 + (map_x / 8);
                let pixels = self.fetch_tile_row(read(entry), (map_y % 8) as u8, &read);
                let ci = pixels[(map_x % 8) as usize];
                self.bg_index[y * WIDTH + x] = ci;
                self.set_pixel(x, y, self.palette_color(self.bgp, ci));
            }
            if window_line && win_x_start < WIDTH {
                self.wly = self.wly.wrapping_add(1);
            }
        }
    }

    /// Scan OAM (4-byte entries: Y, X, tile, flags) for sprites whose 8px
    /// height covers `line` (DMG: top edge at Y-16). Returns sprite indices
    /// in OAM order; the 11th+ sprite on a line is dropped. Height is 8 or 16
    /// depending on LCDC bit 2 (`obj_8x16`).
    pub fn obj_scan_line(&self, line: u8, oam: &[u8]) -> Vec<u8> {
        let height = if self.obj_8x16() { 16 } else { 8 };
        let mut found = Vec::new();
        for (i, entry) in oam.chunks(4).enumerate() {
            if found.len() == 10 {
                break;
            }
            let top = entry[0].wrapping_sub(16);
            if line.wrapping_sub(top) < height {
                found.push(i as u8);
            }
        }
        found
    }

    /// OBJ layer: per scanline, scan OAM (≤10 sprites) and draw each 8×8 or
    /// 8×16 sprite (LCDC bit 2) over the frame buffer — colour index 0 is
    /// transparent. Sprites always use unsigned tile addressing (0x8000 base,
    /// LCDC bit 4 ignored). OAM flags bit 5 X-flips the row, bit 4 selects
    /// OBP1 instead of OBP0, bit 7 puts the sprite behind BG/window colour
    /// indices 1–3 (colour 0 BG always shows the sprite).
    pub fn render_sprites(&mut self, oam: &[u8], read: impl Fn(u16) -> u8) {
        if !self.obj_enable() {
            return;
        }
        for y in 0..HEIGHT {
            for idx in self.obj_scan_line(y as u8, oam).into_iter().rev() {
                let base = idx as usize * 4;
                let entry = &oam[base..base + 4];
                let row = (y as u16 + 16).wrapping_sub(u16::from(entry[0])) as u8;
                let sx = entry[1] as i16 - 8; // screen x of the sprite's left edge
                                              // 8×16: tile's low bit ignored; rows 8..15 come from tile+1.
                let (tile, row_in_tile) = if self.obj_8x16() {
                    (
                        u16::from(entry[2]) & 0xFE | u16::from(row >= 8),
                        u16::from(row & 7),
                    )
                } else {
                    (u16::from(entry[2]), u16::from(row))
                };
                let addr = 0x8000u16 + tile * 16 + row_in_tile * 2;
                let row16 = ((read(addr) as u16) << 8) | read(addr.wrapping_add(1)) as u16;
                let bits = self.fetch_row_bits(row16);
                let pal = if entry[3] & 0x10 != 0 {
                    self.obp1
                } else {
                    self.obp0
                };
                for col in 0..8usize {
                    // OAM flags bit 5: X-flip mirrors the row within the sprite.
                    let ci = if entry[3] & 0x20 != 0 {
                        bits[7 - col]
                    } else {
                        bits[col]
                    };
                    let px = sx + col as i16;
                    // OAM flags bit 7: hide behind BG/window colour indices 1–3.
                    let behind_bg = entry[3] & 0x80 != 0
                        && px >= 0
                        && (px as usize) < WIDTH
                        && self.bg_index[y * WIDTH + px as usize] != 0;
                    if ci != 0 && px >= 0 && px < WIDTH as i16 && !behind_bg {
                        self.set_pixel(px as usize, y, self.palette_color(pal, ci));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lcdc_decode() {
        // 0x91 = 1001_0001: LCD on, BG map 0x9C00, bit 0 set; window/tiles/obj off
        let ppu = Ppu {
            lcdc: 0x91,
            ..Default::default()
        };
        assert!(ppu.lcd_on());
        assert!(ppu.bg_map_9c00());
        assert!(ppu.bg_enable());
        assert!(!ppu.window_enable());
        assert!(!ppu.bg_unsigned_tiles());
        assert!(!ppu.obj_enable());
        assert!(!ppu.obj_8x16());
        assert!(!ppu.window_map_9c00());
        let ppu = Ppu {
            lcdc: 0xFF, // every LCDC bit set
            ..Default::default()
        };
        assert!(
            ppu.lcd_on()
                && ppu.window_map_9c00()
                && ppu.window_enable()
                && ppu.bg_map_9c00()
                && ppu.bg_unsigned_tiles()
                && ppu.obj_8x16()
                && ppu.obj_enable()
                && ppu.bg_enable()
        );
        let ppu = Ppu::default();
        assert!(!ppu.lcd_on());
    }

    #[test]
    fn stat_mode_machine() {
        let mut ppu = Ppu::default();
        assert_eq!((ppu.ly, ppu.dot, ppu.mode), (0, 0, MODE_OAM));
        for _ in 0..79 {
            ppu.tick();
        }
        assert_eq!((ppu.dot, ppu.mode), (79, MODE_OAM));
        ppu.tick(); // dot 80: OAM scan done
        assert_eq!((ppu.dot, ppu.mode), (80, MODE_PIXEL_TRANSFER));
        for _ in 0..80 {
            ppu.tick();
        }
        assert_eq!((ppu.dot, ppu.mode), (160, MODE_PIXEL));
        for _ in 0..(DOTS_PER_LINE - 160) {
            ppu.tick(); // line boundary -> next scanline, OAM again
        }
        assert_eq!((ppu.ly, ppu.dot, ppu.mode), (1, 0, MODE_OAM));
        assert_eq!(ppu.stat & 0x03, MODE_OAM);

        // End of the visible screen: mode 0 for the 10 vblank lines, then wrap.
        for _ in 0..((HEIGHT as u16 - 1) * DOTS_PER_LINE) {
            ppu.tick();
        }
        assert_eq!((ppu.ly, ppu.mode), (HEIGHT as u8, MODE_VBLANK));
        for _ in 0..(VBLANK_LINES as usize * DOTS_PER_LINE as usize) {
            ppu.tick();
        }
        assert_eq!((ppu.ly, ppu.dot, ppu.mode), (0, 0, MODE_OAM));
    }

    #[test]
    fn render_solid_bgp() {
        let mut ppu = Ppu {
            bgp: 0b11_10_01_00, // entry 0 = white
            ..Default::default()
        };
        ppu.render_solid_bgp();
        assert!(ppu.frame.iter().all(|px| *px == [255, 255, 255]));
        let mut ppu = Ppu {
            bgp: 0b00_00_00_11, // entry 0 = black
            ..Default::default()
        };
        ppu.render_solid_bgp();
        assert!(ppu.frame.iter().all(|px| *px == [0, 0, 0]));
    }

    #[test]
    fn tile_fetch_signed_unsigned() {
        let mut vram = vec![0u8; 0x1800]; // 0x8000..0x97FF
                                          // Unsigned tile 1 row 0 @0x8010: hi 0b11_10_01_00 -> pixels 3,2,1,0
        vram[0x10] = 0b11_10_01_00;
        // Signed tile 0x80 (-128) row 7 @0x9000-0x800+14=0x880E: hi 0xFF -> 3,3,3,3
        vram[0x080E] = 0xFF;
        let read = |addr: u16| vram[(addr - 0x8000) as usize];

        let unsigned = Ppu {
            lcdc: 0x08, // bit 4 set: unsigned 0x8000 addressing
            ..Default::default()
        };
        assert_eq!(unsigned.tile_row_addr(1, 0), 0x8010);
        assert_eq!(unsigned.tile_row_addr(0xFF, 7), 0x8FFE);
        assert_eq!(
            unsigned.fetch_tile_row(1, 0, read),
            [3, 2, 1, 0, 0, 0, 0, 0]
        );

        let signed = Ppu {
            lcdc: 0x00, // bit 4 clear: signed 0x9000 addressing
            ..Default::default()
        };
        assert_eq!(signed.tile_row_addr(0, 0), 0x9000);
        assert_eq!(signed.tile_row_addr(0x7F, 7), 0x97FE);
        assert_eq!(signed.tile_row_addr(0x80, 7), 0x880E);
        assert_eq!(signed.tile_row_addr(0xFF, 0), 0x8FF0);
        assert_eq!(
            signed.fetch_tile_row(0x80, 7, read),
            [3, 3, 3, 3, 0, 0, 0, 0]
        );
    }

    #[test]
    fn render_bg_tilemap() {
        let mut vram = vec![0u8; 0x2000]; // 0x8000..0x9FFF
                                          // Tile 1 @0x8010 row 0: pixels 3,2,1,0,3,2,1,0
        vram[0x10] = 0b11_10_01_00;
        vram[0x11] = 0b11_10_01_00;
        // Map @0x9800: top-left tile = 1, rest blank (tile 0 = all zeros)
        vram[0x1800] = 1;
        // Map select test: LCDC bit 3 → 0x9C00 map; tile 2 row 0 all colour 3
        vram[0x1C00] = 2; // 0x9C00 entry 0
        vram[0x20] = 0xFF; // tile 2 @0x8020 row 0: both bytes 0xFF -> all colour 3
        vram[0x21] = 0xFF;
        let read = |addr: u16| vram[(addr - 0x8000) as usize];

        let mut ppu = Ppu {
            lcdc: 0x09,         // unsigned tiles, map @0x9800, BG enabled
            bgp: 0b11_10_01_00, // 0 white, 1 grey, 2 dark, 3 black
            ..Default::default()
        };
        ppu.render_bg(read);
        assert_eq!(ppu.pixel(0, 0), [0, 0, 0]); // colour 3
        assert_eq!(ppu.pixel(1, 0), [85, 85, 85]); // colour 2
        assert_eq!(ppu.pixel(2, 0), [170, 170, 170]); // colour 1
        assert_eq!(ppu.pixel(3, 0), [255, 255, 255]); // colour 0
        assert_eq!(ppu.pixel(4, 0), [0, 0, 0]);
        assert_eq!(ppu.pixel(8, 0), [255, 255, 255]); // tile 0: blank
        assert_eq!(ppu.pixel(0, 8), [255, 255, 255]); // map row 1: blank

        // Second render must use the 0x9C00 map, not the 0x9800 one
        let mut ppu = Ppu {
            lcdc: 0x19,
            bgp: 0b11_10_01_00,
            ..Default::default()
        };
        ppu.render_bg(read);
        assert_eq!(ppu.pixel(7, 0), [0, 0, 0]); // 0x9C00 map used (0x9800 would be white)
    }

    #[test]
    fn render_bg_scroll_bgp() {
        let mut vram = vec![0u8; 0x2000];
        // Tile 1 @0x8010 row 0: colour 3 at pixels 0 and 4, rest colour 0
        vram[0x10] = 0b11_00_00_00;
        vram[0x11] = 0b11_00_00_00;
        vram[0x1800] = 1; // map @0x9800 entry 0
        vram[0x1820] = 1; // map row 1, col 0 — for the SCY=1 case
        let read = |addr: u16| vram[(addr - 0x8000) as usize];

        // No scroll: tile pixel 0 (colour 3 → BGP e3 = black) at (0,0)
        let mut ppu = Ppu {
            lcdc: 0x09,
            bgp: 0b11_00_01_00,
            ..Default::default()
        };
        ppu.render_bg(read);
        assert_eq!(ppu.pixel(0, 0), [0, 0, 0]);
        assert_eq!(ppu.pixel(1, 0), [255, 255, 255]);

        // SCX=1: screen x=0 shows tile pixel 1 (colour 0), x=3 shows pixel 4 (colour 3)
        let mut ppu = Ppu {
            lcdc: 0x09,
            scx: 1,
            bgp: 0b11_00_01_00,
            ..Default::default()
        };
        ppu.render_bg(read);
        assert_eq!(ppu.pixel(0, 0), [255, 255, 255]);
        assert_eq!(ppu.pixel(3, 0), [0, 0, 0]);

        // SCY=1: screen y=7 lands on tile row 0; y=0 on blank row 1
        let mut ppu = Ppu {
            lcdc: 0x09,
            scy: 1,
            bgp: 0b11_00_01_00,
            ..Default::default()
        };
        ppu.render_bg(read);
        assert_eq!(ppu.pixel(0, 7), [0, 0, 0]);
        assert_eq!(ppu.pixel(0, 0), [255, 255, 255]);

        // BGP all-zero: every colour maps to white
        let mut ppu = Ppu {
            lcdc: 0x09,
            bgp: 0b00_00_00_00,
            ..Default::default()
        };
        ppu.render_bg(read);
        assert_eq!(ppu.pixel(0, 0), [255, 255, 255]);

        // LCDC bit 0 clear: BG off → frame white despite map content
        let mut ppu = Ppu {
            lcdc: 0x08,
            bgp: 0b11_00_01_00,
            ..Default::default()
        };
        ppu.render_bg(read);
        assert_eq!(ppu.pixel(0, 0), [255, 255, 255]);
    }

    #[test]
    fn frame_buffer_rgb() {
        let mut ppu = Ppu::default();
        assert_eq!(ppu.frame.len(), WIDTH * HEIGHT);
        assert_eq!(ppu.pixel(0, 0), [0, 0, 0]);
        ppu.set_pixel(159, 143, [0x31, 0x83, 0x26]);
        assert_eq!(ppu.pixel(159, 143), [0x31, 0x83, 0x26]);
        assert_eq!(ppu.pixel(158, 143), [0, 0, 0]);
    }

    #[test]
    fn render_window() {
        // Fake VRAM: tile 1 = all colour 1 (0x55), tile 2 = all colour 2 (0xAA).
        // BG map @0x9800 all tile 1; window map @0x9C00 all tile 2.
        let mut vram = vec![0u8; 0x2000];
        for r in 0..8 {
            vram[0x10 + r * 2] = 0x55;
            vram[0x11 + r * 2] = 0x55;
            vram[0x20 + r * 2] = 0xAA;
            vram[0x21 + r * 2] = 0xAA;
        }
        for i in 0..1024 {
            vram[0x1800 + i] = 1; // BG map
            vram[0x1C00 + i] = 2; // window map
        }
        let read = |addr: u16| vram[(addr - 0x8000) as usize];
        // BGP 0xE4: colour 1 → grey 170, colour 2 → dark 85.
        // lcdc 0x69 = bit 6 window map 0x9C00 + bit 5 window enable + bit 3
        // unsigned tiles + bit 0 bg; wy=80, wx=87 → window from x=80.
        let mut ppu = Ppu {
            lcdc: 0x69,
            bgp: 0xE4,
            wy: 80,
            wx: 87,
            ..Default::default()
        };
        ppu.render_bg(read);
        assert_eq!(ppu.pixel(0, 0), [170, 170, 170]); // BG above window line
        assert_eq!(ppu.pixel(79, 80), [170, 170, 170]); // BG left of WX
        assert_eq!(ppu.pixel(80, 80), [85, 85, 85]); // window tile 2
        assert_eq!(ppu.pixel(159, 143), [85, 85, 85]);
        assert_eq!(ppu.wly, 64); // lines 80..=143 rendered the window
                                 // Window disabled: tile 2 map unused, counter stays 0.
        let mut ppu = Ppu {
            lcdc: 0x09,
            bgp: 0xE4,
            wy: 80,
            wx: 87,
            ..Default::default()
        };
        ppu.render_bg(read);
        assert_eq!(ppu.pixel(80, 80), [170, 170, 170]);
        assert_eq!(ppu.wly, 0);
    }

    #[test]
    fn obj_scan_line() {
        // 12 sprites all covering line 20 (Y=36 → top edge 20): only the
        // first 10 in OAM order survive.
        let mut oam = vec![0u8; 40 * 4];
        for i in 0..12 {
            oam[i * 4] = 36;
            oam[i * 4 + 1] = 8 + i as u8;
        }
        let ppu = Ppu::default();
        assert_eq!(ppu.obj_scan_line(20, &oam), (0..10).collect::<Vec<u8>>());
        // Line outside the sprite's 8px band (top 20 → lines 20..=27).
        assert!(ppu.obj_scan_line(19, &oam).is_empty());
        assert!(ppu.obj_scan_line(28, &oam).is_empty());
        // Y=0 → top 240, off-screen bottom: never scanned.
        oam.fill(0);
        assert!(ppu.obj_scan_line(0, &oam).is_empty());
    }

    #[test]
    fn render_sprites() {
        // Fake VRAM: tile 1 row 0 = x0 colour 0 (transparent), x1 colour 1;
        // row 1 = all colour 1 (0x55 = 0b01×4).
        let mut vram = vec![0u8; 0x2000];
        vram[0x10] = 0x10; // row 0 hi: 0b00_01_0000_0000
        vram[0x12..0x14].fill(0x55);
        let read = |addr: u16| vram[(addr - 0x8000) as usize];
        // Sprite 0 at (Y=26, X=28) → screen top-left (20, 10), tile 1.
        // Sprite 1 at X=4 → left edge off-screen at x=-4, cols 4..7 land at 0..3.
        let mut oam = vec![0u8; 40 * 4];
        oam[0] = 26;
        oam[1] = 28;
        oam[2] = 1;
        oam[4] = 26;
        oam[5] = 4;
        oam[6] = 1;
        let mut ppu = Ppu {
            lcdc: 0x02, // OBJ enable
            obp0: 0xE4, // colour 1 → grey 170
            ..Default::default()
        };
        ppu.render_sprites(&oam, read);
        // Colour 0 transparent: pixel left of the drawn ones stays black.
        assert_eq!(ppu.pixel(20, 10), [0, 0, 0]);
        assert_eq!(ppu.pixel(21, 10), [170, 170, 170]); // colour 1 via OBP0
        assert_eq!(ppu.pixel(20, 11), [170, 170, 170]); // row 1 all colour 1
        assert_eq!(ppu.pixel(27, 11), [170, 170, 170]);
        // Off-screen left: sprite 1's cols 4..7 wrap onto screen x 0..3.
        assert_eq!(ppu.pixel(0, 11), [170, 170, 170]);
        assert_eq!(ppu.pixel(4, 11), [0, 0, 0]);
        // OBJ disabled (lcdc bit 1 clear): nothing drawn.
        let mut off = Ppu::default();
        off.render_sprites(&oam, read);
        assert_eq!(off.pixel(21, 10), [0, 0, 0]);
        // DMG object-to-object priority: on overlap the lower OAM index wins.
        // Both use tile 1 row 1 (all colour 1); sprite 0 -> OBP0 (170), sprite 1
        // -> OBP1 (85). They overlap at x 20..23 on screen y 11.
        let mut oam_ov = vec![0u8; 40 * 4];
        oam_ov[0] = 26;
        oam_ov[1] = 28; // sprite 0, OBP0
        oam_ov[2] = 1;
        oam_ov[4] = 26;
        oam_ov[5] = 24; // sprite 1, OBP1
        oam_ov[6] = 1;
        oam_ov[7] = 0x10; // flags bit 4 -> OBP1
        let mut ov = Ppu {
            lcdc: 0x02,
            obp0: 0xE4, // colour 1 -> 170
            obp1: 0x1B, // colour 1 -> 85
            ..Default::default()
        };
        ov.render_sprites(&oam_ov, read);
        assert_eq!(ov.pixel(22, 11), [170, 170, 170]); // overlap: lower index (OBP0) wins
        assert_eq!(ov.pixel(17, 11), [85, 85, 85]); // sprite 1 only: still drawn via OBP1
        assert_eq!(ov.pixel(26, 11), [170, 170, 170]); // sprite 0 only
    }

    #[test]
    fn render_sprites_8x16() {
        // Fake VRAM: tile 2 (all colour 1, row16 0x5555), tile 3 (all colour 2,
        // row16 0xAAAA) — 16 bytes each, rows filled uniformly.
        let mut vram = vec![0u8; 0x2000];
        vram[0x20..0x30].fill(0x55);
        vram[0x30..0x40].fill(0xAA);
        let read = |addr: u16| vram[(addr - 0x8000) as usize];
        // Sprite Y=26, X=8, tile 3 → top edge (0, 10). 8×16 masks the tile to
        // 2 for rows 0..7 and uses tile 3 for rows 8..15.
        let mut oam = vec![0u8; 40 * 4];
        oam[0] = 26;
        oam[1] = 8;
        oam[2] = 3;
        let mut ppu = Ppu {
            lcdc: 0x06, // OBJ enable + 8×16
            obp0: 0xE4, // colour 1 → 170, colour 2 → 85
            ..Default::default()
        };
        ppu.render_sprites(&oam, read);
        // Rows 0..7 (screen y 10..17): top tile, colour 1.
        assert_eq!(ppu.pixel(0, 10), [170, 170, 170]);
        assert_eq!(ppu.pixel(7, 17), [170, 170, 170]);
        // Rows 8..15 (screen y 18..25): bottom tile, colour 2.
        assert_eq!(ppu.pixel(0, 18), [85, 85, 85]);
        assert_eq!(ppu.pixel(7, 25), [85, 85, 85]);
        // 16px band: line 26 is outside.
        assert_eq!(ppu.pixel(0, 26), [0, 0, 0]);
        // Same OAM in 8×8 mode uses tile 3 verbatim: colour 2 at rows 0..7.
        let mut plain = Ppu {
            lcdc: 0x02,
            obp0: 0xE4,
            ..Default::default()
        };
        plain.render_sprites(&oam, read);
        assert_eq!(plain.pixel(0, 10), [85, 85, 85]);
        assert_eq!(plain.pixel(0, 18), [0, 0, 0]);
    }

    #[test]
    fn render_sprites_x_flip() {
        // Tile 1 row 0: only pixel col 1 is colour 1 (hi 0x10). X-flip (OAM
        // flags bit 5) mirrors it to col 6. Sprite at (Y=26, X=28) → (20, 10).
        let mut vram = vec![0u8; 0x2000];
        vram[0x10] = 0x10;
        let read = |addr: u16| vram[(addr - 0x8000) as usize];
        let mut oam = vec![0u8; 4 * 4];
        oam[0] = 26;
        oam[1] = 28;
        oam[2] = 1;
        let mut plain = Ppu {
            lcdc: 0x02,
            obp0: 0xE4,
            ..Default::default()
        };
        plain.render_sprites(&oam, read);
        assert_eq!(plain.pixel(21, 10), [170, 170, 170]);
        assert_eq!(plain.pixel(26, 10), [0, 0, 0]);
        oam[3] = 0x20; // X-flip
        let mut flipped = Ppu {
            lcdc: 0x02,
            obp0: 0xE4,
            ..Default::default()
        };
        flipped.render_sprites(&oam, read);
        assert_eq!(flipped.pixel(26, 10), [170, 170, 170]);
        assert_eq!(flipped.pixel(21, 10), [0, 0, 0]);
    }

    #[test]
    fn render_sprites_priority_obp() {
        // Fake VRAM: tile 0 all colour 1 (rows 0x5555), tile 1 row 0 colour 1
        // at col 1, tile 2 all colour 0. BG map row 1 col 2 → tile 2, rest 0.
        let mut vram = vec![0u8; 0x2000];
        vram[0x1000..0x1010].fill(0x55); // tile 0 (signed 0x9000)
        vram[0x10] = 0x10; // tile 1 row 0: col 1 colour 1
        vram[0x1822] = 2; // map row 1 col 2 → tile 2 (colour 0)
        let read = |addr: u16| vram[(addr - 0x8000) as usize];
        // Sprite at (Y=26, X=28) → screen (20, 10); row 0 col 1 → x=21, over
        // BG map col 2 (tile 2, colour 0). Flags bit 4 → OBP1 palette.
        let mut oam = vec![0u8; 4 * 4];
        oam[0] = 26;
        oam[1] = 28;
        oam[2] = 1;
        oam[3] = 0x90; // bit 4 (OBP1) + bit 7 (BG priority)
        let mut ppu = Ppu {
            lcdc: 0x03, // OBJ + BG enable
            bgp: 0xE4,  // BG colour 1 → 170
            obp0: 0xE4, // colour 1 → 170
            obp1: 0x1B, // colour 1 → 85
            ..Default::default()
        };
        ppu.render_bg(read);
        ppu.render_sprites(&oam, read);
        // BG colour 0 there → sprite wins, via OBP1 not OBP0.
        assert_eq!(ppu.pixel(21, 10), [85, 85, 85]);
        // Same flags over BG colour 1 (X=20 → x=13, map col 1 → tile 0):
        // bit 7 hides the sprite behind the BG.
        oam[1] = 20;
        let mut hidden = Ppu {
            lcdc: 0x03,
            bgp: 0xE4,
            obp0: 0xE4,
            obp1: 0x1B,
            ..Default::default()
        };
        hidden.render_bg(read);
        hidden.render_sprites(&oam, read);
        assert_eq!(hidden.pixel(13, 10), [170, 170, 170]); // BG colour 1 via BGP
                                                           // Bit 7 clear: sprite draws over the BG.
        oam[3] = 0x10;
        let mut plain = Ppu {
            lcdc: 0x03,
            bgp: 0xE4,
            obp0: 0xE4,
            obp1: 0x1B,
            ..Default::default()
        };
        plain.render_bg(read);
        plain.render_sprites(&oam, read);
        assert_eq!(plain.pixel(13, 10), [85, 85, 85]);
    }
}
