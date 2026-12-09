use crate::bus::Bus;

/// CPU: 16-bit register set + flag helpers.
pub struct Cpu {
    pub pc: u16,
    pub sp: u16,
    pub af: u16,
    pub bc: u16,
    pub de: u16,
    pub hl: u16,
    pub halted: bool,
    pub ime: bool,
    /// EI sets this; the next `step()` consumes it (interrupts enabled one instruction after EI).
    pub ime_pending: bool,
    pub serial: Vec<u8>,
    bus: Option<Box<dyn Bus>>,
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
            halted: false,
            ime: false,
            ime_pending: false,
            serial: Vec::new(),
            bus: None,
        }
    }

    /// Construct a CPU wired to a bus; `run()` then drives it until HALT.
    pub fn new(bus: impl Bus + 'static) -> Self {
        let mut cpu = Self::reset();
        cpu.bus = Some(Box::new(bus));
        cpu
    }

    /// Run instructions on the wired bus until HALT stops or the step budget is spent.
    pub fn run(&mut self, max_steps: u64) {
        // take/restore so `step` can borrow the bus without double-borrowing self
        let mut bus = self.bus.take().expect("run() requires Cpu::new(bus)");
        for _ in 0..max_steps {
            self.poll_interrupts(&mut *bus);
            if self.halted {
                break;
            }
            let cycles = self.step(&mut *bus);
            bus.tick(cycles);
        }
        self.bus = Some(bus);
    }

    /// Press d-pad/button keys on the wired bus (DPAD_*/BTN_* masks, 1 = pressed).
    pub fn set_keys(&mut self, dpad: u8, buttons: u8) {
        let mut bus = self.bus.take().expect("set_keys() requires Cpu::new(bus)");
        bus.set_keys(dpad, buttons);
        self.bus = Some(bus);
    }

    /// Borrow the wired bus (for frontends that need `render()`/`ppu()` after a run).
    pub fn bus_mut(&mut self) -> &mut dyn Bus {
        &mut **self.bus.as_mut().unwrap()
    }

    /// HALT wakes on a pending interrupt; with IME set the CPU dispatches it:
    /// push PC, jump to the vector (0x0040 + bit*8), clear the IF bit, IME off.
    fn poll_interrupts(&mut self, bus: &mut dyn Bus) {
        let pending = bus.read(0xFF0F) & bus.read(0xFFFF) & 0x1F;
        if pending == 0 {
            return;
        }
        // shortcut: wakes even with IME off; real DMG hangs on halt-with-IME-off (halt bug)
        self.halted = false;
        if !self.ime {
            return;
        }
        let bit = pending.trailing_zeros(); // lowest set bit = highest priority
        self.ime = false;
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, (self.pc >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, (self.pc & 0xFF) as u8);
        self.pc = 0x0040 + (bit as u16) * 8;
        bus.write(0xFF0F, bus.read(0xFF0F) & !(1u8 << bit));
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

    /// Fetch one opcode at PC, dispatch, and return the DMG cycle count.
    pub fn step(&mut self, bus: &mut dyn Bus) -> u32 {
        if self.halted {
            return 0;
        }
        // EI delay slot: IME flips when the instruction after EI executes
        if self.ime_pending {
            self.ime = true;
            self.ime_pending = false;
        }
        let opcode = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        match opcode {
            0x00 => 4, // NOP
            // LD rr,nn
            0x01 => {
                self.bc = self.imm16(bus);
                12
            }
            0x11 => {
                self.de = self.imm16(bus);
                12
            }
            0x21 => {
                self.hl = self.imm16(bus);
                12
            }
            0x31 => {
                self.sp = self.imm16(bus);
                12
            }
            // INC/DEC rr / ADD HL,rr — index (op>>4)&3: 0=BC 1=DE 2=HL 3=SP
            0x03 | 0x13 | 0x23 | 0x33 => {
                self.inc_rr((opcode >> 4) & 3);
                8
            }
            0x0B | 0x1B | 0x2B | 0x3B => {
                self.dec_rr((opcode >> 4) & 3);
                8
            }
            // INC/DEC r; index (op>>3)&7, 6 = (HL); bit 0 = DEC. C untouched.
            0x04 | 0x05 | 0x0C | 0x0D | 0x14 | 0x15 | 0x1C | 0x1D | 0x24 | 0x25 | 0x2C | 0x2D
            | 0x34 | 0x35 | 0x3C | 0x3D => {
                let i = (opcode >> 3) & 7;
                let dec = opcode & 1 != 0;
                let v = if i == 6 {
                    bus.read(self.hl)
                } else {
                    self.get_r(i)
                };
                let r = if dec {
                    v.wrapping_sub(1)
                } else {
                    v.wrapping_add(1)
                };
                if i == 6 {
                    bus.write(self.hl, r);
                } else {
                    self.set_r(i, r);
                }
                self.inc_dec_flags(v, r, dec);
                if i == 6 {
                    8
                } else {
                    4
                }
            }
            0x09 | 0x19 | 0x29 | 0x39 => {
                let v = self.get_rr_sp((opcode >> 4) & 3);
                self.add_hl(v);
                8
            }
            // LD r,n
            0x06 => {
                self.ld_r(0, bus);
                8
            }
            0x0E => {
                self.ld_r(1, bus);
                8
            }
            0x16 => {
                self.ld_r(2, bus);
                8
            }
            0x1E => {
                self.ld_r(3, bus);
                8
            }
            0x26 => {
                self.ld_r(4, bus);
                8
            }
            0x2E => {
                self.ld_r(5, bus);
                8
            }
            0x3E => {
                self.ld_r(7, bus);
                8
            }
            // LD r,r' / LD r,(HL) / LD (HL),r — HALT (0x76) lands in a later increment
            op @ 0x40..=0x7F if op != 0x76 => {
                let v = if op & 0x07 == 6 {
                    bus.read(self.hl)
                } else {
                    self.get_r(op & 0x07)
                };
                if (op >> 3) & 7 == 6 {
                    bus.write(self.hl, v);
                } else {
                    self.set_r((op >> 3) & 7, v);
                }
                if (op & 0x07 == 6) || ((op >> 3) & 7 == 6) {
                    8
                } else {
                    4
                }
            }
            // LDH (a8),A / LD A,(a8) — real DMG encoding (must precede the RET guard: 0xE0/0xF0 & 7 == 0)
            0xE0 => {
                let n = self.imm8(bus);
                let v = self.get_r(7);
                let addr = 0xFF00 + n as u16;
                // SB/SC capture: writes to the serial data/control ports are logged
                if addr == 0xFF01 || addr == 0xFF02 {
                    self.serial.push(v);
                }
                bus.write(addr, v);
                8
            }
            0xF0 => {
                let n = self.imm8(bus);
                self.set_r(7, bus.read(0xFF00 + n as u16));
                8
            }
            // LDH (C),A / LD A,(C) — port address in BC
            0xE2 => {
                let addr = 0xFF00 + self.get_r(1) as u16;
                let v = self.get_r(7);
                bus.write(addr, v);
                8
            }
            0xF2 => {
                let addr = 0xFF00 + self.get_r(1) as u16;
                let v = bus.read(addr);
                self.set_r(7, v);
                8
            }
            // LD SP,HL — flags untouched
            0xF9 => {
                self.sp = self.hl;
                8
            }
            // ADD A,r (0x80..0x87) / ADC A,r (0x88..0x8F); index 6 = (HL)
            op @ 0x80..=0x8F => {
                let operand = if op & 7 == 6 {
                    bus.read(self.hl)
                } else {
                    self.get_r(op & 7)
                };
                self.alu_add(operand, op >= 0x88 && self.flag_c());
                if op & 7 == 6 {
                    8
                } else {
                    4
                }
            }
            // SUB A,r (0x90..0x97) / SBC A,r (0x98..0x9F); index 6 = (HL)
            op @ 0x90..=0x9F => {
                let operand = if op & 7 == 6 {
                    bus.read(self.hl)
                } else {
                    self.get_r(op & 7)
                };
                self.alu_sub(operand, op >= 0x98 && self.flag_c());
                if op & 7 == 6 {
                    8
                } else {
                    4
                }
            }
            // AND A,r (0xA0..0xA7) / XOR A,r (0xA8..0xAF) / OR A,r (0xB0..0xB7); index 6 = (HL)
            op @ 0xA0..=0xB7 => {
                let operand = if op & 7 == 6 {
                    bus.read(self.hl)
                } else {
                    self.get_r(op & 7)
                };
                let a = (self.af >> 8) as u8;
                let (result, h) = match op >> 4 {
                    0xA if op & 8 == 0 => (a & operand, true), // AND: H set
                    0xA => (a ^ operand, false),               // XOR
                    _ => (a | operand, false),                 // OR
                };
                self.alu_logic(result, h);
                if op & 7 == 6 {
                    8
                } else {
                    4
                }
            }
            // CP A,r (0xB8..0xBF); index 6 = (HL); A unchanged
            op @ 0xB8..=0xBF => {
                let operand = if op & 7 == 6 {
                    bus.read(self.hl)
                } else {
                    self.get_r(op & 7)
                };
                self.alu_cp(operand);
                if op & 7 == 6 {
                    8
                } else {
                    4
                }
            }
            // DAA: decimal-adjust A (BCD correction after ADD/ADC/SUB/SBC)
            0x27 => {
                self.daa();
                4
            }
            // LD (HL),n: imm8 to [HL], flags untouched
            0x36 => {
                let n = self.imm8(bus);
                bus.write(self.hl, n);
                12
            }
            // LDI/LDD: A <-> [HL], then HL wraps +/-1; flags untouched (DMG)
            0x22 | 0x32 => {
                let a = (self.af >> 8) as u8;
                bus.write(self.hl, a);
                self.hl = if opcode == 0x22 {
                    self.hl.wrapping_add(1)
                } else {
                    self.hl.wrapping_sub(1)
                };
                8
            }
            0x2A | 0x3A => {
                let v = bus.read(self.hl);
                self.set_r(7, v);
                self.hl = if opcode == 0x2A {
                    self.hl.wrapping_add(1)
                } else {
                    self.hl.wrapping_sub(1)
                };
                8
            }
            // LD (BC)/(DE),A and LD A,(BC)/(DE): flags untouched
            0x02 | 0x12 => {
                let addr = self.get_rr((opcode >> 4) & 3);
                let a = (self.af >> 8) as u8;
                bus.write(addr, a);
                8
            }
            0x0A | 0x1A => {
                let addr = self.get_rr((opcode >> 4) & 3);
                let v = bus.read(addr);
                self.set_r(7, v);
                8
            }
            // LD (a16),A / LD A,(a16): imm16 into a local first (double borrow)
            0xEA => {
                let addr = self.imm16(bus);
                let a = (self.af >> 8) as u8;
                bus.write(addr, a);
                16
            }
            0xFA => {
                let addr = self.imm16(bus);
                let v = bus.read(addr);
                self.set_r(7, v);
                16
            }
            // Accumulator rotates RLCA/RRCA/RLA/RRA: Z/N/H cleared,
            // C = rotated-out bit; old C rotates in for RLA/RRA
            0x07 => {
                let a = (self.af >> 8) as u8;
                let result = a.rotate_left(1);
                self.af =
                    (result as u16) << 8 | ((result == 0) as u16) << 7 | ((a >> 7) as u16) << 4;
                4
            }
            0x0F => {
                let a = (self.af >> 8) as u8;
                let result = a.rotate_right(1);
                self.af =
                    (result as u16) << 8 | ((result == 0) as u16) << 7 | ((a & 1) as u16) << 4;
                4
            }
            0x17 => {
                let a = (self.af >> 8) as u8;
                let c = self.flag_c() as u8;
                let result = (a << 1) | c;
                self.af =
                    (result as u16) << 8 | ((result == 0) as u16) << 7 | ((a >> 7) as u16) << 4;
                4
            }
            0x1F => {
                let a = (self.af >> 8) as u8;
                let c = self.flag_c() as u8;
                let result = (a >> 1) | (c << 7);
                self.af =
                    (result as u16) << 8 | ((result == 0) as u16) << 7 | ((a & 1) as u16) << 4;
                4
            }
            // HALT: stop until an interrupt (wake-up is Phase 3)
            0x76 => {
                self.halted = true;
                4
            }
            // EI: delay slot — ime_pending flips IME at the start of the next step()
            0xFB => {
                self.ime_pending = true;
                4
            }
            0xF3 => {
                self.ime = false;
                4
            }
            // SCF: C=1; CCF: C toggled. Both clear N/H, preserve Z and A (mask keeps A+Z)
            0x37 => {
                self.af = (self.af & 0xFF80) | 0x0010;
                4
            }
            0x3F => {
                self.af = (self.af & 0xFF80) | (if self.flag_c() { 0 } else { 0x0010 });
                4
            }
            // CPL: A = !A; Z = result==0, H set, N cleared, C preserved
            0x2F => {
                let a = !((self.af >> 8) as u8);
                self.af = ((a as u16) << 8) | ((a == 0) as u16) << 7 | 0x0020 | (self.af & 0x0010);
                4
            }
            // PUSH rr / POP rr — flags untouched
            0xC5 | 0xD5 | 0xE5 | 0xF5 => {
                self.push_rr((opcode >> 4) & 3, bus);
                16
            }
            0xC1 | 0xD1 | 0xE1 | 0xF1 => {
                self.pop_rr((opcode >> 4) & 3, bus);
                12
            }
            // CALL and conditional CALL — guard must precede the RET guard below,
            // which would otherwise swallow 0xC4/0xCC/0xD4/...
            0xCD => {
                let target = self.imm16(bus);
                self.call(target, bus);
                24
            }
            op @ 0xC0..=0xFC if op & 0xC7 == 0xC4 => {
                // imm16 is consumed even when not taken: skip the full 3 bytes
                let target = self.imm16(bus);
                if self.cond((op >> 3) & 7) {
                    self.call(target, bus);
                    24
                } else {
                    12
                }
            }
            // Immediate ALU: ADD/ADC/SUB/SBC/AND/XOR/OR/CP A,n. Mask is disjoint
            // from CALL (& 0xC7 == 0xC4), RET (& 0x07 == 0) and RST guards.
            op @ 0xC6..=0xFE if op & 0xC7 == 0xC6 => {
                let n = self.imm8(bus);
                match op >> 4 {
                    0xC => self.alu_add(n, op & 8 != 0 && self.flag_c()),
                    0xD => self.alu_sub(n, op & 8 != 0 && self.flag_c()),
                    0xE => {
                        let a = (self.af >> 8) as u8;
                        let (result, h) = if op & 8 == 0 {
                            (a & n, true) // AND: H set
                        } else {
                            (a ^ n, false) // XOR
                        };
                        self.alu_logic(result, h);
                    }
                    _ => {
                        if op & 8 == 0 {
                            let a = (self.af >> 8) as u8;
                            self.alu_logic(a | n, false); // OR
                        } else {
                            self.alu_cp(n); // CP: A unchanged
                        }
                    }
                }
                8
            }
            // RST n — push return address, jump to fixed vector (op & 0x38)
            op @ (0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF) => {
                self.call((op & 0x38) as u16, bus);
                16
            }
            // Unconditional jumps: JP nn / JR e8 / JP HL — flags untouched
            0xC3 => {
                let target = self.imm16(bus);
                self.pc = target;
                16
            }
            0x18 => {
                let e = self.imm8(bus) as i8;
                self.pc = self.pc.wrapping_add(e as u16);
                8
            }
            0xE9 => {
                self.pc = self.hl;
                4
            }
            // Conditional jumps: JP cc,nn / JR cc,e8 — imm consumed even when not taken
            0xC2 | 0xCA | 0xD2 | 0xDA => {
                let target = self.imm16(bus);
                if self.cond((opcode >> 3) & 3) {
                    self.pc = target;
                    16
                } else {
                    12
                }
            }
            0x20 | 0x28 | 0x30 | 0x38 => {
                let e = self.imm8(bus) as i8;
                if self.cond((opcode >> 3) & 3) {
                    self.pc = self.pc.wrapping_add(e as u16);
                    12
                } else {
                    8
                }
            }
            // RET and conditional RET — flags untouched
            0xC9 => {
                self.ret(bus);
                16
            }
            op @ 0xC0..=0xF8 if op & 0x07 == 0 => {
                if self.cond((op >> 3) & 7) {
                    self.ret(bus);
                    16
                } else {
                    8
                }
            }
            // CB prefix. Shifts (0x20..=0x3F) act on register r (6 = (HL)):
            // SLA/SRA/SWAP/SRL — Z = result==0, N/H always cleared, C = shifted-out bit.
            // Accumulator rotates RLCA/RRCA/RLA/RRA — Z/N/H always cleared;
            // C = bit rotated out (old C rotates in for RLA/RRA).
            0xCB => {
                let sub = self.imm8(bus);
                if (0x20..=0x3F).contains(&sub) {
                    let idx = sub & 7;
                    let v = if idx == 6 {
                        bus.read(self.hl)
                    } else {
                        self.get_r(idx)
                    };
                    let (result, carry) = match sub & 0x38 {
                        0x20 => (v << 1, v >> 7),               // SLA
                        0x28 => ((v >> 1) | (v & 0x80), v & 1), // SRA: sign bit kept
                        0x30 => (v.rotate_right(4), 0),         // SWAP: no carry
                        _ => (v >> 1, v & 1),                   // SRL
                    };
                    if idx == 6 {
                        bus.write(self.hl, result);
                    } else {
                        self.set_r(idx, result);
                    }
                    let z = (result == 0) as u16;
                    // A byte only changes when r == A; (HL) and other regs keep it.
                    let a_byte = if idx == 7 {
                        result
                    } else {
                        (self.af >> 8) as u8
                    };
                    self.af = (a_byte as u16) << 8 | (z << 7) | ((carry as u16) << 4);
                } else if (0x40..=0x7F).contains(&sub) {
                    // BIT b,r: Z = bit clear, N cleared, H set, C preserved; operand untouched.
                    let bit = (sub >> 3) & 7;
                    let idx = sub & 7;
                    let v = if idx == 6 {
                        bus.read(self.hl)
                    } else {
                        self.get_r(idx)
                    };
                    let z = ((v >> bit) & 1 == 0) as u16;
                    self.af = (self.af & 0xFF00) | (z << 7) | 0x0020 | (self.af & 0x0010);
                } else if (0x80..=0xBF).contains(&sub) {
                    // RES b,r: clear bit b of r/(HL); flags untouched.
                    let bit = (sub >> 3) & 7;
                    let idx = sub & 7;
                    if idx == 6 {
                        let result = bus.read(self.hl) & !(1u8 << bit);
                        bus.write(self.hl, result);
                    } else {
                        let result = self.get_r(idx) & !(1u8 << bit);
                        self.set_r(idx, result);
                        // A byte changes when r == A; flag bits must survive.
                        if idx == 7 {
                            self.af = (result as u16) << 8 | (self.af & 0x00FF);
                        }
                    }
                } else if (0xC0..=0xFF).contains(&sub) {
                    // SET b,r: set bit b of r/(HL); flags untouched.
                    let bit = (sub >> 3) & 7;
                    let idx = sub & 7;
                    if idx == 6 {
                        let result = bus.read(self.hl) | (1u8 << bit);
                        bus.write(self.hl, result);
                    } else {
                        let result = self.get_r(idx) | (1u8 << bit);
                        self.set_r(idx, result);
                        // A byte changes when r == A; flag bits must survive.
                        if idx == 7 {
                            self.af = (result as u16) << 8 | (self.af & 0x00FF);
                        }
                    }
                } else if (0x00..=0x1F).contains(&sub) && sub & 7 != 7 {
                    // RLC/RRC/RL/RR r: C = bit rotated out, old C rotates in for RL/RR.
                    let idx = sub & 7;
                    let v = if idx == 6 {
                        bus.read(self.hl)
                    } else {
                        self.get_r(idx)
                    };
                    let c = self.flag_c() as u8;
                    let (result, carry) = match sub & 0x18 {
                        0x00 => (v.rotate_left(1), v >> 7), // RLC
                        0x08 => (v.rotate_right(1), v & 1), // RRC
                        0x10 => ((v << 1) | c, v >> 7),     // RL: old C rotates in
                        _ => ((v >> 1) | (c << 7), v & 1),  // RR: old C rotates in
                    };
                    if idx == 6 {
                        bus.write(self.hl, result);
                    } else {
                        self.set_r(idx, result);
                    }
                    let z = (result == 0) as u16;
                    // A byte only changes when r == A; (HL) and other regs keep it.
                    let a_byte = if idx == 7 {
                        result
                    } else {
                        (self.af >> 8) as u8
                    };
                    self.af = (a_byte as u16) << 8 | (z << 7) | ((carry as u16) << 4);
                } else {
                    let a = (self.af >> 8) as u8;
                    let c = self.flag_c() as u8;
                    let (result, carry) = match sub {
                        0x07 => (a.rotate_left(1), a >> 7),   // RLCA
                        0x0F => (a.rotate_right(1), a & 1),   // RRCA
                        0x17 => ((a << 1) | c, a >> 7),       // RLA
                        0x1F => ((a >> 1) | (c << 7), a & 1), // RRA
                        _ => todo!("CB opcode {sub:#04x} not implemented"),
                    };
                    self.af =
                        (result as u16) << 8 | ((result == 0) as u16) << 7 | (carry as u16) << 4;
                }
                if sub & 7 == 6 {
                    12
                } else {
                    8
                }
            }
            _ => todo!("opcode {opcode:#04x} not implemented"),
        }
    }

    fn imm8(&mut self, bus: &mut dyn Bus) -> u8 {
        let n = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        n
    }

    fn imm16(&mut self, bus: &mut dyn Bus) -> u16 {
        let lo = self.imm8(bus);
        let hi = self.imm8(bus);
        u16::from_le_bytes([lo, hi])
    }

    fn ld_r(&mut self, i: u8, bus: &mut dyn Bus) {
        let n = self.imm8(bus);
        self.set_r(i, n);
    }

    /// 8-bit register by index: 0=B 1=C 2=D 3=E 4=H 5=L 7=A (6 unused).
    fn get_r(&self, i: u8) -> u8 {
        match i {
            0 => (self.bc >> 8) as u8,
            1 => self.bc as u8,
            2 => (self.de >> 8) as u8,
            3 => self.de as u8,
            4 => (self.hl >> 8) as u8,
            5 => self.hl as u8,
            _ => (self.af >> 8) as u8, // 7 = A (high byte of AF)
        }
    }

    fn set_r(&mut self, i: u8, v: u8) {
        match i {
            0 => self.bc = (self.bc & 0x00FF) | (v as u16) << 8,
            1 => self.bc = (self.bc & 0xFF00) | v as u16,
            2 => self.de = (self.de & 0x00FF) | (v as u16) << 8,
            3 => self.de = (self.de & 0xFF00) | v as u16,
            4 => self.hl = (self.hl & 0x00FF) | (v as u16) << 8,
            5 => self.hl = (self.hl & 0xFF00) | v as u16,
            _ => self.af = (self.af & 0x00FF) | (v as u16) << 8,
        }
    }

    /// 16-bit register pair: 0=BC 1=DE 2=HL 3=AF.
    fn get_rr(&self, i: u8) -> u16 {
        match i {
            0 => self.bc,
            1 => self.de,
            2 => self.hl,
            _ => self.af,
        }
    }

    fn set_rr(&mut self, i: u8, v: u16) {
        match i {
            0 => self.bc = v,
            1 => self.de = v,
            2 => self.hl = v,
            _ => self.af = v,
        }
    }

    /// Register pair for INC/DEC rr and ADD HL,rr: 0=BC 1=DE 2=HL 3=SP
    /// (index 3 is SP here, unlike `get_rr` where it is AF).
    fn get_rr_sp(&self, i: u8) -> u16 {
        match i {
            0 => self.bc,
            1 => self.de,
            2 => self.hl,
            _ => self.sp,
        }
    }

    fn inc_rr(&mut self, i: u8) {
        match i {
            0 => self.bc = self.bc.wrapping_add(1),
            1 => self.de = self.de.wrapping_add(1),
            2 => self.hl = self.hl.wrapping_add(1),
            _ => self.sp = self.sp.wrapping_add(1),
        }
    }

    fn dec_rr(&mut self, i: u8) {
        match i {
            0 => self.bc = self.bc.wrapping_sub(1),
            1 => self.de = self.de.wrapping_sub(1),
            2 => self.hl = self.hl.wrapping_sub(1),
            _ => self.sp = self.sp.wrapping_sub(1),
        }
    }

    /// ADD HL,rr: Z preserved, N cleared; H = carry out of bit 11, C = carry out of bit 15.
    fn add_hl(&mut self, v: u16) {
        let sum = self.hl.wrapping_add(v);
        let h = (self.hl & 0x0FFF) + (v & 0x0FFF) > 0x0FFF;
        let c = sum < self.hl;
        self.hl = sum;
        self.af = (self.af & 0xFF80) | ((h as u16) << 5) | ((c as u16) << 4);
    }

    /// ADD/ADC A,n: Z = result zero, N cleared, H = carry out of bit 3,
    /// C = carry out of bit 7 (carry_in included for ADC).
    fn alu_add(&mut self, n: u8, carry_in: bool) {
        let a = (self.af >> 8) as u8;
        let sum = a as u16 + n as u16 + carry_in as u16;
        let h = (a & 0x0F) as u16 + (n & 0x0F) as u16 + carry_in as u16 > 0x0F;
        let c = sum > 0xFF;
        let z = (sum as u8) == 0;
        let result = sum as u8;
        self.af = (result as u16) << 8 | (z as u16) << 7 | (h as u16) << 5 | (c as u16) << 4;
    }

    /// SUB/SBC A,n: Z = result zero, N set, H = borrow out of bit 3,
    /// C = borrow out of bit 7 (carry_in included for SBC).
    fn alu_sub(&mut self, n: u8, carry_in: bool) {
        let a = (self.af >> 8) as u8;
        let result = a.wrapping_sub(n).wrapping_sub(carry_in as u8);
        let h = ((a & 0x0F) as u16) < (n as u16 & 0x0F) + carry_in as u16;
        let c = (a as u16) < n as u16 + carry_in as u16;
        let z = result == 0;
        self.af =
            (result as u16) << 8 | 0x0040 | (z as u16) << 7 | (h as u16) << 5 | (c as u16) << 4;
    }

    /// CP A,n: Z = A==n, N set, H/C = borrows; A unchanged (unlike SUB).
    fn alu_cp(&mut self, n: u8) {
        let a = (self.af >> 8) as u8;
        let h = ((a & 0x0F) as u16) < (n & 0x0F) as u16;
        let c = (a as u16) < n as u16;
        let z = a == n;
        self.af = (a as u16) << 8 | 0x0040 | (z as u16) << 7 | (h as u16) << 5 | (c as u16) << 4;
    }

    /// AND/OR/XOR A,n: Z = result zero, N and C cleared, H set only for AND.
    fn alu_logic(&mut self, result: u8, h: bool) {
        let z = result == 0;
        self.af = (result as u16) << 8 | (z as u16) << 7 | (h as u16) << 5;
    }

    /// DAA: BCD-correct A after an add/sub. N preserved, H cleared,
    /// Z = result zero. N=0: +6 when H or low nibble > 9, then -0x60 with
    /// C set when C or A > 0x9F. N=1: -6 when H, -0x60 when C; C kept.
    fn daa(&mut self) {
        let mut a = (self.af >> 8) as u8;
        let (n, h, c) = (self.flag_n(), self.flag_h(), self.flag_c());
        let mut carry = c;
        if n {
            if h {
                a = a.wrapping_sub(6);
            }
            if c {
                a = a.wrapping_sub(0x60);
            }
        } else {
            if h || (a & 0x0F) > 9 {
                a = a.wrapping_add(6);
            }
            carry = c || a > 0x9F;
            if carry {
                a = a.wrapping_sub(0x60);
            }
        }
        let z = a == 0;
        self.af = (a as u16) << 8 | (z as u16) << 7 | (n as u16) << 6 | (carry as u16) << 4;
    }

    /// INC/DEC r flags: Z = result zero, N set for DEC, H = half carry (INC,
    /// v&0xF == 0xF) or borrow (DEC, v&0xF == 0); C untouched.
    fn inc_dec_flags(&mut self, v: u8, r: u8, dec: bool) {
        let h = if dec { v & 0x0F == 0 } else { v & 0x0F == 0x0F };
        self.af =
            (self.af & 0xFF10) | ((r == 0) as u16) << 7 | ((dec as u16) << 6) | ((h as u16) << 5);
    }

    fn push_rr(&mut self, i: u8, bus: &mut dyn Bus) {
        let v = self.get_rr(i);
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, (v >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, v as u8);
    }

    fn pop_rr(&mut self, i: u8, bus: &mut dyn Bus) {
        let lo = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        let hi = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        self.set_rr(i, u16::from_le_bytes([lo, hi]));
    }

    /// Pop the stack top into PC (RET).
    fn ret(&mut self, bus: &mut dyn Bus) {
        let lo = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        let hi = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        self.pc = u16::from_le_bytes([lo, hi]);
    }

    /// Push the return address (PC already past opcode + 2 imm bytes) and jump (CALL).
    fn call(&mut self, target: u16, bus: &mut dyn Bus) {
        let ret = self.pc;
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, (ret >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, ret as u8);
        self.pc = target;
    }

    /// Condition flag test for RET/CALL/JR: index (op>>3)&7 → NZ/Z/NC/C/PO/PE/P/M.
    /// PO/PE/P/M read the N flag (parity/overflow on DMG).
    fn cond(&self, i: u8) -> bool {
        match i {
            0 => !self.flag_z(),
            1 => self.flag_z(),
            2 => !self.flag_c(),
            3 => self.flag_c(),
            4 | 6 => !self.flag_n(),
            _ => self.flag_n(),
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

    #[test]
    fn ld_rr_nn() {
        let mut bus = TestBus::default();
        // LD BC,0x1234
        bus.write(0x0100, 0x01);
        bus.write(0x0101, 0x34);
        bus.write(0x0102, 0x12);
        let mut cpu = Cpu::reset();
        cpu.step(&mut bus);
        assert_eq!(cpu.bc, 0x1234);
        assert_eq!(cpu.pc, 0x0103); // opcode + 2 imm bytes
        assert_eq!(cpu.af, 0x01B0); // flags untouched

        // LD DE,0xABCD
        bus.write(0x0200, 0x11);
        bus.write(0x0201, 0xCD);
        bus.write(0x0202, 0xAB);
        cpu.pc = 0x0200;
        cpu.step(&mut bus);
        assert_eq!(cpu.de, 0xABCD);

        // LD HL,0x00FF
        bus.write(0x0300, 0x21);
        bus.write(0x0301, 0xFF);
        bus.write(0x0302, 0x00);
        cpu.pc = 0x0300;
        cpu.step(&mut bus);
        assert_eq!(cpu.hl, 0x00FF);

        // LD SP,0xFFE0
        bus.write(0x0400, 0x31);
        bus.write(0x0401, 0xE0);
        bus.write(0x0402, 0xFF);
        cpu.pc = 0x0400;
        cpu.step(&mut bus);
        assert_eq!(cpu.sp, 0xFFE0);
    }

    #[test]
    fn ld_r_n() {
        let mut bus = TestBus::default();
        // LD B,0x42
        bus.write(0x0100, 0x06);
        bus.write(0x0101, 0x42);
        let mut cpu = Cpu::reset();
        cpu.step(&mut bus);
        assert_eq!(cpu.bc, 0x4200);
        assert_eq!(cpu.pc, 0x0102);
        assert_eq!(cpu.af, 0x01B0); // flags untouched

        // LD E,0x5A
        bus.write(0x0200, 0x1E);
        bus.write(0x0201, 0x5A);
        cpu.pc = 0x0200;
        cpu.step(&mut bus);
        assert_eq!(cpu.de, 0x005A);

        // LD L,0x7F
        bus.write(0x0300, 0x2E);
        bus.write(0x0301, 0x7F);
        cpu.pc = 0x0300;
        cpu.step(&mut bus);
        assert_eq!(cpu.hl, 0x007F);

        // LD A,0x99 — A byte changes, flag byte (0xB0) must not
        bus.write(0x0400, 0x3E);
        bus.write(0x0401, 0x99);
        cpu.pc = 0x0400;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x99B0);
    }

    #[test]
    fn ld_r_r_prime() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        cpu.bc = 0x1234; // B=0x12 C=0x34
        cpu.de = 0x5678; // D=0x56 E=0x78
        cpu.hl = 0x9ABC; // H=0x9A L=0xBC

        // LD A,B (0x78)
        bus.write(0x0100, 0x78);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x12B0); // A=0x12, flags untouched

        // LD D,C (0x51)
        bus.write(0x0200, 0x51);
        cpu.pc = 0x0200;
        cpu.step(&mut bus);
        assert_eq!(cpu.de, 0x3478);

        // LD H,L (0x65)
        bus.write(0x0300, 0x65);
        cpu.pc = 0x0300;
        cpu.step(&mut bus);
        assert_eq!(cpu.hl, 0xBCBC);

        // LD L,D (0x6A) — D is 0x34 now
        bus.write(0x0400, 0x6A);
        cpu.pc = 0x0400;
        cpu.step(&mut bus);
        assert_eq!(cpu.hl, 0xBC34);

        // LD E,A (0x5F) — A is now 0x12
        bus.write(0x0500, 0x5F);
        cpu.pc = 0x0500;
        cpu.step(&mut bus);
        assert_eq!(cpu.de, 0x3412);
    }

    #[test]
    fn ld_hl_r() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        cpu.hl = 0xC000;
        cpu.bc = 0x1234; // B=0x12
        cpu.de = 0x5678; // E=0x78
        cpu.af = 0x99F0; // A=0x99, all four flags set (distinctive)

        // LD (HL),B (0x70)
        bus.write(0x0100, 0x70);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0xC000), 0x12);
        assert_eq!(cpu.af, 0x99F0); // flags untouched

        // LD (HL),E (0x73)
        bus.write(0x0200, 0x73);
        cpu.pc = 0x0200;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0xC000), 0x78);

        // LD (HL),A (0x77)
        bus.write(0x0300, 0x77);
        cpu.pc = 0x0300;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0xC000), 0x99);
        assert_eq!(cpu.af, 0x99F0);
    }

    #[test]
    fn ld_r_hl() {
        let mut bus = TestBus::default();
        bus.write(0xC000, 0xAB);
        bus.write(0xC001, 0xCD);
        bus.write(0xC002, 0xEF);
        bus.write(0xC003, 0x01);
        let mut cpu = Cpu::reset();
        cpu.hl = 0xC000;
        cpu.af = 0x99F0; // distinctive flags; A byte gets overwritten below

        // LD B,(HL) (0x46)
        bus.write(0x0100, 0x46);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.bc, 0xAB00);
        assert_eq!(cpu.af, 0x99F0); // flags untouched

        // LD E,(HL) (0x5E)
        bus.write(0x0200, 0x5E);
        cpu.pc = 0x0200;
        cpu.hl = 0xC001;
        cpu.step(&mut bus);
        assert_eq!(cpu.de, 0x00CD);

        // LD L,(HL) (0x6E) — self-referential: L takes the byte at (HL)
        bus.write(0x0300, 0x6E);
        cpu.pc = 0x0300;
        cpu.hl = 0xC002;
        cpu.step(&mut bus);
        assert_eq!(cpu.hl, 0xC0EF);

        // LD A,(HL) (0x7E) — A byte changes, flag byte 0xF0 must not
        bus.write(0x0400, 0x7E);
        cpu.pc = 0x0400;
        cpu.hl = 0xC003;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x01F0);
    }

    #[test]
    fn ldh() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        cpu.af = 0x42F0; // A=0x42, all four flags set (distinctive)

        // LD (0xFF80),A (0xE0 + imm 0x80)
        bus.write(0x0100, 0xE0);
        bus.write(0x0101, 0x80);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0xFF80), 0x42);
        assert_eq!(cpu.pc, 0x0102);
        assert_eq!(cpu.af, 0x42F0); // flags untouched

        // LD A,(0xFF10) (0xF0 + imm 0x10)
        bus.write(0xFF10, 0x77);
        bus.write(0x0200, 0xF0);
        bus.write(0x0201, 0x10);
        cpu.pc = 0x0200;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x77F0); // A=0x77, flag byte kept
    }

    #[test]
    fn push_pop() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset(); // SP = 0xFFFE

        // PUSH BC (0xC5): high byte at 0xFFFD, low at 0xFFFC
        bus.write(0x0100, 0xC5);
        cpu.bc = 0x1234;
        cpu.step(&mut bus);
        assert_eq!(cpu.sp, 0xFFFC);
        assert_eq!(bus.read(0xFFFD), 0x12);
        assert_eq!(bus.read(0xFFFC), 0x34);
        assert_eq!(cpu.pc, 0x0101);
        assert_eq!(cpu.af, 0x01B0); // flags untouched

        // PUSH AF (0xF5) incl. flags; then POP AF (0xF1) restores them
        bus.write(0x0101, 0xF5);
        cpu.af = 0x99F0;
        cpu.pc = 0x0101;
        cpu.step(&mut bus);
        assert_eq!(cpu.sp, 0xFFFA);
        assert_eq!(bus.read(0xFFFB), 0x99);
        assert_eq!(bus.read(0xFFFA), 0xF0);
        bus.write(0x0102, 0xF1);
        cpu.af = 0x0000;
        cpu.pc = 0x0102;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x99F0); // A and flag byte both restored
        assert_eq!(cpu.sp, 0xFFFC);

        // POP BC (0xC1)
        bus.write(0x0103, 0xC1);
        cpu.pc = 0x0103;
        cpu.step(&mut bus);
        assert_eq!(cpu.bc, 0x1234);
        assert_eq!(cpu.sp, 0xFFFE);

        // PUSH HL / POP DE: HL stays put, DE gets the value
        bus.write(0x0104, 0xE5);
        cpu.hl = 0xABCD;
        cpu.pc = 0x0104;
        cpu.step(&mut bus);
        bus.write(0x0105, 0xD1);
        cpu.pc = 0x0105;
        cpu.step(&mut bus);
        assert_eq!(cpu.de, 0xABCD);
        assert_eq!(cpu.hl, 0xABCD);
        assert_eq!(cpu.sp, 0xFFFE);

        // SP wrap: push at 0x0001 writes 0x0000 then 0xFFFF, SP ends at 0xFFFF
        bus.write(0x0106, 0xF5);
        cpu.sp = 0x0001;
        cpu.af = 0x4242;
        cpu.pc = 0x0106;
        cpu.step(&mut bus);
        assert_eq!(cpu.sp, 0xFFFF);
        assert_eq!(bus.read(0x0000), 0x42);
        assert_eq!(bus.read(0xFFFF), 0x42);
    }

    #[test]
    fn ret_ops() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();

        // Unconditional RET (0xC9): SP points at the low byte (0xFFFC), pops 0x0200
        bus.write(0xFFFD, 0x02);
        bus.write(0xFFFC, 0x00);
        bus.write(0x0100, 0xC9);
        cpu.pc = 0x0100;
        cpu.sp = 0xFFFC;
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0200);
        assert_eq!(cpu.sp, 0xFFFE);
        assert_eq!(cpu.af, 0x01B0); // flags untouched

        // Conditional variants: (opcode, af that takes it, af that skips it)
        let cases = [
            (0xC0u8, 0x0000, 0x0080), // RET NZ
            (0xC8, 0x0080, 0x0000),   // RET Z
            (0xD0, 0x0000, 0x0010),   // RET NC
            (0xD8, 0x0010, 0x0000),   // RET C
            // 0xE0/0xF0 are LDH on DMG (SGB-only RET PO/P not tested)
            (0xE8, 0x0040, 0x0000), // RET PE
            (0xF8, 0x0040, 0x0000), // RET M
        ];
        for (op, taken_af, skip_af) in cases {
            // taken: PC gets the stack top (SP at the low byte, as PUSH leaves it)
            bus.write(0xFFFD, 0x03);
            bus.write(0xFFFC, 0x00);
            bus.write(0x0100, op);
            cpu.pc = 0x0100;
            cpu.sp = 0xFFFC;
            cpu.af = taken_af;
            cpu.step(&mut bus);
            assert_eq!(cpu.pc, 0x0300, "op {op:#04x} taken");
            assert_eq!(cpu.sp, 0xFFFE);

            // skipped: PC only advances past the opcode, SP untouched
            bus.write(0x0100, op);
            cpu.pc = 0x0100;
            cpu.af = skip_af;
            cpu.step(&mut bus);
            assert_eq!(cpu.pc, 0x0101, "op {op:#04x} skipped");
            assert_eq!(cpu.sp, 0xFFFE); // unchanged by a skipped RET
        }
    }

    #[test]
    fn call_ops() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();

        // Unconditional CALL (0xCD) to 0x0300: return addr is PC after the 3-byte instruction
        bus.write(0x0100, 0xCD);
        bus.write(0x0101, 0x00);
        bus.write(0x0102, 0x03);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0300);
        assert_eq!(cpu.sp, 0xFFFC);
        assert_eq!(bus.read(0xFFFD), 0x01); // hi byte of 0x0103 at the higher address
        assert_eq!(bus.read(0xFFFC), 0x03);
        assert_eq!(cpu.af, 0x01B0); // flags untouched

        // Conditional variants: (opcode, af that takes it, af that skips it)
        let cases = [
            (0xC4u8, 0x0000, 0x0080), // CALL NZ
            (0xCC, 0x0080, 0x0000),   // CALL Z
            (0xD4, 0x0000, 0x0010),   // CALL NC
            (0xDC, 0x0010, 0x0000),   // CALL C
            (0xE4, 0x0000, 0x0040),   // CALL PO (N clear)
            (0xEC, 0x0040, 0x0000),   // CALL PE
            (0xF4, 0x0000, 0x0040),   // CALL P (N clear)
            (0xFC, 0x0040, 0x0000),   // CALL M
        ];
        for (op, taken_af, skip_af) in cases {
            bus.write(0x0100, op);
            bus.write(0x0101, 0x00);
            bus.write(0x0102, 0x04);

            // taken: PC = target, return addr 0x0103 pushed, SP decremented by 2
            cpu.pc = 0x0100;
            cpu.sp = 0xFFFE;
            cpu.af = taken_af;
            cpu.step(&mut bus);
            assert_eq!(cpu.pc, 0x0400, "op {op:#04x} taken");
            assert_eq!(cpu.sp, 0xFFFC);
            assert_eq!(bus.read(0xFFFD), 0x01);
            assert_eq!(bus.read(0xFFFC), 0x03);

            // skipped: PC advances past the full 3-byte instruction, SP untouched
            cpu.pc = 0x0100;
            cpu.sp = 0xFFFE;
            cpu.af = skip_af;
            cpu.step(&mut bus);
            assert_eq!(cpu.pc, 0x0103, "op {op:#04x} skipped");
            assert_eq!(cpu.sp, 0xFFFE);
        }
    }

    #[test]
    fn rst_ops() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();

        // (opcode, vector)
        let cases = [
            (0xC7u8, 0x0000),
            (0xCF, 0x0008),
            (0xD7, 0x0010),
            (0xDF, 0x0018),
            (0xE7, 0x0020),
            (0xEF, 0x0028),
            (0xF7, 0x0030),
            (0xFF, 0x0038),
        ];
        for (op, vector) in cases {
            // RST is 1 byte: pushes PC after the opcode (0x0101), jumps to the vector
            bus.write(0x0100, op);
            cpu.pc = 0x0100;
            cpu.sp = 0xFFFE;
            cpu.af = 0x01B0;
            cpu.step(&mut bus);
            assert_eq!(cpu.pc, vector, "op {op:#04x}");
            assert_eq!(cpu.sp, 0xFFFC);
            assert_eq!(bus.read(0xFFFD), 0x01, "hi byte at the higher address");
            assert_eq!(bus.read(0xFFFC), 0x01, "lo byte of 0x0101");
            assert_eq!(cpu.af, 0x01B0); // flags untouched
        }
    }

    #[test]
    fn jump_ops() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        cpu.af = 0x99F0; // distinctive: all four flags set; jumps must not touch them

        // JP nn (0xC3) to 0x0300
        bus.write(0x0100, 0xC3);
        bus.write(0x0101, 0x00);
        bus.write(0x0102, 0x03);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0300);
        assert_eq!(cpu.af, 0x99F0);

        // JR e8 forward (0x18): target = PC after opcode+imm (0x0202) + 5
        bus.write(0x0200, 0x18);
        bus.write(0x0201, 0x05);
        cpu.pc = 0x0200;
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0207);

        // JR e8 backward: 0x0302 + (-2) = 0x0300
        bus.write(0x0300, 0x18);
        bus.write(0x0301, 0xFE);
        cpu.pc = 0x0300;
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0300);

        // JR wraps through zero: opcode at 0xFFFF, imm at 0x0000, PC after = 0x0001, +2
        bus.write(0xFFFF, 0x18);
        bus.write(0x0000, 0x02);
        cpu.pc = 0xFFFF;
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0003);
        assert_eq!(cpu.af, 0x99F0); // still untouched after four jumps

        // JP HL (0xE9)
        bus.write(0x0400, 0xE9);
        cpu.pc = 0x0400;
        cpu.hl = 0x1234;
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x1234);
        assert_eq!(cpu.af, 0x99F0);
    }

    #[test]
    fn cond_jumps() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();

        // JP cc,nn: (opcode, af that takes it, af that skips it)
        let jp_cases = [
            (0xC2u8, 0x0000, 0x0080), // JP NZ: taken when Z clear
            (0xCA, 0x0080, 0x0000),   // JP Z: taken when Z set
            (0xD2, 0x0000, 0x0010),   // JP NC: taken when C clear
            (0xDA, 0x0010, 0x0000),   // JP C: taken when C set
        ];
        for (op, taken_af, skip_af) in jp_cases {
            bus.write(0x0100, op);
            bus.write(0x0101, 0x00);
            bus.write(0x0102, 0x03);

            // taken: jump to 0x0300
            cpu.pc = 0x0100;
            cpu.af = taken_af;
            cpu.step(&mut bus);
            assert_eq!(cpu.pc, 0x0300, "op {op:#04x} taken");

            // not taken: PC skips the full 3 bytes
            cpu.pc = 0x0100;
            cpu.af = skip_af;
            cpu.step(&mut bus);
            assert_eq!(cpu.pc, 0x0103, "op {op:#04x} not taken");
        }

        // JR NZ forward: opcode at 0x0200, e = 5 → taken 0x0207, not taken 0x0202
        bus.write(0x0200, 0x20);
        bus.write(0x0201, 0x05);
        cpu.pc = 0x0200;
        cpu.af = 0x0000; // Z clear → taken
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0207);
        cpu.pc = 0x0200;
        cpu.af = 0x0080; // Z set → not taken, PC past opcode+imm
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0202);

        // JR Z backward: opcode at 0x0300, e = -2 → taken lands back on 0x0300
        bus.write(0x0300, 0x28);
        bus.write(0x0301, 0xFE);
        cpu.pc = 0x0300;
        cpu.af = 0x0080;
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0300);

        // JR NC taken when C clear: 0x0502 + 3 = 0x0505
        bus.write(0x0500, 0x30);
        bus.write(0x0501, 0x03);
        cpu.pc = 0x0500;
        cpu.af = 0x0000;
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0505);

        // JR C taken when C set: 0x0602 + 2 = 0x0604; not taken → 0x0602
        bus.write(0x0600, 0x38);
        bus.write(0x0601, 0x02);
        cpu.pc = 0x0600;
        cpu.af = 0x0010;
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0604);
        cpu.pc = 0x0600;
        cpu.af = 0x0000; // C clear → not taken
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0602);

        // jumps never touch flags: af is still the last value we set
        assert_eq!(cpu.af, 0x0000);
    }

    #[test]
    fn add_adc() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // (op, af_in [A in high byte], operand, expected af).
        // ADD cases start with N set (0x0040) to prove N is cleared; ADC cases
        // with carry-in start with C set (0x0010).
        let cases = [
            // ADD A,r — Z/N/H/C transitions
            (0x80u8, 0x0140, 0x01, 0x0200), // ADD A,B: 1+1, no carries
            (0x81, 0xFF40, 0x01, 0x00B0),   // ADD A,C: Z, H (F+1), C (0x100)
            (0x82, 0x0840, 0x09, 0x1120),   // ADD A,D: H (8+9), C clear
            (0x83, 0x0F40, 0x01, 0x1020),   // ADD A,E: H (F+1), C clear
            (0x84, 0x0040, 0x00, 0x0080),   // ADD A,H: Z (0+0)
            (0x85, 0x8040, 0x80, 0x0090),   // ADD A,L: Z, C (nibbles 0+0, no H)
            (0x86, 0x0140, 0x02, 0x0300),   // ADD A,(HL): memory operand
            (0x87, 0x0140, 0x00, 0x0200),   // ADD A,A: A+A
            // ADC A,r — carry_in joins the sum, H can come from it
            (0x88, 0x0100, 0x01, 0x0200), // ADC A,B, C clear: same as ADD
            (0x89, 0x0110, 0x01, 0x0300), // ADC A,C, C set: 1+1+1
            (0x8A, 0x0810, 0x09, 0x1220), // ADC A,D: H from 8+9+carry-in
            (0x8B, 0xFF10, 0x00, 0x00B0), // ADC A,E: FF+0+1 → Z, H, C
            (0x8C, 0x7F00, 0x01, 0x8020), // ADC A,H, C clear: 7F+1, H from F+1
            (0x8D, 0x0F10, 0x01, 0x1120), // ADC A,L: H from F+1+carry-in
            (0x8E, 0xFE10, 0x01, 0x00B0), // ADC A,(HL): FE+1+1 → Z, H, C
            (0x8F, 0x0110, 0x00, 0x0300), // ADC A,A: A+A+1
        ];
        for (op, af_in, operand, expected) in cases {
            bus.write(0x0100, op);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.bc = 0;
            cpu.de = 0;
            cpu.hl = 0xC000;
            match op & 7 {
                0 => cpu.bc = (operand as u16) << 8, // B
                1 => cpu.bc = operand as u16,        // C
                2 => cpu.de = (operand as u16) << 8, // D
                3 => cpu.de = operand as u16,        // E
                4 => cpu.hl = (operand as u16) << 8, // H
                5 => cpu.hl = operand as u16,        // L
                6 => bus.write(0xC000, operand),     // (HL)
                _ => {}                              // 7 = A, already in af_in
            }
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "op {op:#04x}");
            assert_eq!(cpu.pc, 0x0101);
        }
    }

    #[test]
    fn sub_sbc() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // (op, af_in [A in high byte], operand, expected af).
        // SUB cases start with N clear (0x0040 not set) to prove N is set;
        // SBC cases with carry-in start with C set (0x0010).
        let cases = [
            // SUB A,r — Z/N/H/C transitions
            (0x90u8, 0x0500, 0x03, 0x0240), // SUB A,B: 5-3, no carries
            (0x91, 0x0100, 0x02, 0xFF70),   // SUB A,C: 1-2 → H, C
            (0x92, 0x0000, 0x10, 0xF050),   // SUB A,D: 0-0x10 → C only
            (0x93, 0x0F00, 0x01, 0x0E40),   // SUB A,E: F-1 → no H/C
            (0x94, 0x3000, 0x30, 0x00C0),   // SUB A,H: 0x30-0x30 → Z
            (0x95, 0x0510, 0x05, 0x00C0),   // SUB A,L with C set: ignored → Z
            (0x96, 0x8000, 0x01, 0x7F60),   // SUB A,(HL): 0x80-1 → H only
            (0x97, 0x4200, 0x00, 0x00C0),   // SUB A,A: 0x42-0x42 → Z
            // SBC A,r — carry_in joins the subtraction
            (0x98, 0x0500, 0x03, 0x0240), // SBC A,B, C clear: same as SUB
            (0x99, 0x0510, 0x03, 0x0140), // SBC A,C, C set: 5-3-1
            (0x9A, 0x0110, 0x00, 0x00C0), // SBC A,D, C set: 1-0-1 → Z
            (0x9B, 0x1010, 0x01, 0x0E60), // SBC A,E: 0x10-1-1 → H from carry_in, C clear
            (0x9C, 0x0010, 0x01, 0xFE70), // SBC A,H: 0-1-1 → H, C
            (0x9D, 0x0010, 0x00, 0xFF70), // SBC A,L: 0-0-1 → H, C
            (0x9E, 0x8010, 0x80, 0xFF70), // SBC A,(HL): 0x80-0x80-1 → H, C
            (0x9F, 0x4200, 0x00, 0x00C0), // SBC A,A, C clear: 0x42-0x42 → Z
        ];
        for (op, af_in, operand, expected) in cases {
            bus.write(0x0100, op);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.bc = 0;
            cpu.de = 0;
            cpu.hl = 0xC000;
            match op & 7 {
                0 => cpu.bc = (operand as u16) << 8, // B
                1 => cpu.bc = operand as u16,        // C
                2 => cpu.de = (operand as u16) << 8, // D
                3 => cpu.de = operand as u16,        // E
                4 => cpu.hl = (operand as u16) << 8, // H
                5 => cpu.hl = operand as u16,        // L
                6 => bus.write(0xC000, operand),     // (HL)
                _ => {}                              // 7 = A, already in af_in
            }
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "op {op:#04x}");
            assert_eq!(cpu.pc, 0x0101);
        }
    }

    #[test]
    fn and_xor_or() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // (op, af_in [A in high byte], operand, expected af).
        // AND cases start with N and/or C set to prove both are cleared;
        // H is always set for AND. XOR/OR cases prove H/C stay clear.
        let cases = [
            // AND A,r — Z/N/H/C transitions
            (0xA0u8, 0x0150, 0x01, 0x0120), // AND A,B: 1&1, H set, N/C cleared
            (0xA1, 0x0F00, 0xF0, 0x00A0),   // AND A,C: 0x0F&0xF0 → Z, H
            (0xA2, 0x0500, 0x03, 0x0120),   // AND A,D: 5&3 → H only
            (0xA3, 0x0C00, 0x0A, 0x0820),   // AND A,E: 0xC&0xA → H only
            (0xA4, 0x0050, 0xFF, 0x00A0),   // AND A,H: 0&0xFF → Z, H, N/C cleared
            (0xA5, 0x8000, 0x80, 0x8020),   // AND A,L: 0x80&0x80 → H only
            (0xA6, 0x0050, 0x0F, 0x00A0),   // AND A,(HL): memory operand → Z, H
            (0xA7, 0x1100, 0x00, 0x1120),   // AND A,A: A&A → H only
            // XOR A,r — H/C clear, Z on zero
            (0xA8, 0x0150, 0x01, 0x0080), // XOR A,B: 1^1 → Z, N/C cleared
            (0xA9, 0xFF00, 0x0F, 0xF000), // XOR A,C: 0xFF^0x0F → no flags
            (0xAA, 0x0500, 0x05, 0x0080), // XOR A,D: 5^5 → Z
            (0xAB, 0x0C50, 0x0A, 0x0600), // XOR A,E: C set ignored → 0xC^0xA
            (0xAC, 0x0000, 0xFF, 0xFF00), // XOR A,H: 0^0xFF
            (0xAD, 0x8000, 0x80, 0x0080), // XOR A,L: 0x80^0x80 → Z
            (0xAE, 0x1000, 0x0F, 0x1F00), // XOR A,(HL): memory operand
            (0xAF, 0x0550, 0x00, 0x0080), // XOR A,A: A^A → Z, N/C cleared
            // OR A,r — H/C clear, Z on zero
            (0xB0u8, 0x0100, 0x02, 0x0300), // OR A,B: 1|2
            (0xB1, 0xF050, 0x0F, 0xFF00),   // OR A,C: N/C set cleared → 0xF0|0x0F
            (0xB2, 0x0000, 0x00, 0x0080),   // OR A,D: 0|0 → Z
            (0xB3, 0x0800, 0x08, 0x0800),   // OR A,E: 8|8
            (0xB4, 0x0050, 0x80, 0x8000),   // OR A,H: C set cleared
            (0xB5, 0x0100, 0x01, 0x0100),   // OR A,L: 1|1
            (0xB6, 0x0000, 0xA5, 0xA500),   // OR A,(HL): memory operand
            (0xB7, 0x0110, 0x00, 0x0100),   // OR A,A: C set cleared
        ];
        for (op, af_in, operand, expected) in cases {
            bus.write(0x0100, op);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.bc = 0;
            cpu.de = 0;
            cpu.hl = 0xC000;
            match op & 7 {
                0 => cpu.bc = (operand as u16) << 8, // B
                1 => cpu.bc = operand as u16,        // C
                2 => cpu.de = (operand as u16) << 8, // D
                3 => cpu.de = operand as u16,        // E
                4 => cpu.hl = (operand as u16) << 8, // H
                5 => cpu.hl = operand as u16,        // L
                6 => bus.write(0xC000, operand),     // (HL)
                _ => {}                              // 7 = A, already in af_in
            }
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "op {op:#04x}");
            assert_eq!(cpu.pc, 0x0101);
        }
    }

    #[test]
    fn cp_ops() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // (op, af_in [A in high byte], operand, expected af).
        // CP keeps A: every expected af retains the A byte.
        // Rows cover each flag both ways: Z set (0xBC/0xBF) and cleared (0xB8);
        // N always set (inputs start with N clear); H set (0xB9/0xBE) and
        // cleared-from-set (0xBB); C set (0xB9/0xBA) and cleared-from-set (0xBB/0xBD).
        let cases = [
            (0xB8u8, 0x0580, 0x03, 0x0540), // CP A,B: Z cleared, N set, A kept
            (0xB9, 0x0100, 0x02, 0x0170),   // CP A,C: 1 vs 2 → H, C
            (0xBA, 0x0000, 0x10, 0x0050),   // CP A,D: 0 vs 0x10 → C only
            (0xBB, 0x0F30, 0x01, 0x0F40),   // CP A,E: H/C were set → cleared
            (0xBC, 0x3000, 0x30, 0x30C0),   // CP A,H: 0x30 vs 0x30 → Z
            (0xBD, 0x0510, 0x05, 0x05C0),   // CP A,L: C was set → cleared, Z
            (0xBE, 0x8000, 0x01, 0x8060),   // CP A,(HL): 0 vs 1 → H only
            (0xBF, 0x4200, 0x00, 0x42C0),   // CP A,A: A vs A → Z
        ];
        for (op, af_in, operand, expected) in cases {
            bus.write(0x0100, op);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.bc = 0;
            cpu.de = 0;
            cpu.hl = 0xC000;
            match op & 7 {
                0 => cpu.bc = (operand as u16) << 8, // B
                1 => cpu.bc = operand as u16,        // C
                2 => cpu.de = (operand as u16) << 8, // D
                3 => cpu.de = operand as u16,        // E
                4 => cpu.hl = (operand as u16) << 8, // H
                5 => cpu.hl = operand as u16,        // L
                6 => bus.write(0xC000, operand),     // (HL)
                _ => {}                              // 7 = A, already in af_in
            }
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "op {op:#04x}");
            assert_eq!(cpu.pc, 0x0101);
        }
    }

    #[test]
    fn inc_dec_r() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // (op, af_in, initial v, expected af, expected register value).
        // C always preserved from af_in; N: set for DEC (odd op), cleared for
        // INC; H: carry when v&0xF==0xF (INC), borrow when v&0xF==0 (DEC);
        // Z: result==0. Rows cover every flag both ways: Z set (0x04/0x05)
        // and cleared-from-set (0x1C); N set-from-clear (0x05) and
        // cleared-from-set (0x04); H set (0x04/0x0D) and cleared-from-set
        // (0x14/0x15); C preserved set (0x04/0x14/0x1D) and preserved clear.
        let cases = [
            (0x04u8, 0x0590, 0xFF, 0x05B0, 0x00), // INC B: Z↑ H↑ N↓ C kept
            (0x0C, 0x0000, 0x07, 0x0000, 0x08),   // INC C: all clear
            (0x14, 0x0030, 0x01, 0x0010, 0x02),   // INC D: H was set → cleared, C kept
            (0x1C, 0x0080, 0x05, 0x0000, 0x06),   // INC E: Z was set → cleared
            (0x24, 0x0000, 0x0F, 0x0020, 0x10),   // INC H: H carry
            (0x2C, 0x0000, 0x10, 0x0000, 0x11),   // INC L
            (0x34, 0x0000, 0x0F, 0x0020, 0x10),   // INC (HL)
            (0x3C, 0x0000, 0x00, 0x0100, 0x01),   // INC A: result into A
            (0x05, 0x0000, 0x01, 0x00C0, 0x00),   // DEC B: Z↑ N↑, no H (nibble 1, no borrow)
            (0x0D, 0x0000, 0x10, 0x0060, 0x0F),   // DEC C: N↑ H borrow
            (0x15, 0x0020, 0x11, 0x0040, 0x10),   // DEC D: H was set → cleared, N↑
            (0x1D, 0x0010, 0x0F, 0x0050, 0x0E),   // DEC E: C kept, N↑
            (0x25, 0x0000, 0x20, 0x0060, 0x1F),   // DEC H: H borrow
            (0x2D, 0x0000, 0x21, 0x0040, 0x20),   // DEC L: no borrow
            (0x35, 0x0000, 0x30, 0x0060, 0x2F),   // DEC (HL): H borrow
            (0x3D, 0x4000, 0x40, 0x3F60, 0x3F),   // DEC A: result into A, H borrow
        ];
        for (op, af_in, v, expected_af, expected_r) in cases {
            bus.write(0x0100, op);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.bc = 0;
            cpu.de = 0;
            cpu.hl = 0xC000;
            match (op >> 3) & 7 {
                0 => cpu.bc = (v as u16) << 8,
                1 => cpu.bc = v as u16,
                2 => cpu.de = (v as u16) << 8,
                3 => cpu.de = v as u16,
                4 => cpu.hl = (v as u16) << 8,
                5 => cpu.hl = v as u16,
                6 => bus.write(0xC000, v),
                _ => {} // 7 = A, already in af_in
            }
            cpu.step(&mut bus);
            let i = (op >> 3) & 7;
            if i == 6 {
                assert_eq!(bus.read(0xC000), expected_r, "op {op:#04x}");
            } else {
                assert_eq!(cpu.get_r(i), expected_r, "op {op:#04x}");
            }
            assert_eq!(cpu.af, expected_af, "op {op:#04x}");
            assert_eq!(cpu.pc, 0x0101);
        }
    }

    #[test]
    fn rr16_ops() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();

        // INC BC (0x03) — flags untouched
        bus.write(0x0100, 0x03);
        cpu.bc = 0x1234;
        cpu.af = 0x99F0; // distinctive: all four flags set
        cpu.step(&mut bus);
        assert_eq!(cpu.bc, 0x1235);
        assert_eq!(cpu.pc, 0x0101);
        assert_eq!(cpu.af, 0x99F0);

        // INC SP wrap (0x33): 0xFFFF -> 0x0000
        bus.write(0x0101, 0x33);
        cpu.sp = 0xFFFF;
        cpu.pc = 0x0101;
        cpu.step(&mut bus);
        assert_eq!(cpu.sp, 0x0000);

        // DEC DE wrap (0x1B): 0x0000 -> 0xFFFF
        bus.write(0x0102, 0x1B);
        cpu.de = 0x0000;
        cpu.pc = 0x0102;
        cpu.step(&mut bus);
        assert_eq!(cpu.de, 0xFFFF);
        assert_eq!(cpu.af, 0x99F0); // DEC rr touches no flags either

        // INC HL wrap (0x23)
        bus.write(0x0103, 0x23);
        cpu.hl = 0xFFFF;
        cpu.pc = 0x0103;
        cpu.step(&mut bus);
        assert_eq!(cpu.hl, 0x0000);

        // ADD HL,BC (0x09): H set (carry out of bit 11), C clear, Z preserved, N cleared
        bus.write(0x0200, 0x09);
        cpu.pc = 0x0200;
        cpu.hl = 0x0FFF;
        cpu.bc = 0x0001;
        cpu.af = 0x9980; // A=0x99, Z set only
        cpu.step(&mut bus);
        assert_eq!(cpu.hl, 0x1000);
        assert_eq!(cpu.af, 0x99A0); // Z kept, N cleared, H set, C clear

        // ADD HL,SP (0x39): C set (carry out of bit 15), H clear, Z preserved
        bus.write(0x0300, 0x39);
        cpu.pc = 0x0300;
        cpu.hl = 0x8000;
        cpu.sp = 0x8000;
        cpu.af = 0x0080; // Z set only
        cpu.step(&mut bus);
        assert_eq!(cpu.hl, 0x0000);
        assert_eq!(cpu.af, 0x0090); // Z kept, C set; H clear

        // ADD HL,HL (0x29): no carries, Z stays clear
        bus.write(0x0400, 0x29);
        cpu.pc = 0x0400;
        cpu.hl = 0x1234;
        cpu.af = 0x0000;
        cpu.step(&mut bus);
        assert_eq!(cpu.hl, 0x2468);
        assert_eq!(cpu.af, 0x0000);

        // ADD HL,DE (0x19): H and C both set (0x001 + 0xFFF)
        bus.write(0x0500, 0x19);
        cpu.pc = 0x0500;
        cpu.hl = 0x0001;
        cpu.de = 0xFFFF;
        cpu.step(&mut bus);
        assert_eq!(cpu.hl, 0x0000);
        assert_eq!(cpu.af & 0x0030, 0x0030); // H and C set, Z still clear

        // LD SP,HL (0xF9) — flags untouched
        bus.write(0x0600, 0xF9);
        cpu.pc = 0x0600;
        cpu.hl = 0xFFFA;
        cpu.step(&mut bus);
        assert_eq!(cpu.sp, 0xFFFA);
        assert_eq!(cpu.af, 0x0030); // C+H from the previous ADD survive
    }

    #[test]
    fn cb_rotates() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // (cb sub-opcode, af_in [A in high byte], expected af). N/H are always
        // cleared, Z = (result == 0); C = bit rotated out. RLA/RRA rows prove
        // old C rotates in.
        let cases = [
            (0x07u8, 0x81F0, 0x0310), // RLCA 0x81 → 0x03, C out 1; Z/N/H cleared
            (0x07, 0x00B0, 0x0080),   // RLCA 0x00 → 0x00: Z set on zero result
            (0x0F, 0x0100, 0x8010),   // RRCA 0x01 → 0x80, C out 1
            (0x0F, 0x00B0, 0x0080),   // RRCA 0x00 → 0x00: Z set, H/C cleared, no carry
            (0x17, 0xC000, 0x8010),   // RLA 0xC0 (C=0) → 0x80, C out 1
            (0x17, 0x0110, 0x0300),   // RLA 0x01 (C=1) → 0x03: old C rotated in, C out 0
            (0x1F, 0x0100, 0x0090),   // RRA 0x01 → 0x00: Z set, C out 1
            (0x1F, 0x0210, 0x8100),   // RRA 0x02 (C=1) → 0x81: old C rotated in, C out 0
        ];
        for (sub, af_in, expected) in cases {
            bus.write(0x0100, 0xCB);
            bus.write(0x0101, sub);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "CB {sub:#04x}");
            assert_eq!(cpu.pc, 0x0102);
        }
    }

    #[test]
    fn main_rotates() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // Main-table RLCA/RRCA/RLA/RRA: same math as CB, 1-byte opcodes.
        // RLA/RRA rows prove old C rotates in; C = bit rotated out.
        let cases = [
            (0x07u8, 0x81F0, 0x0310), // RLCA 0x81 → 0x03, C out 1
            (0x0F, 0x0100, 0x8010),   // RRCA 0x01 → 0x80, C out 1
            (0x17, 0xC000, 0x8010),   // RLA 0xC0 (C=0) → 0x80, C out 1
            (0x17, 0x0110, 0x0300),   // RLA 0x01 (C=1) → 0x03: old C in, C out 0
            (0x1F, 0x0100, 0x0090),   // RRA 0x01 → 0x00: Z set, C out 1
            (0x1F, 0x0210, 0x8100),   // RRA 0x02 (C=1) → 0x81: old C in, C out 0
        ];
        for (op, af_in, expected) in cases {
            bus.write(0x0100, op);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "main {op:#04x}");
            assert_eq!(cpu.pc, 0x0101);
        }
    }

    #[test]
    fn ld_hl_n_ldi_ldd() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // LD (HL),n: imm8 -> [HL], flags untouched, 2-byte opcode
        cpu.hl = 0xC100;
        cpu.af = 0x12B0; // A=0x12, Z/H/C set
        bus.write(0x0100, 0x36);
        bus.write(0x0101, 0x42);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0xC100), 0x42);
        assert_eq!(cpu.af, 0x12B0);
        assert_eq!(cpu.pc, 0x0102);

        // LDI write: [HL] <- A, HL 0xFFFF wraps to 0x0000, flags untouched
        cpu.hl = 0xFFFF;
        cpu.af = 0x12B0;
        bus.write(0x0100, 0x22);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0xFFFF), 0x12);
        assert_eq!(cpu.hl, 0x0000);
        assert_eq!(cpu.af, 0x12B0);
        assert_eq!(cpu.pc, 0x0101);

        // LDD write: [HL] <- A, HL--
        cpu.hl = 0xC100;
        cpu.af = 0x34B0; // A=0x34
        bus.write(0x0100, 0x32);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0xC100), 0x34);
        assert_eq!(cpu.hl, 0xC0FF);
        assert_eq!(cpu.af, 0x34B0);

        // LDI read: A <- [HL], HL++, flags untouched
        cpu.hl = 0xC100;
        bus.write(0xC100, 0x7E);
        cpu.af = 0x00B0; // A=0x00, Z/H/C set
        bus.write(0x0100, 0x2A);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x7EB0); // A <- 0x7E, flags kept
        assert_eq!(cpu.hl, 0xC101);

        // LDD read: A <- [HL], HL 0x0000 wraps to 0xFFFF
        cpu.hl = 0x0000;
        bus.write(0x0000, 0x33);
        cpu.af = 0x00B0;
        bus.write(0x0100, 0x3A);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x33B0);
        assert_eq!(cpu.hl, 0xFFFF);

        // Round-trip: LDI writes A, LDI reads it back at the same address
        cpu.hl = 0xC200;
        cpu.af = 0xAB00;
        bus.write(0x0100, 0x22);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0xC200), 0xAB);
        cpu.hl = 0xC200;
        cpu.af = 0x0000;
        bus.write(0x0100, 0x2A);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0xAB00);
    }

    #[test]
    fn ld_bc_de_a16() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        cpu.pc = 0x0100;

        // LD (BC),A (0x02): A -> [BC], flags untouched
        cpu.bc = 0xC100;
        cpu.af = 0x42B0; // A=0x42, Z/H/C set
        bus.write(0x0100, 0x02);
        cpu.step(&mut bus);
        assert_eq!(bus.read(0xC100), 0x42);
        assert_eq!(cpu.af, 0x42B0);
        assert_eq!(cpu.pc, 0x0101);

        // LD (DE),A (0x12)
        cpu.de = 0xC200;
        cpu.af = 0x34B0;
        bus.write(0x0100, 0x12);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0xC200), 0x34);
        assert_eq!(cpu.af, 0x34B0);

        // LD A,(BC) (0x0A): [BC] -> A, flags untouched
        cpu.bc = 0xC100;
        bus.write(0xC100, 0x99);
        cpu.af = 0x00B0;
        bus.write(0x0100, 0x0A);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x99B0);
        assert_eq!(cpu.pc, 0x0101);

        // LD A,(DE) (0x1A)
        cpu.de = 0xC200;
        bus.write(0xC200, 0x77);
        cpu.af = 0x00B0;
        bus.write(0x0100, 0x1A);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x77B0);

        // LD (a16),A (0xEA): imm16 little-endian, 3-byte opcode
        cpu.af = 0x5AB0;
        bus.write(0x0100, 0xEA);
        bus.write(0x0101, 0x00);
        bus.write(0x0102, 0xC3); // addr = 0xC300
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0xC300), 0x5A);
        assert_eq!(cpu.af, 0x5AB0);
        assert_eq!(cpu.pc, 0x0103);

        // LD A,(a16) (0xFA)
        bus.write(0xC300, 0x21);
        cpu.af = 0x00B0;
        bus.write(0x0100, 0xFA);
        bus.write(0x0101, 0x00);
        bus.write(0x0102, 0xC3);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x21B0);
        assert_eq!(cpu.pc, 0x0103);
    }

    #[test]
    fn alu_imm() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        cpu.pc = 0x0100;

        // ADD A,n (0xC6): H = nibble carry, C = bit-7 carry; N/Z clear
        cpu.af = 0x0FB0; // A=0x0F, old H/C set (must be recomputed)
        bus.write(0x0100, 0xC6);
        bus.write(0x0101, 0x01);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x1020); // 0x0F+0x01=0x10: H set, no C/Z
        assert_eq!(cpu.pc, 0x0102);

        cpu.af = 0xFF00;
        bus.write(0x0100, 0xC6);
        bus.write(0x0101, 0x02);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x0130); // 0x101: result 0x01, H+C set

        // ADC A,n (0xCE): carry_in comes from the C flag
        cpu.af = 0x5010; // C set
        bus.write(0x0100, 0xCE);
        bus.write(0x0101, 0x10);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x6100); // 0x50+0x10+1=0x61: no H/C

        cpu.af = 0xFF10;
        bus.write(0x0100, 0xCE);
        bus.write(0x0101, 0x01);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x0130); // 0xFF+0x01+1=0x101: H+C set

        // SUB A,n (0xD6): N set, H/C = borrows
        cpu.af = 0x5000;
        bus.write(0x0100, 0xD6);
        bus.write(0x0101, 0x30);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x2040); // 0x20, no borrows, N set

        // SBC A,n (0xDE): carry_in from C
        cpu.af = 0x5010; // C set
        bus.write(0x0100, 0xDE);
        bus.write(0x0101, 0x20);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x2F60); // 0x50-0x20-1=0x2F: H set, C clear

        cpu.af = 0x2000; // C clear
        bus.write(0x0100, 0xDE);
        bus.write(0x0101, 0x30);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0xF050); // wraps to 0xF0, C set

        // AND A,n (0xE6): H set, N/C clear
        cpu.af = 0xF010; // C set
        bus.write(0x0100, 0xE6);
        bus.write(0x0101, 0x3C);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x3020); // 0xF0 & 0x3C = 0x30

        // XOR A,n (0xEE): Z set on zero, H/N/C clear
        cpu.af = 0xFF10;
        bus.write(0x0100, 0xEE);
        bus.write(0x0101, 0xFF);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x0080); // 0xFF ^ 0xFF = 0

        // OR A,n (0xF6): H/N/C clear
        cpu.af = 0xF010;
        bus.write(0x0100, 0xF6);
        bus.write(0x0101, 0x0F);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0xFF00); // 0xF0 | 0x0F = 0xFF

        // CP A,n (0xFE): Z on equal, N set, A unchanged
        cpu.af = 0x5000;
        bus.write(0x0100, 0xFE);
        bus.write(0x0101, 0x50);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x50C0); // Z+N set, H/C clear

        cpu.af = 0x1000;
        bus.write(0x0100, 0xFE);
        bus.write(0x0101, 0x21);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(cpu.af, 0x1070); // 0x10 vs 0x21: H+C+N set, no Z
    }

    #[test]
    fn cb_shifts() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // Shifts on A (sub & 7 == 7). Inputs start with flags set so the Z/H
        // clearing is observable; Z must set on zero results. C = shifted-out bit.
        let cases = [
            (0x27u8, 0x81F0, 0x0210), // SLA 0x81 → 0x02, C out 1, Z/N/H cleared
            (0x27, 0x00F0, 0x0080),   // SLA 0x00 → 0x00: Z set, C clear
            (0x2F, 0x81F0, 0xC010),   // SRA 0x81 → 0xC0: sign bit kept, C out 1
            (0x3F, 0x01F0, 0x0090),   // SRL 0x01 → 0x00: Z set, C out 1
            (0x37, 0x1200, 0x2100),   // SWAP 0x12 → 0x21: nibbles swapped, C clear
            (0x37, 0x00F0, 0x0080),   // SWAP 0x00 → 0x00: Z set
        ];
        for (sub, af_in, expected) in cases {
            bus.write(0x0100, 0xCB);
            bus.write(0x0101, sub);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "CB {sub:#04x}");
            assert_eq!(cpu.pc, 0x0102);
        }

        // SLA B (0x20): B = 0xC0 → 0x80, C = 1 (bit 7 out); A and other regs untouched
        bus.write(0x0200, 0xCB);
        bus.write(0x0201, 0x20);
        cpu.pc = 0x0200;
        cpu.bc = 0xC000;
        cpu.af = 0x5A00;
        cpu.step(&mut bus);
        assert_eq!(cpu.bc, 0x8000);
        assert_eq!(cpu.af, 0x5A10);

        // SLA (HL) (0x26): mem[0x0400] = 0xC0 → 0x80, C = 1; A preserved in af
        bus.write(0x0300, 0xCB);
        bus.write(0x0301, 0x26);
        bus.write(0x0400, 0xC0);
        cpu.pc = 0x0300;
        cpu.hl = 0x0400;
        cpu.af = 0x5AF0;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0x0400), 0x80);
        assert_eq!(cpu.hl, 0x0400);
        assert_eq!(cpu.af, 0x5A10); // A byte kept, Z clear, C set
    }

    #[test]
    fn cb_rot_family() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // RLC/RRC/RL/RR r: kind via sub & 0x18; C = bit rotated out, old C
        // rotates in for RL/RR. Inputs start with flags set so N/H clearing is
        // observable; Z sets on zero results. PC resets before each step.
        // (sub, bc_in, af_in, bc_expected, af_expected)
        let cases = [
            (0x00u8, 0x8100, 0x5AF0, 0x0300, 0x5A10), // RLC B 0x81→0x03, C out 1
            (0x09, 0x0001, 0x5AF0, 0x0080, 0x5A10),   // RRC C 0x01→0x80, C out 1
            (0x10, 0x4000, 0x5AF0, 0x8100, 0x5A00),   // RL B 0x40→0x81 (old C in), C out 0
            (0x18, 0x0100, 0x5AF0, 0x8000, 0x5A10),   // RR B 0x01→0x80 (old C in), C out 1
            (0x00, 0x0000, 0x5A00, 0x0000, 0x5A80),   // RLC B 0x00→0x00, Z set
        ];
        for (sub, bc_in, af_in, bc_exp, af_exp) in cases {
            bus.write(0x0100, 0xCB);
            bus.write(0x0101, sub);
            cpu.pc = 0x0100;
            cpu.bc = bc_in;
            cpu.af = af_in;
            cpu.step(&mut bus);
            assert_eq!(cpu.bc, bc_exp, "CB {sub:#04x}");
            assert_eq!(cpu.af, af_exp, "CB {sub:#04x}");
            assert_eq!(cpu.pc, 0x0102);
        }

        // (HL) round-trip: RL then RR restores the byte; A preserved in af.
        bus.write(0x0100, 0xCB);
        bus.write(0x0101, 0x16); // RL (HL)
        bus.write(0x0400, 0x40);
        cpu.pc = 0x0100;
        cpu.hl = 0x0400;
        cpu.af = 0x5AF0; // C = 1
        cpu.step(&mut bus);
        assert_eq!(bus.read(0x0400), 0x81); // 0x40 << 1 | old C(1)
        assert_eq!(cpu.af, 0x5A00); // Z clear, C out = bit7 of 0x40 = 0
        bus.write(0x0100, 0xCB);
        bus.write(0x0101, 0x1E); // RR (HL)
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0x0400), 0x40); // round-trip restored
        assert_eq!(cpu.af, 0x5A10); // Z clear, C out = bit0 of 0x81 = 1
    }

    #[test]
    fn cb_bit() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // BIT b,r: Z = bit clear, N cleared, H set, C preserved; operand and A untouched.
        // (sub, af_in, expected_af) — BIT 7,A (0x7F) and BIT 0,A (0x47)
        let cases = [
            (0x7Fu8, 0x0010, 0x00B0), // BIT 7,A: bit7 of 0x00 clear -> Z set, C kept set
            (0x7F, 0x8050, 0x8030), // BIT 7,A: bit7 of 0x80 set -> Z clear, N cleared (was set), C kept
            (0x47, 0x0110, 0x0130), // BIT 0,A: bit0 of 0x01 set -> Z clear, C kept set
            (0x47, 0x0000, 0x00A0), // BIT 0,A: bit0 of 0x00 clear -> Z set, C kept clear
        ];
        for (sub, af_in, expected) in cases {
            bus.write(0x0100, 0xCB);
            bus.write(0x0101, sub);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "CB {sub:#04x}");
            assert_eq!(cpu.pc, 0x0102);
        }

        // BIT 3,B (0x58): B=0x08 bit3 set -> Z clear, H set; B and A untouched
        bus.write(0x0200, 0xCB);
        bus.write(0x0201, 0x58);
        cpu.pc = 0x0200;
        cpu.bc = 0x0800;
        cpu.af = 0x5A00;
        cpu.step(&mut bus);
        assert_eq!(cpu.bc, 0x0800);
        assert_eq!(cpu.af, 0x5A20); // A kept, H set, Z/N/C clear

        // BIT 5,(HL) (0x6E): mem[0x0400]=0x20 bit5 set -> Z clear; memory untouched
        bus.write(0x0300, 0xCB);
        bus.write(0x0301, 0x6E);
        bus.write(0x0400, 0x20);
        cpu.pc = 0x0300;
        cpu.hl = 0x0400;
        cpu.af = 0x5AF0;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0x0400), 0x20);
        assert_eq!(cpu.hl, 0x0400);
        assert_eq!(cpu.af, 0x5A30); // A kept, H set, C kept, Z/N clear
    }

    #[test]
    fn cb_res() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // RES b,r: clear bit b of r/(HL); flags untouched. Inputs start with
        // flags set (incl. C) so "untouched" is observable; A byte changes only for r == A.
        let cases = [
            (0xBFu8, 0x8050, 0x0050), // RES 7,A: 0x80 → 0x00, flags kept
            (0xBF, 0x7F50, 0x7F50),   // RES 7,A: bit7 already clear → 0x7F, flags kept
            (0x87, 0x0110, 0x0010),   // RES 0,A: 0x01 → 0x00, C kept
        ];
        for (sub, af_in, expected) in cases {
            bus.write(0x0100, 0xCB);
            bus.write(0x0101, sub);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "CB {sub:#04x}");
            assert_eq!(cpu.pc, 0x0102);
        }

        // RES 3,B (0x98): B=0x0F bit3 set → 0x07; af fully untouched
        bus.write(0x0200, 0xCB);
        bus.write(0x0201, 0x98);
        cpu.pc = 0x0200;
        cpu.bc = 0x0F00;
        cpu.af = 0x5A00;
        cpu.step(&mut bus);
        assert_eq!(cpu.bc, 0x0700);
        assert_eq!(cpu.af, 0x5A00);

        // RES 5,(HL) (0xAE): mem[0x0400]=0x30 bit5 set → 0x10; af untouched
        bus.write(0x0300, 0xCB);
        bus.write(0x0301, 0xAE);
        bus.write(0x0400, 0x30);
        cpu.pc = 0x0300;
        cpu.hl = 0x0400;
        cpu.af = 0x5AF0;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0x0400), 0x10);
        assert_eq!(cpu.af, 0x5AF0);
    }

    #[test]
    fn cb_set() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // SET b,r: set bit b of r/(HL); flags untouched. Inputs start with
        // flags set (incl. C) so "untouched" is observable; A byte changes only for r == A.
        let cases = [
            (0xFFu8, 0x8050, 0x8050), // SET 7,A: bit7 already set → 0x80, flags kept
            (0xFF, 0x0010, 0x8010),   // SET 7,A: 0x00 → 0x80, flags kept
            (0xC7, 0x0110, 0x0110),   // SET 0,A: 0x01 → 0x01, C kept set
        ];
        for (sub, af_in, expected) in cases {
            bus.write(0x0100, 0xCB);
            bus.write(0x0101, sub);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "CB {sub:#04x}");
            assert_eq!(cpu.pc, 0x0102);
        }

        // SET 3,B (0xD8): B=0x07 bit3 clear → 0x0F; af fully untouched
        bus.write(0x0200, 0xCB);
        bus.write(0x0201, 0xD8);
        cpu.pc = 0x0200;
        cpu.bc = 0x0700;
        cpu.af = 0x5A00;
        cpu.step(&mut bus);
        assert_eq!(cpu.bc, 0x0F00);
        assert_eq!(cpu.af, 0x5A00);

        // SET 5,(HL) (0xEE): mem[0x0400]=0x10 bit5 clear → 0x30; af untouched
        bus.write(0x0300, 0xCB);
        bus.write(0x0301, 0xEE);
        bus.write(0x0400, 0x10);
        cpu.pc = 0x0300;
        cpu.hl = 0x0400;
        cpu.af = 0x5AF0;
        cpu.step(&mut bus);
        assert_eq!(bus.read(0x0400), 0x30);
        assert_eq!(cpu.af, 0x5AF0);
    }

    #[test]
    fn daa() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // (af_in, expected_af): A = af_in >> 8. N=0 rows: +6 when H or low
        // nibble > 9, then -0x60 with C set when C or A > 0x9F. N=1 rows:
        // -6 when H, -0x60 when C, C kept. H always cleared, N preserved.
        let cases = [
            (0x0A00u16, 0x1000), // A=0x0A: nibble 10 > 9 → +6 → 0x10, no carry
            (0x1500, 0x1500),    // A=0x15: nibble 5, no flags → untouched
            (0x9020, 0x9600),    // A=0x90, H: +6 → 0x96 ≤ 0x9F → C stays 0
            (0x5010, 0xF010),    // A=0x50, C: -0x60 → 0xF0, C kept
            (0x9B20, 0x4110),    // A=0x9B, H: +6 → 0xA1 > 0x9F → C=1, 0x41
            (0x0000, 0x0080),    // A=0x00: zero result → Z set
            (0x3050, 0xD050),    // N=1, C: -0x60 → 0xD0, N+C kept
            (0x0F60, 0x0940),    // N=1, H: -6 → 0x09, C stays 0
            (0x6050, 0x00D0),    // N=1, C: -0x60 → 0x00, Z set, N+C kept
        ];
        for (af_in, expected) in cases {
            bus.write(0x0100, 0x27);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "DAA af_in={af_in:#06x}");
            assert_eq!(cpu.pc, 0x0101); // 1-byte opcode
        }
    }

    #[test]
    fn scf_ccf() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // (opcode, af_in, expected_af): SCF sets C, CCF toggles C; both clear
        // N/H and preserve Z and the A byte (mask 0xFF80 keeps A+Z only).
        let cases = [
            (0x37u8, 0x0080u16, 0x0090), // SCF: C set, Z preserved
            (0x37, 0x0000, 0x0010),      // SCF: Z stays clear, C set
            (0x37, 0x00F0, 0x0090),      // SCF: N/H cleared, Z preserved, C set
            (0x37, 0x1280, 0x1290),      // SCF: A byte kept (A=0x12), Z preserved
            (0x3F, 0x00B0, 0x0080),      // CCF: C 1→0, Z preserved, N/H cleared
            (0x3F, 0x0080, 0x0090),      // CCF: C 0→1, Z preserved
            (0x3F, 0x0000, 0x0010),      // CCF: C 0→1, Z stays clear
            (0x3F, 0x34B0, 0x3480),      // CCF: A kept (A=0x34), C 1→0
        ];
        for (opcode, af_in, expected) in cases {
            bus.write(0x0100, opcode);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "{opcode:#04x} af_in={af_in:#06x}");
            assert_eq!(cpu.pc, 0x0101); // 1-byte opcode
        }
    }

    #[test]
    fn cpl() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        // (af_in, expected_af): A complemented, Z = result==0, H set, N
        // cleared, C preserved (mask keeps only the C bit of af_in).
        let cases = [
            (0x0100u16, 0xFE20), // A 0x01→0xFE, Z clear, C stays clear, H set
            (0xFF00, 0x00A0),    // A 0xFF→0x00, Z set
            (0x0110, 0xFE30),    // C set preserved (H+C = 0x30)
            (0x0140, 0xFE20),    // N cleared, Z clear, C clear
            (0x0180, 0xFE20),    // input Z set, result nonzero → Z cleared
        ];
        for (af_in, expected) in cases {
            bus.write(0x0100, 0x2F);
            cpu.pc = 0x0100;
            cpu.af = af_in;
            cpu.step(&mut bus);
            assert_eq!(cpu.af, expected, "af_in={af_in:#06x}");
            assert_eq!(cpu.pc, 0x0101); // 1-byte opcode
        }
    }

    #[test]
    fn halt() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        assert!(!cpu.halted);
        bus.write(0x0100, 0x76);
        cpu.pc = 0x0100;
        cpu.step(&mut bus);
        assert!(cpu.halted);
        assert_eq!(cpu.pc, 0x0101); // HALT is 1 byte; PC advanced at fetch
                                    // Next step() must be a no-op while halted (no interrupt wake-up yet)
        bus.write(0x0101, 0x00); // would be a NOP if fetched; assert PC never moves
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x0101);
        assert!(cpu.halted);
    }

    #[test]
    fn ei_di() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        assert!(!cpu.ime);
        bus.write(0x0100, 0xFB); // EI
        cpu.step(&mut bus);
        assert!(!cpu.ime && cpu.ime_pending); // delay slot: not enabled until the next instruction
        assert_eq!(cpu.pc, 0x0101);
        bus.write(0x0101, 0xF3); // DI
        cpu.step(&mut bus);
        assert!(!cpu.ime); // pending EI consumed, then DI clears it
        assert_eq!(cpu.pc, 0x0102);
    }

    /// EI delay slot: interrupts enabled one instruction after EI.
    #[test]
    fn ei_delay_slot() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::reset();
        bus.write(0x0100, 0xFB); // EI
        bus.write(0x0101, 0x00); // NOP — the delayed slot
        cpu.step(&mut bus);
        assert!(!cpu.ime && cpu.ime_pending); // right after EI: not yet enabled
        cpu.step(&mut bus); // NOP executes, IME flips
        assert!(cpu.ime && !cpu.ime_pending);
        assert_eq!(cpu.pc, 0x0102);
        // EI followed by DI stays disabled (DI consumes the pending flag, then clears IME)
        bus.write(0x0102, 0xFB); // EI
        bus.write(0x0103, 0xF3); // DI
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        assert!(!cpu.ime && !cpu.ime_pending);
        assert_eq!(cpu.pc, 0x0104);
    }

    /// Every byte 0x00–0xFF and every 0xCB byte must dispatch: either execute
    /// or trap via `todo!` ("... not implemented"). Any other panic is a bug.
    /// The trap lists are a ratchet: future increments move bytes to "executes".
    #[test]
    fn exhaustive_dispatch() {
        let run = |bus: &mut TestBus| {
            let mut cpu = Cpu::reset();
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                cpu.step(bus);
            }))
        };
        let trapped = |res: Result<(), Box<dyn std::any::Any + Send>>| match res {
            Ok(()) => None,
            Err(e) => {
                let msg = e
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| e.downcast_ref::<String>().map(String::as_str));
                let msg = msg.unwrap_or("");
                assert!(msg.contains("not implemented"), "unexpected panic: {msg}");
                Some(())
            }
        };

        // Main table. 0xCB gets a valid sub (0x07 RLCA) so it executes.
        let expected_main: Vec<u8> =
            vec![0x08, 0x10, 0xD3, 0xD9, 0xDB, 0xDD, 0xE3, 0xEB, 0xED, 0xFD];
        let mut got_main = Vec::new();
        for op in 0x00u8..=0xFF {
            let mut bus = TestBus::default();
            bus.write(0x0100, op);
            bus.write(0x0101, 0x07); // CB sub-byte / imm8 filler
            if trapped(run(&mut bus)).is_some() {
                got_main.push(op);
            }
        }
        assert_eq!(got_main, expected_main, "main-table trap set changed");

        // CB table: every 0xCB byte 0x00..=0xFF now executes (RLC/RRC/RL/RR r,
        // shifts, BIT, RES, SET, and the accumulator rotates). No traps left.
        let expected_cb: Vec<u8> = vec![];
        let mut got_cb = Vec::new();
        for sub in 0x00u8..=0xFF {
            let mut bus = TestBus::default();
            bus.write(0x0100, 0xCB);
            bus.write(0x0101, sub);
            if trapped(run(&mut bus)).is_some() {
                got_cb.push(sub);
            }
        }
        assert_eq!(got_cb, expected_cb, "CB-table trap set changed");
    }

    #[test]
    fn run_loop_increments_byte() {
        let mut bus = TestBus::default();
        // LD HL,0xC000 / LD B,5 / loop: INC (HL); DEC B; JR NZ loop / HALT
        let prog = [
            (0x0100, 0x21),
            (0x0101, 0x00),
            (0x0102, 0xC0), // LD HL,0xC000
            (0x0103, 0x06),
            (0x0104, 0x05), // LD B,0x05
            (0x0105, 0x34), // loop: INC (HL)
            (0x0106, 0x05), // DEC B
            (0x0107, 0x20),
            (0x0108, 0xFC), // JR NZ, -4 -> 0x0105
            (0x0109, 0x76), // HALT
        ];
        for (addr, byte) in prog {
            bus.write(addr, byte);
        }
        let mut cpu = Cpu::new(bus);
        cpu.run(10_000);
        assert!(cpu.halted);
        assert_eq!(cpu.pc, 0x010A); // stopped just past HALT
        assert_eq!(cpu.bc, 0); // B counted down to 0
        let bus = cpu.bus.take().unwrap(); // bus survived run()
        assert_eq!(bus.read(0xC000), 5); // byte incremented once per loop pass
    }

    #[test]
    fn serial_captured() {
        let mut bus = TestBus::default();
        // LD A,0x41 / LD (0xFF01),A / LD A,0x80 / LD (0xFF02),A / HALT
        let prog = [
            (0x0100, 0x3E),
            (0x0101, 0x41), // LD A,0x41
            (0x0102, 0xE0),
            (0x0103, 0x01), // LD (0xFF01),A
            (0x0104, 0x3E),
            (0x0105, 0x80), // LD A,0x80
            (0x0106, 0xE0),
            (0x0107, 0x02), // LD (0xFF02),A
            (0x0108, 0x76), // HALT
        ];
        for (addr, byte) in prog {
            bus.write(addr, byte);
        }
        let mut cpu = Cpu::new(bus);
        cpu.run(10_000);
        assert!(cpu.halted);
        assert_eq!(cpu.serial, vec![0x41, 0x80]);
    }

    /// Scheduled interrupt: EI + pending IF/IE + HALT — the handler at 0x0040 runs.
    #[test]
    fn interrupt_dispatch_runs_handler() {
        let mut bus = TestBus::default();
        // 0x0100: EI / HALT; handler 0x0040: LD A,0x42 / LD (0xC000),A / RET
        bus.write(0x0100, 0xFB); // EI
        bus.write(0x0101, 0x76); // HALT
        bus.write(0x0040, 0x3E);
        bus.write(0x0041, 0x42); // LD A,0x42
        bus.write(0x0042, 0xEA);
        bus.write(0x0043, 0x00);
        bus.write(0x0044, 0xC0); // LD (0xC000),A
        bus.write(0x0045, 0xC9); // RET
        bus.write(0xFFFF, 0x01); // IE: timer enabled
        bus.write(0xFF0F, 0x01); // IF: timer pending
        let mut cpu = Cpu::new(bus);
        cpu.run(100);
        let bus = cpu.bus.take().unwrap();
        assert_eq!(bus.read(0xC000), 0x42); // handler ran and stored the marker
        assert_eq!(bus.read(0xFF0F), 0); // IF bit cleared on dispatch
        assert!(!cpu.ime); // IME off after dispatch
        assert!(!cpu.halted); // HALT woke on the interrupt
    }
}
