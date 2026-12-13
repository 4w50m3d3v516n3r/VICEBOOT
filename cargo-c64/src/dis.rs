//! Shows the 6502's instructions as text.

/// All 256 codes: three letters and how the rest is to be read; `?` is no official
/// instruction.
/// `.` nothing follows, `A` the accumulator, `i` `#$12`, `z` `$12`, `x` `$12,X`, `y` `$12,Y`,
/// `P` `($12,X)`, `Q` `($12),Y`, `a` `$1234`, `X` `$1234,X`, `Y` `$1234,Y`, `I` `($1234)`,
/// `r` a branch.
const CODES: &str = "
BRK. ORAP ? ? ?    ORAz ASLz ? PHP. ORAi ASLA ? ?    ORAa ASLa ?
BPLr ORAQ ? ? ?    ORAx ASLx ? CLC. ORAY ?    ? ?    ORAX ASLX ?
JSRa ANDP ? ? BITz ANDz ROLz ? PLP. ANDi ROLA ? BITa ANDa ROLa ?
BMIr ANDQ ? ? ?    ANDx ROLx ? SEC. ANDY ?    ? ?    ANDX ROLX ?
RTI. EORP ? ? ?    EORz LSRz ? PHA. EORi LSRA ? JMPa EORa LSRa ?
BVCr EORQ ? ? ?    EORx LSRx ? CLI. EORY ?    ? ?    EORX LSRX ?
RTS. ADCP ? ? ?    ADCz RORz ? PLA. ADCi RORA ? JMPI ADCa RORa ?
BVSr ADCQ ? ? ?    ADCx RORx ? SEI. ADCY ?    ? ?    ADCX RORX ?
?    STAP ? ? STYz STAz STXz ? DEY. ?    TXA. ? STYa STAa STXa ?
BCCr STAQ ? ? STYx STAx STXy ? TYA. STAY TXS. ? ?    STAX ?    ?
LDYi LDAP LDXi ? LDYz LDAz LDXz ? TAY. LDAi TAX. ? LDYa LDAa LDXa ?
BCSr LDAQ ? ? LDYx LDAx LDXy ? CLV. LDAY TSX. ? LDYX LDAX LDXY ?
CPYi CMPP ? ? CPYz CMPz DECz ? INY. CMPi DEX. ? CPYa CMPa DECa ?
BNEr CMPQ ? ? ?    CMPx DECx ? CLD. CMPY ?    ? ?    CMPX DECX ?
CPXi SBCP ? ? CPXz SBCz INCz ? INX. SBCi NOP. ? CPXa SBCa INCa ?
BEQr SBCQ ? ? ?    SBCx INCx ? SED. SBCY ?    ? ?    SBCX INCX ?";

/// The instruction at the beginning of `code`, which lies at `addr`: its text, its length,
/// and the address in it if it has one of 16 bits. `code` should have three bytes.
pub fn instruction(addr: u16, code: &[u8]) -> (String, usize, Option<u16>) {
    let byte = |i: usize| code.get(i).copied().unwrap_or(0);
    let entry = CODES.split_whitespace().nth(byte(0) as usize).unwrap_or("?");
    let Some((name, how)) = entry.split_at_checked(3) else {
        return (format!(".byte ${:02X}", byte(0)), 1, None);
    };
    let b = byte(1);
    let w = u16::from_le_bytes([b, byte(2)]);
    let (rest, len, target) = match how {
        "." => (String::new(), 1, None),
        "A" => (" A".into(), 1, None),
        "i" => (format!(" #${b:02X}"), 2, None),
        "z" => (format!(" ${b:02X}"), 2, None),
        "x" => (format!(" ${b:02X},X"), 2, None),
        "y" => (format!(" ${b:02X},Y"), 2, None),
        "P" => (format!(" (${b:02X},X)"), 2, None),
        "Q" => (format!(" (${b:02X}),Y"), 2, None),
        "r" => {
            let to = addr.wrapping_add(2).wrapping_add_signed(b as i8 as i16);
            (format!(" ${to:04X}"), 2, Some(to))
        }
        "X" => (format!(" ${w:04X},X"), 3, Some(w)),
        "Y" => (format!(" ${w:04X},Y"), 3, Some(w)),
        "I" => (format!(" (${w:04X})"), 3, Some(w)),
        _ => (format!(" ${w:04X}"), 3, Some(w)),
    };
    (format!("{name}{rest}"), len, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_whole() {
        let all: Vec<&str> = CODES.split_whitespace().collect();
        assert_eq!(all.len(), 256);
        assert_eq!(all.iter().filter(|e| **e != "?").count(), 151); // the 6502's official ones
    }

    #[test]
    fn some_of_each_kind() {
        let t = |code: &[u8]| instruction(0x1000, code).0;
        assert_eq!(t(&[0xA9, 5]), "LDA #$05");
        assert_eq!(t(&[0x8D, 0x20, 0xD0]), "STA $D020");
        assert_eq!(t(&[0xB1, 0xFB]), "LDA ($FB),Y");
        assert_eq!(t(&[0x6C, 0x14, 0x03]), "JMP ($0314)");
        assert_eq!(t(&[0xB6, 0x10]), "LDX $10,Y");
        assert_eq!(t(&[0x0A]), "ASL A");
        assert_eq!(instruction(0x1000, &[0xD0, 0xFE]), ("BNE $1000".into(), 2, Some(0x1000)));
        assert_eq!(instruction(0xFFFE, &[0x10, 0x10]), ("BPL $0010".into(), 2, Some(0x10)));
        assert_eq!(t(&[0x02]), ".byte $02");
        assert_eq!(t(&[]), "BRK");
    }
}
