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
    /// Current envelope volume (0–15), swept by `tick_env()`.
    pub env_volume: u8,
    /// 256-cycle ticks until the next envelope sweep; rate = NRx2 bits 7–4.
    pub env_remaining: u16,
    /// Current square level; toggled by the frequency clock (bus-wiring increment).
    pub output: bool,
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
        self.reload_volume();
    }

    /// Envelope reload (on trigger): NRx2 bits 2–0 initial volume, bits 7–4 sweep rate.
    pub fn reload_volume(&mut self) {
        self.env_volume = self.volume & 0x07;
        self.env_remaining = (self.volume >> 4) as u16 * 256;
    }

    /// Envelope clock (one 256-cycle tick): sweeps volume by the NRx2 direction bit
    /// (bit 3: 1 = up, 0 = down) every `rate` periods; rate 0 never sweeps.
    pub fn tick_env(&mut self) {
        let rate = (self.volume >> 4) as u16;
        if rate == 0 {
            return;
        }
        if self.env_remaining == 0 {
            self.env_remaining = rate * 256;
            if self.volume & 0x08 != 0 {
                self.env_volume = (self.env_volume + 1).min(15);
            } else {
                self.env_volume = self.env_volume.saturating_sub(1);
            }
        } else {
            self.env_remaining -= 1;
        }
    }

    /// Length expiry gates the channel: silent once the timer runs out.
    pub fn active(&self) -> bool {
        self.length_remaining > 0
    }
}

impl Apu {
    /// Mix both channels into one sample: an active, unmuted channel contributes
    /// its envelope volume (0–15), signed by its current square level.
    pub fn sample(&self) -> i16 {
        let mut sum = 0i16;
        for ch in [&self.ch1, &self.ch2] {
            if ch.active() && ch.env_volume > 0 {
                let v = ch.env_volume as i16;
                sum += if ch.output { v } else { -v };
            }
        }
        sum
    }

    /// Feed a CPU write to the APU register space (0xFF10–0xFF2F) into channel
    /// fields: NR11–NR14 → ch1, NR21–NR24 → ch2 (NRx4 bit 7 triggers). NRx0
    /// sweep, ch3/ch4 (0xFF1A–1F) and master control (0xFF2x) are dropped —
    /// accuracy not required (GOAL step 7).
    pub fn write(&mut self, addr: u16, val: u8) {
        let ch = match addr {
            0xFF11..=0xFF14 => &mut self.ch1,
            0xFF16..=0xFF19 => &mut self.ch2,
            _ => return,
        };
        match addr {
            0xFF11 | 0xFF16 => ch.length = val,
            0xFF12 | 0xFF17 => ch.volume = val,
            0xFF13 | 0xFF18 => ch.freq = (ch.freq & 0x700) | val as u16,
            _ => {
                // NRx4: freq high bits 2–3; bit 7 triggers (reloads length + envelope)
                ch.freq = (ch.freq & 0x00FF) | ((val as u16 & 0x07) << 8);
                if val & 0x80 != 0 {
                    ch.trigger();
                }
            }
        }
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

    #[test]
    fn envelope_math() {
        let mut apu = Apu::default();
        // NRx2 0x15: rate 1 (bits 7–4), direction down (bit 3 = 0), initial volume 5
        apu.ch1.volume = 0x15;
        apu.ch1.trigger(); // envelope reloads on trigger
        assert_eq!(apu.ch1.env_volume, 5);
        assert_eq!(apu.ch1.env_remaining, 256);
        apu.ch1.tick_env(); // one tick, no sweep yet
        assert_eq!(apu.ch1.env_volume, 5);
        for _ in 0..256 {
            apu.ch1.tick_env(); // ticks 2–257: sweep #1 on the 257th
        }
        assert_eq!(apu.ch1.env_volume, 4);
        // 5 more sweeps (257 ticks apart): 4→0, then clamp at 0 (no wrap)
        for _ in 0..(256 * 5 + 5) {
            apu.ch1.tick_env();
        }
        assert_eq!(apu.ch1.env_volume, 0);
        // NRx2 0x2B: rate 2, direction up (bit 3 = 1), initial volume 3
        apu.ch2.volume = 0x2B;
        apu.ch2.trigger();
        assert_eq!(apu.ch2.env_volume, 3);
        assert_eq!(apu.ch2.env_remaining, 512);
        for _ in 0..513 {
            apu.ch2.tick_env(); // sweep #1 on the 513th tick
        }
        assert_eq!(apu.ch2.env_volume, 4);
        // up sweeps clamp at 15 (4-bit volume)
        apu.ch2.volume = 0x1B; // rate 1, up, initial 3
        apu.ch2.reload_volume();
        for _ in 0..(13 * 257) {
            apu.ch2.tick_env(); // 13 sweeps: 3+13 = 16 → clamped 15
        }
        assert_eq!(apu.ch2.env_volume, 15);
        // rate 0 → never sweeps
        apu.ch1.volume = 0x04;
        apu.ch1.reload_volume();
        for _ in 0..1000 {
            apu.ch1.tick_env();
        }
        assert_eq!(apu.ch1.env_volume, 4);
    }

    #[test]
    fn sample_mixes_channels() {
        let mut apu = Apu::default();
        assert_eq!(apu.sample(), 0); // nothing triggered → silence
        apu.ch1.volume = 0x07; // initial volume 7, rate 0 (no sweep)
        apu.ch1.length = 0;
        apu.ch1.trigger();
        apu.ch1.output = true;
        assert_eq!(apu.sample(), 7); // ch1 alone, high level
        apu.ch1.output = false;
        assert_eq!(apu.sample(), -7); // level flips the sign
        apu.ch2.volume = 0x03; // initial volume 3
        apu.ch2.length = 0;
        apu.ch2.trigger();
        apu.ch2.output = true;
        apu.ch1.output = true;
        assert_eq!(apu.sample(), 10); // 7 + 3
        apu.ch1.env_volume = 0; // muted channel drops out
        assert_eq!(apu.sample(), 3);
        apu.ch2.length_remaining = 0; // expired channel drops out too
        assert_eq!(apu.sample(), 0);
    }
}
