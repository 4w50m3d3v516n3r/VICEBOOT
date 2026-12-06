//! A small 6502 assembler for test programs (docs/vice-features.md): the
//! instructions the tests use, labels with forward references, data. Each
//! method emits one instruction; `fix()` resolves the labels at the end.

use std::collections::HashMap;

pub struct Asm {
    org: u16,
    pub code: Vec<u8>,
    labels: HashMap<String, u16>,
    /// (offset in `code`, label, relative branch?)
    fixups: Vec<(usize, String, bool)>,
}

impl Asm {
    pub fn new(org: u16) -> Asm {
        Asm { org, code: Vec::new(), labels: HashMap::new(), fixups: Vec::new() }
    }

    pub fn pc(&self) -> u16 {
        self.org + self.code.len() as u16
    }

    pub fn label(&mut self, name: &str) -> &mut Self {
        let pc = self.pc();
        assert!(self.labels.insert(name.to_string(), pc).is_none(), "label {name} defined twice");
        self
    }

    fn op(&mut self, bytes: &[u8]) -> &mut Self {
        self.code.extend_from_slice(bytes);
        self
    }

    fn abs_label(&mut self, opcode: u8, label: &str) -> &mut Self {
        self.code.push(opcode);
        self.fixups.push((self.code.len(), label.to_string(), false));
        self.code.extend_from_slice(&[0, 0]);
        self
    }

    fn branch(&mut self, opcode: u8, label: &str) -> &mut Self {
        self.code.push(opcode);
        self.fixups.push((self.code.len(), label.to_string(), true));
        self.code.push(0);
        self
    }

    pub fn bytes(&mut self, b: &[u8]) -> &mut Self {
        self.op(b)
    }

    // Loads and stores.
    pub fn lda_imm(&mut self, v: u8) -> &mut Self {
        self.op(&[0xA9, v])
    }
    pub fn lda_zp(&mut self, a: u8) -> &mut Self {
        self.op(&[0xA5, a])
    }
    pub fn lda_abs(&mut self, a: u16) -> &mut Self {
        self.op(&[0xAD, a as u8, (a >> 8) as u8])
    }
    pub fn lda_ind_y(&mut self, zp: u8) -> &mut Self {
        self.op(&[0xB1, zp])
    }
    pub fn ldy_imm(&mut self, v: u8) -> &mut Self {
        self.op(&[0xA0, v])
    }
    pub fn sta_zp(&mut self, a: u8) -> &mut Self {
        self.op(&[0x85, a])
    }
    pub fn sta_abs(&mut self, a: u16) -> &mut Self {
        self.op(&[0x8D, a as u8, (a >> 8) as u8])
    }
    pub fn sta_ind_y(&mut self, zp: u8) -> &mut Self {
        self.op(&[0x91, zp])
    }

    // Arithmetic and logic.
    pub fn ora_imm(&mut self, v: u8) -> &mut Self {
        self.op(&[0x09, v])
    }
    pub fn ora_zp(&mut self, a: u8) -> &mut Self {
        self.op(&[0x05, a])
    }
    pub fn eor_zp(&mut self, a: u8) -> &mut Self {
        self.op(&[0x45, a])
    }
    pub fn adc_zp(&mut self, a: u8) -> &mut Self {
        self.op(&[0x65, a])
    }
    pub fn clc(&mut self) -> &mut Self {
        self.op(&[0x18])
    }
    pub fn and_imm(&mut self, v: u8) -> &mut Self {
        self.op(&[0x29, v])
    }
    pub fn cmp_imm(&mut self, v: u8) -> &mut Self {
        self.op(&[0xC9, v])
    }
    pub fn cmp_abs_y(&mut self, a: u16) -> &mut Self {
        self.op(&[0xD9, a as u8, (a >> 8) as u8])
    }
    pub fn cpy_zp(&mut self, a: u8) -> &mut Self {
        self.op(&[0xC4, a])
    }
    pub fn inc_zp(&mut self, a: u8) -> &mut Self {
        self.op(&[0xE6, a])
    }
    pub fn dec_zp(&mut self, a: u8) -> &mut Self {
        self.op(&[0xC6, a])
    }
    pub fn iny(&mut self) -> &mut Self {
        self.op(&[0xC8])
    }
    pub fn sei(&mut self) -> &mut Self {
        self.op(&[0x78])
    }
    pub fn rts(&mut self) -> &mut Self {
        self.op(&[0x60])
    }

    // Flow.
    pub fn jmp(&mut self, label: &str) -> &mut Self {
        self.abs_label(0x4C, label)
    }
    pub fn jsr(&mut self, label: &str) -> &mut Self {
        self.abs_label(0x20, label)
    }
    pub fn beq(&mut self, label: &str) -> &mut Self {
        self.branch(0xF0, label)
    }
    pub fn bne(&mut self, label: &str) -> &mut Self {
        self.branch(0xD0, label)
    }
    pub fn bcs(&mut self, label: &str) -> &mut Self {
        self.branch(0xB0, label)
    }

    /// `LDA #<label / STA lo / LDA #>label / STA hi`: a label's address into a zero-page pointer.
    pub fn ptr(&mut self, zp: u8, label: &str) -> &mut Self {
        self.code.push(0xA9);
        self.fixups.push((self.code.len(), format!("<{label}"), false));
        self.code.extend_from_slice(&[0, 0x85, zp, 0xA9]);
        self.fixups.push((self.code.len(), format!(">{label}"), false));
        self.code.extend_from_slice(&[0, 0x85, zp + 1]);
        self
    }

    /// Resolves the labels; panics on an unknown label or a branch out of range
    /// (test programs are fixed: that's a bug in the generator).
    pub fn fix(mut self) -> Vec<u8> {
        for (at, label, rel) in std::mem::take(&mut self.fixups) {
            let (name, part) = match label.as_bytes()[0] {
                b'<' => (&label[1..], Some(0)),
                b'>' => (&label[1..], Some(1)),
                _ => (label.as_str(), None),
            };
            let target = *self.labels.get(name).unwrap_or_else(|| panic!("unknown label {name}"));
            if rel {
                let next = self.org as i32 + at as i32 + 1;
                let d = target as i32 - next;
                assert!((-128..=127).contains(&d), "branch to {name} out of range ({d})");
                self.code[at] = d as i8 as u8;
            } else {
                match part {
                    Some(0) => self.code[at] = target as u8,
                    Some(_) => self.code[at] = (target >> 8) as u8,
                    None => {
                        self.code[at] = target as u8;
                        self.code[at + 1] = (target >> 8) as u8;
                    }
                }
            }
        }
        self.code
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_branches() {
        let mut a = Asm::new(0x1000);
        a.label("top").lda_imm(1).beq("end").jmp("top").label("end").ptr(0xFB, "top").rts();
        let c = a.fix();
        // A9 01 | F0 03 | 4C 00 10 | A9 00 85 FB A9 10 85 FC | 60
        assert_eq!(c, [0xA9, 0x01, 0xF0, 0x03, 0x4C, 0x00, 0x10, 0xA9, 0x00, 0x85, 0xFB, 0xA9, 0x10, 0x85, 0xFC, 0x60]);
    }

    #[test]
    #[should_panic(expected = "out of range")]
    fn far_branch_is_caught() {
        let mut a = Asm::new(0x1000);
        a.beq("far").bytes(&[0; 200]).label("far").rts();
        a.fix();
    }
}
