/// P1 key matrix @ 0xFF00. Select bits are active low: bit 4 (P14) selects the
/// d-pad group, bit 5 (P15) selects the buttons; pressed keys of a selected
/// group pull their data line low (read 0). Data-bit convention (common DMG
/// mapping): d-pad bit0 Right, bit1 Up, bit2 Down, bit3 Left; buttons bit0 B,
/// bit1 A, bit2 Select, bit3 Start.
#[derive(Default)]
pub struct Joypad {
    select: u8,
    dpad: u8,
    buttons: u8,
}

// D-pad keys (data-bit positions).
pub const DPAD_RIGHT: u8 = 0x01;
pub const DPAD_UP: u8 = 0x02;
pub const DPAD_DOWN: u8 = 0x04;
pub const DPAD_LEFT: u8 = 0x08;
// Buttons — same data-bit positions; only one group drives the lines at a time.
pub const BTN_B: u8 = 0x01;
pub const BTN_A: u8 = 0x02;
pub const BTN_SELECT: u8 = 0x04;
pub const BTN_START: u8 = 0x08;

impl Joypad {
    /// Store the select byte written to 0xFF00 (bit 4 = d-pad, bit 5 = buttons; 0 selects).
    pub fn write(&mut self, val: u8) {
        self.select = val;
    }

    /// Read P1: bits 6–7 high, bits 4–5 read back the select byte, bits 0–3
    /// carry the selected group(s) with pressed keys low.
    pub fn read(&self) -> u8 {
        let mut pressed = 0u8;
        if (self.select & 0x10) == 0 {
            pressed |= self.dpad;
        }
        if (self.select & 0x20) == 0 {
            pressed |= self.buttons;
        }
        (self.select & 0x30) | 0xC0 | (!pressed & 0x0F)
    }

    /// Set/clear d-pad keys (mask of DPAD_* bits, 1 = pressed).
    pub fn set_dpad(&mut self, mask: u8) {
        self.dpad = mask & 0x0F;
    }

    /// Set/clear buttons (mask of BTN_* bits, 1 = pressed).
    pub fn set_buttons(&mut self, mask: u8) {
        self.buttons = mask & 0x0F;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_read() {
        let mut jp = Joypad::default();
        // Neither group selected: all data lines float high.
        jp.write(0x30);
        assert_eq!(jp.read(), 0xFF);
        // D-pad selected (bit 4 low): pressed keys read low, select reads back.
        jp.write(0x20);
        jp.set_dpad(DPAD_UP | DPAD_LEFT);
        assert_eq!(jp.read(), 0xE5); // 0xC0 | select 0x20 | ~0x0A & 0x0F
                                     // Unselected group contributes nothing.
        jp.set_buttons(BTN_START);
        assert_eq!(jp.read(), 0xE5);
        // Buttons selected instead (bit 5 low): d-pad state drops out.
        jp.write(0x10);
        assert_eq!(jp.read(), 0xD7); // 0xC0 | 0x10 | ~BTN_START & 0x0F
        jp.set_buttons(BTN_A | BTN_SELECT);
        assert_eq!(jp.read(), 0xD9); // 0xC0 | 0x10 | ~0x06 & 0x0F
                                     // Both groups selected: both masks drive the lines.
        jp.write(0x00);
        jp.set_dpad(DPAD_RIGHT);
        jp.set_buttons(BTN_B);
        assert_eq!(jp.read(), 0xCE); // 0xC0 | ~0x01 & 0x0F
    }
}
