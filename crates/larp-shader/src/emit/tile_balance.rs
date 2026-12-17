//! `CS_ShadowTileBalanceRTCost` (`7b2c3c1db2298f44`) with its tile loop
//! bounded as the console's array bounds it (`LARP_TILE_BALANCE_CLAMP`, on
//! unless `=0`).

use crate::native::{HwStage, NativeProgram};

const PROGRAM: &str = "7b2c3c1db2298f44";
const CODE_BYTES: usize = 11_648;
const ENTRY_TEST: usize = 0x114c;
const ENTRY_TEST_WORD: u32 = 0x7d88_3b1c;
const SPARE: usize = 0x116c;
const SPARE_WORD: u32 = 0x7e54_0320;
const CLAMP_WORD: u32 = 0x263a_3a8b;
pub(crate) const LAST_INDEX: u32 = 11;
const _: () = assert!(CLAMP_WORD & 0x1ff == 128 + LAST_INDEX);

fn clamp_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_TILE_BALANCE_CLAMP").is_none_or(|v| v != "0"))
}

fn word(code: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(code[at..at + 4].try_into().unwrap())
}

pub(super) fn apply(container: &[u8], native: &mut NativeProgram) -> bool {
    let found = clamp_on()
        && native.stage == HwStage::Cs
        && native.wave64
        && native.code.len() == CODE_BYTES
        && word(&native.code, ENTRY_TEST) == ENTRY_TEST_WORD
        && word(&native.code, SPARE) == SPARE_WORD
        && blake3::hash(container).to_hex()[..16] == *PROGRAM;
    if found {
        clamp(&mut native.code);
    }
    found
}

pub(crate) fn clamp(code: &mut [u8]) {
    code[ENTRY_TEST..ENTRY_TEST + 4].copy_from_slice(&CLAMP_WORD.to_le_bytes());
    code[SPARE..SPARE + 4].copy_from_slice(&ENTRY_TEST_WORD.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx10;
    use crate::native::{ComputeIo, StageIo};

    #[test]
    fn only_the_program_is_bounded() {
        let mut code: Vec<u8> = (0..CODE_BYTES / 4)
            .flat_map(|i| if i == CODE_BYTES / 4 - 1 { 0xbf81_0000u32 } else { 0xbf80_0000 }.to_le_bytes())
            .collect();
        code[ENTRY_TEST..ENTRY_TEST + 4].copy_from_slice(&ENTRY_TEST_WORD.to_le_bytes());
        code[SPARE..SPARE + 4].copy_from_slice(&SPARE_WORD.to_le_bytes());
        let mut native = NativeProgram {
            stage: HwStage::Cs,
            wave64: true,
            vgprs: 80,
            layout: Vec::new(),
            used: Vec::new(),
            io: StageIo::Cs(ComputeIo { rsrc2: 0, threads: [8, 6, 1] }),
            code: code.clone(),
        };
        assert!(!apply(b"another container", &mut native));
        assert_eq!(native.code, code);
        clamp(&mut native.code);
        let insts = gfx10::decode(&native.code).unwrap();
        let at = |offset| insts.iter().find(|i| i.offset == offset).and_then(gfx10::Instruction::name);
        assert_eq!((at(ENTRY_TEST), at(SPARE)), (Some("v_min_u32"), Some("v_cmp_gt_u32")));
        assert_eq!(native.code[SPARE..SPARE + 4], code[ENTRY_TEST..ENTRY_TEST + 4]);
    }
}
