#[derive(Default)]
pub struct Timer {
    div: u16,
    tima: u8,
    tma: u8,
    tac: u8,
    counter: u16,
    /// Set when TIMA wraps and reloads TMA; consumers clear it after handling.
    pub overflow: bool,
}

impl Timer {
    /// Advance `cycles` CPU cycles: DIV every cycle, TIMA at the TAC rate
    /// (1024/16/64/256 cycles = 4096/262144/65536/16384 Hz) when TAC bit 7 is set.
    pub fn tick(&mut self, cycles: u32) {
        for _ in 0..cycles {
            self.div = self.div.wrapping_add(1);
            if self.tac & 0x80 == 0 {
                continue;
            }
            self.counter += 1;
            let rate = match self.tac & 0x03 {
                0 => 1024,
                1 => 16,
                2 => 64,
                _ => 256,
            };
            if self.counter >= rate {
                self.counter = 0;
                self.tima = self.tima.wrapping_add(1);
                if self.tima == 0 {
                    self.tima = self.tma;
                    self.overflow = true;
                }
            }
        }
    }

    pub fn read(&self, off: u8) -> u8 {
        match off {
            0x04 => (self.div >> 8) as u8,
            0x05 => self.tima,
            0x06 => self.tma,
            _ => self.tac,
        }
    }

    pub fn write(&mut self, off: u8, v: u8) {
        match off {
            0x04 => self.div = 0,
            0x05 => self.tima = v,
            0x06 => self.tma = v,
            0x07 => self.tac = v,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn div_advances_every_256_cycles() {
        let mut t = Timer::default();
        assert_eq!(t.read(0x04), 0);
        t.tick(256);
        assert_eq!(t.read(0x04), 1);
        t.tick(256);
        assert_eq!(t.read(0x04), 2);
        t.write(0x04, 0);
        assert_eq!(t.read(0x04), 0);
    }

    #[test]
    fn tima_rate_per_tac() {
        // TAC bit 7 clear: TIMA never increments.
        let mut t = Timer::default();
        t.tick(4096);
        assert_eq!(t.read(0x05), 0);

        // TAC 00: every 1024 cycles (4096 Hz).
        let mut t = Timer::default();
        t.write(0x07, 0x80);
        t.tick(1023);
        assert_eq!(t.read(0x05), 0);
        t.tick(1);
        assert_eq!(t.read(0x05), 1);

        // TAC 01: every 16 cycles (262144 Hz).
        let mut t = Timer::default();
        t.write(0x07, 0x81);
        t.tick(15);
        assert_eq!(t.read(0x05), 0);
        t.tick(1);
        assert_eq!(t.read(0x05), 1);

        // TAC 10: every 64 cycles (65536 Hz).
        let mut t = Timer::default();
        t.write(0x07, 0x82);
        t.tick(64);
        assert_eq!(t.read(0x05), 1);

        // TAC 11: every 256 cycles (16384 Hz).
        let mut t = Timer::default();
        t.write(0x07, 0x83);
        t.tick(256);
        assert_eq!(t.read(0x05), 1);
    }

    #[test]
    fn overflow_reloads_tma() {
        let mut t = Timer::default();
        t.write(0x06, 0x10); // TMA
        t.write(0x05, 0xFF); // TIMA one step from wrapping
        t.write(0x07, 0x81); // 16-cycle rate
        assert!(!t.overflow);
        t.tick(16);
        assert_eq!(t.read(0x05), 0x10);
        assert!(t.overflow);
    }
}
