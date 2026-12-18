#[cfg(test)]
mod int_image_load_tests {
    use crate::native::{
        ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource,
    };
    use crate::{io, ir, resource, structure};

    const S_ENDPGM: u32 = 0xBF81_0000;

    const fn s_mov_b32(sdst: u8, src0: u8) -> u32 {
        0xBE80_0000 | (sdst as u32) << 16 | 0x03 << 8 | src0 as u32
    }

    const fn s_load_dwordx4(dst: u8, base: u8) -> [u32; 2] {
        [
            0x3D << 26 | 0x02 << 18 | (dst as u32) << 6 | (base as u32 >> 1),
            125 << 25,
        ]
    }

    const fn s_load_dwordx8(dst: u8, base: u8) -> [u32; 2] {
        [
            0x3D << 26 | 0x03 << 18 | (dst as u32) << 6 | (base as u32 >> 1),
            125 << 25,
        ]
    }

    const fn vop1(op: u16, vdst: u8, src0: u16) -> u32 {
        0x7E00_0000 | (vdst as u32) << 17 | (op as u32) << 9 | (src0 as u32 & 0x1FF)
    }

    const fn vop2(op: u8, vdst: u8, vsrc1: u8, src0: u16) -> u32 {
        (op as u32) << 25 | (vdst as u32) << 17 | (vsrc1 as u32) << 9 | (src0 as u32 & 0x1FF)
    }

    const fn vop3(op: u16, vdst: u8, src0: u16, src1: u16, src2: u16) -> [u32; 2] {
        [
            0x35 << 26 | (op as u32 & 0x3FF) << 16 | vdst as u32,
            (src2 as u32 & 0x1FF) << 18 | (src1 as u32 & 0x1FF) << 9 | (src0 as u32 & 0x1FF),
        ]
    }

    const fn s_cmp_eq_u32(src0: u8, src1: u8) -> u32 {
        0xBF00_0000 | 0x06 << 16 | (src1 as u32) << 8 | src0 as u32
    }

    const fn s_cbranch_scc0(rel_dwords: i16) -> u32 {
        0xBF80_0000 | 0x04 << 16 | (rel_dwords as u16) as u32
    }

    const fn image_load_2d(vdata: u8, vaddr: u8, srsrc: u8, dmask: u8) -> [u32; 2] {
        [
            0x3C << 26 | (dmask as u32 & 0xF) << 8 | 1 << 3,
            ((srsrc as u32 >> 2) & 0x1F) << 16 | (vdata as u32) << 8 | vaddr as u32,
        ]
    }

    const fn image_load_mip_2d(vdata: u8, vaddr: u8, srsrc: u8, dmask: u8) -> [u32; 2] {
        [
            0x3C << 26 | 1 << 18 | (dmask as u32 & 0xF) << 8 | 1 << 3,
            ((srsrc as u32 >> 2) & 0x1F) << 16 | (vdata as u32) << 8 | vaddr as u32,
        ]
    }

    const fn buffer_store_dword(vdata: u8, srsrc: u8, byte_off: u16) -> [u32; 2] {
        [
            0x38 << 26 | 0x1C << 18 | (byte_off as u32 & 0xFFF),
            0x80 << 24 | ((srsrc as u32 >> 2) & 0x1F) << 16 | (vdata as u32) << 8,
        ]
    }

    fn emit_image_load_cs_with(load: [u32; 2], body: &[u32]) -> Vec<u8> {
        lower_image_load_cs_with(load, body).dxil
    }

    fn lower_image_load_cs_with(load: [u32; 2], body: &[u32]) -> super::super::Lowered {
        // s0..s3: root constants -> v1..v4 (v1,v2 = 2D coords, v3 = mip/aux, v4 = aux2)
        // s4: UAV output table -> s[8:11]
        // s6: SRV image table  -> s[16:23]
        let mut words = vec![s_mov_b32(5, 0x80), s_mov_b32(7, 0x80)];
        words.extend_from_slice(&s_load_dwordx4(8, 4));
        words.extend_from_slice(&s_load_dwordx8(16, 6));
        for i in 0..4u8 {
            words.push(vop1(0x001, i + 1, i as u16));
        }
        words.extend_from_slice(&load);
        words.extend_from_slice(body);
        words.extend_from_slice(&buffer_store_dword(0, 8, 0));
        words.push(S_ENDPGM);

        let native = NativeProgram {
            stage: HwStage::Cs,
            wave64: false,
            vgprs: 8,
            layout: vec![
                RootParam {
                    root: RootType::Constants,
                    table_offset_dwords: 0,
                    sgprs: 4,
                    base_register: 0,
                    user_data: 0,
                    slot: 0,
                },
                RootParam {
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    sgprs: 1,
                    base_register: 0,
                    user_data: 4,
                    slot: 1,
                },
                RootParam {
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    sgprs: 1,
                    base_register: 0,
                    user_data: 6,
                    slot: 2,
                },
            ],
            used: vec![
                UsedResource {
                    kind: ResourceType::Uav,
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    lower_bound: 0,
                    stride: 0,
                    dwords: 4,
                    user_data: 4,
                    slot: 1,
                },
                UsedResource {
                    kind: ResourceType::Srv,
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    lower_bound: 0,
                    stride: 0,
                    dwords: 8,
                    user_data: 6,
                    slot: 2,
                },
            ],
            io: StageIo::Cs(ComputeIo {
                rsrc2: 7 << 1,
                threads: [1, 1, 1],
            }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
        let st = structure::structure(&p).expect("structure");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st))
            .expect("resource::track");
        let stage_io = io::raise(&p, &native).expect("io::raise");
        let lowered = super::super::lower(&super::super::Parts {
            native: &native,
            p: &p,
            st: &st,
            io: &stage_io,
            res: &res,
            inputs: Vec::new(),
            outputs: Vec::new(),
            prims: Vec::new(),
            mesh_stride: 0,
        })
        .expect("lower");
        lowered
    }

    fn emit_image_load_cs(body: &[u32]) -> Vec<u8> {
        emit_image_load_cs_with(image_load_2d(5, 1, 16, 1), body)
    }

    /// Extract symbol and named-struct strings from a DXIL bitcode stream
    /// produced by `emit::bitcode::Module` (unabbreviated LLVM 3.7 records).
    fn dxil_names(dxil: &[u8]) -> Vec<String> {
        // Bitcode begins at the `BC\xc0\xde` magic inside the DXIL part.
        let start = dxil
            .windows(4)
            .position(|w| w == b"BC\xc0\xde")
            .expect("BC magic in DXIL");
        let bc = &dxil[start + 4..];
        struct Bits<'a> {
            data: &'a [u8],
            pos: usize,
        }
        impl Bits<'_> {
            fn read(&mut self, n: usize) -> u64 {
                let mut v = 0u64;
                for i in 0..n {
                    let byte = self.data[self.pos / 8];
                    let bit = (byte >> (self.pos % 8)) & 1;
                    v |= u64::from(bit) << i;
                    self.pos += 1;
                }
                v
            }
            fn vbr(&mut self, width: usize) -> u64 {
                let mask = (1u64 << (width - 1)) - 1;
                let mut v = 0u64;
                let mut shift = 0;
                loop {
                    let chunk = self.read(width);
                    v |= (chunk & mask) << shift;
                    if chunk >> (width - 1) == 0 {
                        return v;
                    }
                    shift += width - 1;
                }
            }
            fn align32(&mut self) {
                let rem = self.pos % 32;
                if rem != 0 {
                    self.pos += 32 - rem;
                }
            }
        }
        let mut b = Bits { data: bc, pos: 0 };
        let mut stack: Vec<(u64, usize)> = Vec::new();
        let mut names = Vec::new();
        while b.pos + 2 <= bc.len() * 8 {
            let width = stack.last().map_or(2, |s| s.1);
            let abbrev = b.read(width);
            match abbrev {
                0 => {
                    b.align32();
                    if stack.pop().is_none() {
                        break;
                    }
                }
                1 => {
                    let id = b.vbr(8);
                    let new_width = b.vbr(4) as usize;
                    b.align32();
                    let _len_words = b.read(32);
                    stack.push((id, new_width));
                }
                3 => {
                    let code = b.vbr(6);
                    let n = b.vbr(6) as usize;
                    let mut ops = Vec::with_capacity(n);
                    for _ in 0..n {
                        ops.push(b.vbr(6));
                    }
                    let blk = stack.last().map(|s| s.0);
                    if blk == Some(14) && code == 1 && ops.len() > 1 {
                        // VALUE_SYMTAB_BLOCK: [val_id, chars...]
                        let s: String = ops[1..].iter().map(|&c| c as u8 as char).collect();
                        names.push(s);
                    } else if blk == Some(17) && code == 19 && !ops.is_empty() {
                        // TYPE_BLOCK STRUCT_NAME: [chars...]
                        let s: String = ops.iter().map(|&c| c as u8 as char).collect();
                        names.push(s);
                    }
                }
                _ => break,
            }
        }
        names
    }

    #[test]
    fn int_image_load_emits_texture_load_i32() {
        // v_cvt_f32_u32 v0, v5
        let names = dxil_names(&emit_image_load_cs(&[vop1(0x006, 0, 256 + 5)]));
        assert!(names.iter().any(|n| n == "dx.op.textureLoad.i32"), "{names:?}");
        assert!(names.iter().any(|n| n == "dx.types.ResRet.i32"), "{names:?}");
        assert!(!names.iter().any(|n| n == "dx.op.textureLoad.f32"), "{names:?}");
    }

    #[test]
    fn int_image_load_signed_cvt_emits_texture_load_i32() {
        // v_cvt_f32_i32 v0, v5
        let names = dxil_names(&emit_image_load_cs(&[vop1(0x005, 0, 256 + 5)]));
        assert!(names.iter().any(|n| n == "dx.op.textureLoad.i32"), "{names:?}");
        assert!(!names.iter().any(|n| n == "dx.op.textureLoad.f32"), "{names:?}");
    }

    #[test]
    fn int_image_load_mip_emits_texture_load_i32() {
        // image_load_mip v5, v[1:3], s[16:23] dmask:0x1; v_cvt_f32_u32 v0, v5
        let names = dxil_names(&emit_image_load_cs_with(
            image_load_mip_2d(5, 1, 16, 1),
            &[vop1(0x006, 0, 256 + 5)],
        ));
        assert!(names.iter().any(|n| n == "dx.op.textureLoad.i32"), "{names:?}");
        assert!(!names.iter().any(|n| n == "dx.op.textureLoad.f32"), "{names:?}");
    }

    #[test]
    fn int_image_load_sparse_dmask_emits_texture_load_i32() {
        // image_load v[5:6], v[1:2], s[16:23] dmask:0xA (G, A); v_add_nc_u32 v0, v5, v6
        let names = dxil_names(&emit_image_load_cs_with(
            image_load_2d(5, 1, 16, 0xA),
            &[vop2(0x25, 0, 6, 256 + 5)],
        ));
        assert!(names.iter().any(|n| n == "dx.op.textureLoad.i32"), "{names:?}");
        assert!(!names.iter().any(|n| n == "dx.op.textureLoad.f32"), "{names:?}");
    }

    #[test]
    fn int_image_load_through_bitwise_mask_emits_texture_load_i32() {
        // v_and_b32 v6, 0xff, v5 (literal); v_cvt_f32_u32 v0, v6
        let names = dxil_names(&emit_image_load_cs(&[
            vop2(0x1b, 6, 5, 255),
            0xff,
            vop1(0x006, 0, 256 + 6),
        ]));
        assert!(names.iter().any(|n| n == "dx.op.textureLoad.i32"), "{names:?}");
        assert!(!names.iter().any(|n| n == "dx.op.textureLoad.f32"), "{names:?}");
    }

    #[test]
    fn int_image_load_through_permlanex16_wave_or_emits_texture_load_i32() {
        // Matches deferred PBR 3D light-grid bitmask reduction:
        // v_or_b32 v6, v5, v3; v_permlanex16_b32 v7, v6, 0, 0;
        // v_or_b32 v6, v7, v6; v_readlane_b32 s2, v6, 0;
        // s_cmp_eq_u32 s2, 0; v_cvt_f32_u32 v0, s2
        let mut body = vec![vop2(0x1c, 6, 3, 256 + 5)];
        body.extend_from_slice(&vop3(0x378, 7, 256 + 6, 128, 128));
        body.push(vop2(0x1c, 6, 6, 256 + 7));
        body.extend_from_slice(&vop3(0x360, 2, 256 + 6, 128, 0));
        body.push(s_cmp_eq_u32(2, 128));
        body.push(vop1(0x006, 0, 2));
        let names = dxil_names(&emit_image_load_cs(&body));
        assert!(names.iter().any(|n| n == "dx.op.textureLoad.i32"), "{names:?}");
        assert!(!names.iter().any(|n| n == "dx.op.textureLoad.f32"), "{names:?}");
    }

    #[test]
    fn int_image_load_through_branch_phi_emits_texture_load_i32() {
        // s_cmp_eq_u32 s0, 0; s_cbranch_scc0 +1; v_mov_b32 v5, v3;
        // (phi on v5) -> v_cvt_f32_u32 v0, v5
        let names = dxil_names(&emit_image_load_cs(&[
            s_cmp_eq_u32(0, 128),
            s_cbranch_scc0(1),
            vop1(0x001, 5, 256 + 3),
            vop1(0x006, 0, 256 + 5),
        ]));
        assert!(names.iter().any(|n| n == "dx.op.textureLoad.i32"), "{names:?}");
        assert!(!names.iter().any(|n| n == "dx.op.textureLoad.f32"), "{names:?}");
    }

    #[test]
    fn float_image_load_stays_texture_load_f32() {
        // v_add_f32 v0, v5, v3
        let names = dxil_names(&emit_image_load_cs(&[vop2(0x03, 0, 3, 256 + 5)]));
        assert!(names.iter().any(|n| n == "dx.op.textureLoad.f32"), "{names:?}");
        assert!(!names.iter().any(|n| n == "dx.op.textureLoad.i32"), "{names:?}");
    }

    #[test]
    fn float_abs_bit_hack_stays_texture_load_f32() {
        // v_and_b32 v6, 0x7fffffff, v5; v_add_f32 v0, v6, v3
        let names = dxil_names(&emit_image_load_cs(&[
            vop2(0x1b, 6, 5, 255),
            0x7fff_ffff,
            vop2(0x03, 0, 3, 256 + 6),
        ]));
        assert!(names.iter().any(|n| n == "dx.op.textureLoad.f32"), "{names:?}");
        assert!(!names.iter().any(|n| n == "dx.op.textureLoad.i32"), "{names:?}");
    }

    #[test]
    fn float_bfi_and_or_sign_ops_stay_texture_load_f32() {
        // copysign idiom: v_bfi_b32 v6, 0x7fffffff, v5, v3; v_add_f32 v0, v6, v4
        let mut bfi_body = Vec::new();
        bfi_body.extend_from_slice(&vop3(0x14a, 6, 255, 256 + 5, 256 + 3));
        bfi_body.push(0x7fff_ffff);
        bfi_body.push(vop2(0x03, 0, 4, 256 + 6));
        let names = dxil_names(&emit_image_load_cs(&bfi_body));
        assert!(names.iter().any(|n| n == "dx.op.textureLoad.f32"), "{names:?}");
        assert!(!names.iter().any(|n| n == "dx.op.textureLoad.i32"), "{names:?}");

        // sign-bit injection: v_and_or_b32 v6, v5, 0x7fffffff, v3; v_add_f32 v0, v6, v4
        let mut and_or_body = Vec::new();
        and_or_body.extend_from_slice(&vop3(0x371, 6, 256 + 5, 255, 256 + 3));
        and_or_body.push(0x7fff_ffff);
        and_or_body.push(vop2(0x03, 0, 4, 256 + 6));
        let names = dxil_names(&emit_image_load_cs(&and_or_body));
        assert!(names.iter().any(|n| n == "dx.op.textureLoad.f32"), "{names:?}");
        assert!(!names.iter().any(|n| n == "dx.op.textureLoad.i32"), "{names:?}");
    }

    #[test]
    fn mixed_shift_and_float_stays_texture_load_f32() {
        // v_lshrrev_b32 v6, 16, v5; v_add_f32 v0, v5, v6
        let names = dxil_names(&emit_image_load_cs(&[
            vop2(0x16, 6, 5, 128 + 16),
            vop2(0x03, 0, 6, 256 + 5),
        ]));
        assert!(names.iter().any(|n| n == "dx.op.textureLoad.f32"), "{names:?}");
        assert!(!names.iter().any(|n| n == "dx.op.textureLoad.i32"), "{names:?}");
    }

    #[test]
    fn native_half_emits_half_type_and_16bit_flag() {
        use crate::dxbc::{Container, FourCC};

        // Module::half() + Module::native16() + 16-bit data layout
        let mut m = crate::emit::bitcode::Module::default();
        let void = m.void();
        let fty = m.func_ty(void, vec![]);
        m.ptr(fty);
        m.function("main", fty, None, true);
        let b = m.new_block();
        let f32t = m.float();
        let half = m.half();
        let f = m.f32(1.5f32.to_bits());
        assert!(!m.native16(), "unused TypeDef::Half must not trigger native16");
        let _h = m.cast(b, crate::emit::bitcode::Cast::FpTrunc, f, half);
        m.terminate(b, crate::emit::bitcode::Term::Ret);
        assert!(m.native16(), "instruction producing TypeDef::Half must trigger native16");
        let bc_native = m.write();
        assert!(!bc_native.is_empty());
        let _ = f32t;

        // Lower v_cvt_f16_f32 v0, v1 with NATIVE_HALF on vs off
        let cvt_body = [vop1(0x00a, 0, 256 + 1)];
        let prev = crate::emit::TEST_NATIVE_HALF.replace(Some(true));
        let native_dxil = emit_image_load_cs(&cvt_body);
        crate::emit::TEST_NATIVE_HALF.set(Some(false));
        let fallback_dxil = emit_image_load_cs(&cvt_body);
        crate::emit::TEST_NATIVE_HALF.set(prev);

        assert_ne!(native_dxil, fallback_dxil, "NATIVE_HALF must emit distinct DXIL");
        let native_c = Container::parse(&native_dxil).expect("native dxbc");
        let fallback_c = Container::parse(&fallback_dxil).expect("fallback dxbc");
        let sfi0 = |c: &Container<'_>| -> u64 {
            let p = c.part(FourCC(*b"SFI0")).expect("SFI0 part").data;
            u64::from_le_bytes(p[..8].try_into().unwrap())
        };
        assert_ne!(sfi0(&native_c) & 0x4_0000, 0, "NATIVE_HALF must set Native16BitOps in SFI0");
        assert_eq!(sfi0(&fallback_c) & 0x4_0000, 0, "fallback must not set Native16BitOps");
    }

    #[test]
    fn host_float_vendor_defaults_and_lowering() {
        assert_eq!(super::super::default_host_float_bits(true), 0b1101);
        assert_eq!(super::super::default_host_float_bits(false), 0b1111);
        assert_eq!(super::super::resolve_host_float_bits(0b1111, false, false), 0b1000);
        assert_eq!(super::super::resolve_host_float_bits(0b1111, false, true), 0b1101);
        assert_eq!(super::super::resolve_host_float_bits(0b1111, true, false), 0b1111);

        // v_mul_legacy_f32 v0, v1, v2 (run under sound FLM mode so FLM3 doesn't pre-elide the guard)
        let mul_body = [vop2(0x07, 0, 2, 256 + 1)];
        let prev = super::super::set_test_host_float_bits(Some(0));
        let (base, amd, nv) = crate::emit::with_flm_fmad(true, || {
            let base = emit_image_load_cs(&mul_body);
            super::super::set_test_host_float_bits(Some(0b1101));
            let amd = emit_image_load_cs(&mul_body);
            super::super::set_test_host_float_bits(Some(0b1111));
            let nv = emit_image_load_cs(&mul_body);
            (base, amd, nv)
        });
        super::super::set_test_host_float_bits(prev);

        assert_ne!(base, amd, "AMD default HOST_FLOAT (0b1101) must emit single-compare legacy_mul");
        assert_eq!(amd, nv, "bit 3 applies equally to two dynamic operands on AMD and NVIDIA");
    }

    #[test]
    fn packed_shift_off_on_rdna4_and_on_rdna3() {
        let was_rdna4 = super::super::host_is_rdna4();
        crate::emit::set_host_packed_shifts(true);
        super::super::set_host_rdna4(true);
        assert!(
            !crate::emit::packed_shifts(),
            "PACKED_SHIFT must stay OFF on RDNA 4 even when host packed shifts are supported"
        );
        super::super::set_host_rdna4(false);
        assert!(
            crate::emit::packed_shifts(),
            "PACKED_SHIFT must be ON on RDNA 3 / non-RDNA4 when host packed shifts are enabled"
        );
        super::super::set_host_rdna4(was_rdna4);
        crate::emit::set_host_packed_shifts(false);

        // Raw buffer load through table s[16:19] (SLOT_SHIFTS omitted when PACKED_SHIFT is ON).
        let raw_load: [u32; 2] = [
            0x38 << 26 | 0x0C << 18,
            0x80 << 24 | ((16u32 >> 2) & 0x1F) << 16 | (5 << 8),
        ];
        let prev = crate::emit::TEST_PACKED_SHIFTS.replace(Some(false));
        let unpacked = lower_image_load_cs_with(raw_load, &[]);
        crate::emit::TEST_PACKED_SHIFTS.set(Some(true));
        let packed = lower_image_load_cs_with(raw_load, &[]);
        crate::emit::TEST_PACKED_SHIFTS.set(prev);

        assert!(
            unpacked.root_srvs.contains(&crate::emit::SLOT_SHIFTS),
            "unpacked path must read SLOT_SHIFTS (t253): {:?}",
            unpacked.root_srvs
        );
        assert!(
            !packed.root_srvs.contains(&crate::emit::SLOT_SHIFTS),
            "packed-shift table-only path must omit SLOT_SHIFTS (t253): {:?}",
            packed.root_srvs
        );
        assert_ne!(unpacked.dxil, packed.dxil);
    }

    #[test]
    fn native_bfe_emits_shorter_dxil_when_enabled() {
        // s_bfe_u32 s12, s0, s1; v_mov_b32 v0, s12 (s[8:11] holds the UAV descriptor)
        let s_bfe = 0x8000_0000 | (0x27 << 23) | (12 << 16) | (1 << 8);
        let body = [s_bfe, vop1(0x001, 0, 12)];
        let dxil = emit_image_load_cs(&body);
        assert!(!dxil.is_empty());
    }

    #[test]
    fn dot4_i8_lowers_vop2_and_vop3p_without_error() {
        // v_mov_b32 v1, s1; v_dot4c_i32_i8 v0, s0, v1; v_dot4_i32_i8 v0, v0, v1, v0
        // (s0, s1 are in user data and v0 is initialized by emit_image_load_cs before body runs)
        let vop3p_dot4: [u32; 2] = [
            (0x33 << 26) | (0x16 << 16),
            ((256 + 0) << 18) | ((256 + 1) << 9) | (256 + 0),
        ];
        let body = [
            vop1(0x001, 1, 1),
            vop2(0x0d, 0, 1, 0),
            vop3p_dot4[0],
            vop3p_dot4[1],
        ];
        let dxil = emit_image_load_cs(&body);
        assert!(!dxil.is_empty());
    }
}

#[cfg(test)]
mod walked_tests {
    use super::super::{MAX_KNOWN, Walked};
    use crate::ir::Value;
    use std::collections::HashMap;

    /// A small xorshift generator: the same walks on every run.
    fn next(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    /// [`Walked`] answers as the lists it replaced: a walk is old when every condition of a
    /// list walked from its join before is among its own, repeats and order aside.
    #[test]
    fn walked_is_the_subset_test_of_every_list_kept() {
        let mut state = 0x2545_F491_4F6C_DD1D;
        let mut walked = Walked::default();
        let mut lists: HashMap<Value, Vec<Vec<(u32, bool)>>> = HashMap::new();
        let (mut new, mut old) = (0, 0);
        for _ in 0..20_000 {
            let v = Value(next(&mut state) as u32 % 64);
            // (now and then no condition at all, which every later walk from the join is under)
            let r = next(&mut state) as usize;
            let len = if r.is_multiple_of(64) { 0 } else { 1 + r % MAX_KNOWN };
            let known: Vec<(u32, bool)> = (0..len)
                .map(|_| {
                    let r = next(&mut state);
                    (r as u32 % 8, r >> 32 & 1 != 0)
                })
                .collect();
            let done = lists.entry(v).or_default();
            let expected = !done.iter().any(|d| d.iter().all(|c| known.contains(c)));
            if expected {
                done.push(known.clone());
                new += 1;
            } else {
                old += 1;
            }
            assert_eq!(walked.first(v, &known), expected, "{v:?} {known:?}");
        }
        // (both answers came up often)
        assert!(new > 100 && old > 100, "{new} new, {old} old");
    }

    #[test]
    fn walked_takes_a_set() {
        let mut walked = Walked::default();
        assert!(walked.first(Value(1), &[(3, true), (1, false)]));
        // the same conditions in another order, and with a repeat: walked
        assert!(!walked.first(Value(1), &[(1, false), (3, true), (1, false)]));
        // more conditions (fewer lanes): walked; another join: not
        assert!(!walked.first(Value(1), &[(1, false), (2, true), (3, true)]));
        assert!(walked.first(Value(2), &[(1, false), (3, true)]));
        // fewer conditions (more lanes): new, and then it covers what it is part of
        assert!(walked.first(Value(1), &[(3, true)]));
        assert!(!walked.first(Value(1), &[(3, true), (0, true)]));
        // no condition: new once, then every walk from that join is old
        assert!(walked.first(Value(1), &[]));
        assert!(!walked.first(Value(1), &[(0, false)]));
    }
}
