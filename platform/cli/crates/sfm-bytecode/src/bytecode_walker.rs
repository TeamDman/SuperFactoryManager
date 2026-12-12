use eyre::Context as _;
use eyre::Result;
use eyre::ensure;

/// JVM `invokevirtual` opcode (`0xB6`).
pub const OPCODE_INVOKEVIRTUAL: u8 = 0xB6;
/// JVM `invokespecial` opcode (`0xB7`).
pub const OPCODE_INVOKESPECIAL: u8 = 0xB7;

/// Decodes the length (in bytes, including the opcode byte) of the JVM instruction at `pc`
/// inside `code`, following JVMS §6.5 exactly (including `tableswitch`, `lookupswitch`, and `wide`).
///
/// # Errors
/// Returns an error if `pc` is out of bounds, an opcode is unknown/reserved, or variable-length
/// switch/wide operands are truncated or malformed.
pub fn instruction_length(code: &[u8], pc: usize) -> Result<usize> {
    let opcode = *code
        .get(pc)
        .ok_or_else(|| eyre::eyre!("JVM bytecode pc {pc} out of bounds {}", code.len()))?;
    let len = match opcode {
        // 0-operand instructions
        0x00..=0x0F
        | 0x1A..=0x35
        | 0x3B..=0x83
        | 0x85..=0x98
        | 0xAC..=0xB1
        | 0xBE..=0xBF
        | 0xC2..=0xC3 => 1,
        // 1-byte operand instructions
        0x10 | 0x12 | 0x15..=0x19 | 0x36..=0x3A | 0xA9 | 0xBC => 2,
        // 2-byte operand instructions
        0x11
        | 0x13..=0x14
        | 0x84
        | 0x99..=0xA8
        | 0xB2..=0xB8
        | 0xBB
        | 0xBD
        | 0xC0..=0xC1
        | 0xC6..=0xC7 => 3,
        // 3-byte operand: multianewarray (u16 index, u8 dimensions)
        0xC5 => 4,
        // 4-byte operand: invokeinterface, invokedynamic, goto_w, jsr_w
        0xB9..=0xBA | 0xC8..=0xC9 => 5,
        // tableswitch: pad to 4-byte boundary + default(4) + low(4) + high(4) + (high - low + 1)*4
        0xAA => {
            let aligned = (pc + 4) & !3;
            ensure!(
                aligned + 12 <= code.len(),
                "Truncated tableswitch header at pc {pc}"
            );
            let low = i32::from_be_bytes([
                code[aligned + 4],
                code[aligned + 5],
                code[aligned + 6],
                code[aligned + 7],
            ]);
            let high = i32::from_be_bytes([
                code[aligned + 8],
                code[aligned + 9],
                code[aligned + 10],
                code[aligned + 11],
            ]);
            ensure!(
                high >= low,
                "Invalid tableswitch range low={low} high={high} at pc {pc}"
            );
            let entries = usize::try_from(i64::from(high) - i64::from(low) + 1)
                .wrap_err_with(|| format!("tableswitch entry count overflow at pc {pc}"))?;
            let end = aligned
                .checked_add(12)
                .and_then(|base| base.checked_add(entries.checked_mul(4)?))
                .ok_or_else(|| eyre::eyre!("tableswitch length overflow at pc {pc}"))?;
            end - pc
        }
        // lookupswitch: pad to 4-byte boundary + default(4) + npairs(4) + npairs*8
        0xAB => {
            let aligned = (pc + 4) & !3;
            ensure!(
                aligned + 8 <= code.len(),
                "Truncated lookupswitch header at pc {pc}"
            );
            let npairs = i32::from_be_bytes([
                code[aligned + 4],
                code[aligned + 5],
                code[aligned + 6],
                code[aligned + 7],
            ]);
            let npairs = usize::try_from(npairs)
                .wrap_err_with(|| format!("Negative lookupswitch npairs {npairs} at pc {pc}"))?;
            let end = aligned
                .checked_add(8)
                .and_then(|base| base.checked_add(npairs.checked_mul(8)?))
                .ok_or_else(|| eyre::eyre!("lookupswitch length overflow at pc {pc}"))?;
            end - pc
        }
        // wide: 0xC4 + (0x84 iinc => 6 bytes total; iload/fload/aload/lload/dload/istore/../ret => 4 bytes total)
        0xC4 => {
            let sub = *code
                .get(pc + 1)
                .ok_or_else(|| eyre::eyre!("Truncated wide instruction at pc {pc}"))?;
            match sub {
                0x84 => 6,
                0x15..=0x19 | 0x36..=0x3A | 0xA9 => 4,
                _ => {
                    return Err(eyre::eyre!(
                        "Invalid wide sub-opcode 0x{sub:02x} at pc {pc}"
                    ));
                }
            }
        }
        _ => {
            return Err(eyre::eyre!("Unknown JVM opcode 0x{opcode:02x} at pc {pc}"));
        }
    };
    ensure!(
        pc + len <= code.len(),
        "Truncated JVM instruction 0x{opcode:02x} (len {len}) at pc {pc} of {}",
        code.len()
    );
    Ok(len)
}

/// Walks every instruction in a `Code` attribute's bytecode array, verifying instruction boundaries.
///
/// # Errors
/// Returns an error if the `Code` attribute payload is malformed or any instruction fails decoding.
pub fn validate_code_attribute(code_attr_info: &[u8]) -> Result<usize> {
    ensure!(
        code_attr_info.len() >= 8,
        "Code attribute shorter than 8-byte header"
    );
    let code_len = u32::from_be_bytes([
        code_attr_info[4],
        code_attr_info[5],
        code_attr_info[6],
        code_attr_info[7],
    ]) as usize;
    let code = code_attr_info.get(8..8 + code_len).ok_or_else(|| {
        eyre::eyre!("Code attribute code_length {code_len} exceeds attribute size")
    })?;
    let mut pc = 0_usize;
    let mut count = 0_usize;
    while pc < code.len() {
        pc += instruction_length(code, pc)?;
        count += 1;
    }
    Ok(count)
}

/// Rewrites `invokespecial` (`0xB7`) to `invokevirtual` (`0xB6`) in-place inside a `Code`
/// attribute payload whenever `should_rewrite(cp_index)` returns `true`.
///
/// Returns the number of rewritten instructions.
///
/// # Errors
/// Returns an error if the `Code` attribute payload is malformed.
pub fn rewrite_invokespecial_in_code<F>(
    code_attr_info: &mut [u8],
    mut should_rewrite: F,
) -> Result<usize>
where
    F: FnMut(u16) -> bool,
{
    ensure!(
        code_attr_info.len() >= 8,
        "Code attribute shorter than 8-byte header"
    );
    let code_len = u32::from_be_bytes([
        code_attr_info[4],
        code_attr_info[5],
        code_attr_info[6],
        code_attr_info[7],
    ]) as usize;
    let code = code_attr_info.get_mut(8..8 + code_len).ok_or_else(|| {
        eyre::eyre!("Code attribute code_length {code_len} exceeds attribute size")
    })?;

    let mut pc = 0_usize;
    let mut rewritten = 0_usize;
    while pc < code.len() {
        let len = instruction_length(code, pc)?;
        if code[pc] == OPCODE_INVOKESPECIAL {
            let cp_index = u16::from_be_bytes([code[pc + 1], code[pc + 2]]);
            if should_rewrite(cp_index) {
                code[pc] = OPCODE_INVOKEVIRTUAL;
                rewritten += 1;
            }
        }
        pc += len;
    }
    Ok(rewritten)
}
