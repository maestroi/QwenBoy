/// One DMG square channel; fields only — frequency/length/envelope logic
/// lands in the Phase 7 increments after this skeleton.
#[derive(Default)]
pub struct Square {
    /// Frequency select bits (NRx0 low byte + NRx4 bits 2–3); period math comes next.
    pub freq: u16,
    /// NRx1: length timer data (low 6 bits) + trigger flags.
    pub length: u8,
    /// NRx2: volume envelope (initial volume + per-period sweep), high nibble.
    pub volume: u8,
    /// Length ticks left; 0 = expired (channel silent). Loaded by `trigger()`.
    pub length_remaining: u16,
}

#[derive(Default)]
pub struct Apu {
    pub ch1: Square,
    pub ch2: Square,
}

impl Square {
    /// DMG frequency timer period in CPU cycles: (2048 - freq) * 4, freq = 11-bit NRx3|NRx4<<8.
    pub fn period(&self) -> u32 {
        (2048 - self.freq) as u32 * 4
    }

    /// Length timer: NRx1 low 6 bits count 256-cycle ticks until the channel goes silent.
    pub fn trigger(&mut self) {
        self.length_remaining = 64 - (self.length & 0x3F) as u16;
    }

    /// Length expiry gates the channel: silent once the timer runs out.
    pub fn active(&self) -> bool {
        self.length_remaining > 0
    }
}

#[cfg(test)]
mod tests {
    use super::Apu;

    #[test]
    fn freq_bits_to_period() {
        let mut apu = Apu::default();
        apu.ch1.freq = 0; // max period: 2048 * 4
        apu.ch2.freq = 0x7FF; // min period: (2048 - 2047) * 4
        assert_eq!(apu.ch1.period(), 8192);
        assert_eq!(apu.ch2.period(), 4);
        // 11-bit freq from NRx0 low byte + NRx4 bits 2-3: e.g. 0x34 | (0x02 << 8) = 0x334
        apu.ch1.freq = 0x334;
        assert_eq!(apu.ch1.period(), (2048 - 0x334) * 4);
        apu.ch1.freq = 2048; // exact 2048 → zero period, no underflow
        assert_eq!(apu.ch1.period(), 0);
    }

    #[test]
    fn length_math() {
        let mut apu = Apu::default();
        assert!(!apu.ch1.active()); // never triggered → gated off
        apu.ch1.length = 0; // NRx1 data 0 → full 64 ticks
        apu.ch1.trigger();
        assert_eq!(apu.ch1.length_remaining, 64);
        assert!(apu.ch1.active());
        apu.ch1.length = 0x3F; // data 63 → 1 tick left; bit 6 (trigger) is masked out
        apu.ch1.trigger();
        assert_eq!(apu.ch1.length_remaining, 1);
        apu.ch1.length_remaining = 0; // expiry
        assert!(!apu.ch1.active());
    }
}
