use crate::bus::Bus;

/// CPU: 16-bit register set + flag helpers.
pub struct Cpu {
    pub pc: u16,
    pub sp: u16,
    pub af: u16,
    pub bc: u16,
    pub de: u16,
    pub hl: u16,
}

impl Cpu {
    /// DMG reset state.
    pub fn reset() -> Self {
        Self {
            pc: 0x0100,
            sp: 0xFFFE,
            af: 0x01B0,
            bc: 0,
            de: 0,
            hl: 0,
        }
    }

    pub fn flag_z(&self) -> bool {
        self.af & 0x80 != 0
    }
    pub fn flag_n(&self) -> bool {
        self.af & 0x40 != 0
    }
    pub fn flag_h(&self) -> bool {
        self.af & 0x20 != 0
    }
    pub fn flag_c(&self) -> bool {
        self.af & 0x10 != 0
    }

    /// Fetch one opcode at PC and dispatch. Only NOP so far.
    pub fn step(&mut self, bus: &mut impl Bus) {
        let opcode = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        match opcode {
            0x00 => {} // NOP
            _ => todo!("opcode {opcode:#04x} not implemented"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Minimal addressable bus for opcode tests (RamBus stubs everything outside RAM).
    #[derive(Default)]
    struct TestBus {
        mem: HashMap<u16, u8>,
    }

    impl Bus for TestBus {
        fn read(&self, addr: u16) -> u8 {
            self.mem.get(&addr).copied().unwrap_or(0)
        }
        fn write(&mut self, addr: u16, val: u8) {
            self.mem.insert(addr, val);
        }
    }

    #[test]
    fn nop_advances_pc() {
        let mut bus = TestBus::default();
        bus.write(0x0100, 0x00); // NOP at the reset PC
        let mut cpu = Cpu::reset();
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0101);
        assert_eq!(cpu.af, 0x01B0); // NOP touches no flags
    }

    #[test]
    fn reset_state() {
        let cpu = Cpu::reset();
        assert_eq!(cpu.pc, 0x0100);
        assert_eq!(cpu.sp, 0xFFFE);
        assert_eq!(cpu.af, 0x01B0);
        assert_eq!(cpu.bc, 0);
        assert_eq!(cpu.de, 0);
        assert_eq!(cpu.hl, 0);
    }

    #[test]
    fn flag_helpers() {
        let mut cpu = Cpu::reset();
        cpu.af = 0x0000; // all four clear
        assert!(!cpu.flag_z() && !cpu.flag_n() && !cpu.flag_h() && !cpu.flag_c());
        cpu.af = 0x00F0; // all four set
        assert!(cpu.flag_z() && cpu.flag_n() && cpu.flag_h() && cpu.flag_c());
        cpu.af = 0x01B0; // reset value: Z/H/C set, N clear
        assert!(cpu.flag_z() && !cpu.flag_n() && cpu.flag_h() && cpu.flag_c());
    }
}
