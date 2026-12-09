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
}

#[derive(Default)]
pub struct Apu {
    pub ch1: Square,
    pub ch2: Square,
}
