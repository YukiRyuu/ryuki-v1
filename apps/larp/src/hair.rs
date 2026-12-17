//! (lab, 2026-12-17) Hair in the sun's tiled shadows, from larp-more-better v0.6.3
//! (GPL-3.0-or-later, `apps/larp/src/hair.rs`, its issue #12), for a picture comparison. Off unless
//! `LARP_HAIR_TILE_SHADOWS=1` (larp-more-better has it on by default). The title's bytes are compared
//! first: another build of the title is left alone.
//!
//! What the title does (title 1.0.2.1, image offsets, as larp-more-better read it). The sun's tiled
//! shadows send a tile to the four hair programs (`CS_ShadowRenderTiledMiscHair*`) only when the tile
//! classifier gives it bit 0x8000, which it does only for pixels inside a box of type 4 in the list the
//! CPU hands it. The only box of type 4 is the one the strand-hair submit (+0x3b0180) adds around a
//! character's hair (+0x3b14b9), when bit 28 of the hair's draw flags is set. That bit comes at
//! +0x3b10a5 from three bytes that +0x5b28110 sets once, at boot, only when `rt_local_shadows` is above
//! Low. At Low (the title's own Series X value) no hair box is made, the hair's tiles go through
//! `CS_ShadowRenderTiledMiscAlpha`, and hair lit by the sun from behind or beside glows through.
//!
//! The patch: bit 28 is set whatever those bytes say. The three bytes stay as the title made them, so
//! the local lights' ray-traced shadows (which the same bytes turn on) are untouched. The box list is
//! bounded (the title drops a box when it is full), so more boxes cannot overrun it.

/// `cmp byte [rip+...], 0 ; je ; mov cl, [..c29] ; or cl, [..c28] ; mov eax, [rbp-10h] ;
/// movzx ecx, cl ; and ecx, 1 ; shl ecx, 1Ch ; jmp +5`: bit 28 of the hair's draw flags from the
/// three boot bytes. Both paths meet at +0x3b10cd (`and eax, 0xefffffff ; ... ; or eax, ecx`).
const BIT28_AT: usize = 0x3b_10a5;
const BIT28: [u8; 35] = [
    0x80, 0x3d, 0x34, 0x9a, 0x9c, 0x08, 0x00, 0x74, 0x1a, 0x8a, 0x0d, 0x75, 0x8b, 0x9a, 0x08, 0x0a,
    0x0d, 0x6e, 0x8b, 0x9a, 0x08, 0x8b, 0x45, 0xf0, 0x0f, 0xb6, 0xc9, 0x83, 0xe1, 0x01, 0xc1, 0xe1,
    0x1c, 0xeb, 0x05,
];
/// `mov eax, [rbp-10h] ; mov ecx, 10000000h ; jmp +3b10cd ; nop5`: over the first fifteen bytes (the
/// `cmp`, `je` and `mov cl` they replace), whole instructions for whole instructions.
const SET_BIT28: [u8; 15] = [
    0x8b, 0x45, 0xf0, 0xb9, 0x00, 0x00, 0x00, 0x10, 0xeb, 0x1e, 0x0f, 0x1f, 0x44, 0x00, 0x00,
];

/// The image's bytes at `at`, if they are `bytes`.
fn matches(base: usize, size: usize, at: usize, bytes: &[u8]) -> bool {
    if at.checked_add(bytes.len()).is_none_or(|end| end > size) {
        return false;
    }
    // SAFETY: inside the mapped image (checked against its size).
    unsafe { std::slice::from_raw_parts((base + at) as *const u8, bytes.len()) == bytes }
}

/// Applies the patch to the title image of `size` bytes at `base` when `LARP_HAIR_TILE_SHADOWS=1`.
/// Call before the title runs.
pub fn install(base: usize, size: usize) {
    let on = std::env::var("LARP_HAIR_TILE_SHADOWS").is_ok_and(|v| matches!(v.trim(), "1" | "on"));
    if on {
        tracing::info!("title patch: {}", hair_tile_shadows(base, size));
    }
}

fn hair_tile_shadows(base: usize, size: usize) -> String {
    if !matches(base, size, BIT28_AT, &BIT28) {
        return "hair tile shadows left out: the title's bytes are not the ones expected (another build?)".into();
    }
    // SAFETY: the start of a block of this image, compared above, that the title enters only at its
    // first byte. The fifteen bytes replaced are three whole instructions, and those written are whole
    // instructions ending in a jump to where the block ends; no title code runs yet.
    if let Err(e) = unsafe { larp_loader::patch(base + BIT28_AT, &BIT28[..SET_BIT28.len()], &SET_BIT28) } {
        return format!("hair tile shadows: title+{BIT28_AT:#x} not patched: {e}");
    }
    "hair in the sun's tiled shadows whatever rt_local_shadows is (LARP_HAIR_TILE_SHADOWS)".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jump_lands_where_the_block_ends() {
        let after_jmp = BIT28_AT + 10;
        assert_eq!(SET_BIT28[8], 0xeb);
        assert_eq!(after_jmp + SET_BIT28[9] as usize, 0x3b_10cd);
        assert_eq!(BIT28[33], 0xeb);
        assert_eq!(BIT28_AT + BIT28.len() + BIT28[34] as usize, 0x3b_10cd);
    }

    #[test]
    fn other_bytes_are_left_alone() {
        let image = vec![0xccu8; 0x40_0000];
        let base = image.as_ptr() as usize;
        assert!(hair_tile_shadows(base, image.len()).contains("left out"));
    }
}
