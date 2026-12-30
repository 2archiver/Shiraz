//! Shiraz: a mesh program comes apart into the vertex program it was and the one that writes its corners' numbers ([`super::bitcode::mesh_vertex`]).
use crate::native::{HwStage, MeshIo, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource};
use crate::{io, ir, resource, structure};

const VCC_LO: u32 = 106;
const EXEC_LO: u32 = 126;

const fn sop1(op: u32, sdst: u32, ssrc: u32) -> u32 {
    0xBE80_0000 | sdst << 16 | op << 8 | ssrc
}
const fn sop2(op: u32, sdst: u32, ssrc0: u32, ssrc1: u32) -> u32 {
    0x8000_0000 | op << 23 | sdst << 16 | ssrc1 << 8 | ssrc0
}
const fn vop1(op: u32, vdst: u32, src0: u32) -> u32 {
    0x7E00_0000 | vdst << 17 | op << 9 | src0
}
const fn vop2(op: u32, vdst: u32, src0: u32, vsrc1: u32) -> u32 {
    op << 25 | vdst << 17 | vsrc1 << 9 | src0
}
/// `exec` is `s22` again.
const ALL_AGAIN: u32 = sop2(0x10, EXEC_LO, EXEC_LO, 22);
/// `s_and_saveexec_b32 s22, vcc_lo`.
const ONLY_THOSE: u32 = sop1(0x3C, 22, VCC_LO);
const MOVE: u32 = 0x03;
const ADD: u32 = 0x25;
const ADD_F: u32 = 0x03;
const MUL_F: u32 = 0x08;

/// A console mesh program of 128 threads (four waves of 32) that draws a strip over 64 vertices from the target's upper to its lower edge and back, a
/// 64th of its width each, `s8` (a float of the title's root constants) to the right of its left edge, and as many triangles of it as `s9` says (62 are all).
fn strip() -> Vec<u32> {
    let mut w = vec![sop1(MOVE, 13, 0x80)];
    // v_mbcnt_lo_u32_b32 v0, -1, 0; s4 = the wave's number * 32; v0 += s4
    w.extend([0xD765_0000, 193 | 128 << 9, sop2(0x27, 4, 3, 255), 0x0004_0018, sop2(0x1E, 4, 4, 133), vop2(ADD, 0, 4, 0)]);
    // 64 vertices, s9 triangles; thread 0 says so.
    w.extend([sop1(MOVE, 20, 192), sop1(MOVE, 21, 9)]);
    w.extend([0x7C00_0000 | 0xC2 << 17 | 128, ONLY_THOSE, 0xBF80_0000 | 8 << 16 | 3]);
    w.extend([sop2(0x1E, 23, 21, 140), sop2(0x10, 124, 20, 23), 0xBF90_0009, ALL_AGAIN]);
    // v6 = v0 | (v0 + 1) << 10 | (v0 + 2) << 20
    w.extend([vop2(ADD, 6, 129, 0), vop2(0x1A, 6, 138, 6), vop2(ADD, 7, 130, 0), vop2(0x1A, 7, 148, 7), vop2(0x1C, 6, 262, 7), vop2(0x1C, 6, 262, 0)]);
    // x = v0 / 64 - 1 + s8, y = v0 odd: 1, even: -1, z = 0, w = 1
    w.extend([vop1(0x006, 1, 256), vop2(MUL_F, 1, 255, 1), 0x3C80_0000, vop2(ADD_F, 1, 243, 1), vop2(ADD_F, 1, 8, 1)]);
    w.extend([vop2(0x1B, 2, 129, 0), vop1(0x006, 2, 258), vop2(MUL_F, 2, 244, 2), vop2(ADD_F, 2, 243, 2), vop1(0x001, 3, 128), vop1(0x001, 4, 242)]);
    // Primitive v0, if it is below s21; vertex v0, if it is below s20.
    let below = |n: u32| 0x7C00_0000 | 0xC4 << 17 | n;
    w.extend([below(21), ONLY_THOSE, 0xF800_0141, 6, ALL_AGAIN, below(20), ONLY_THOSE, 0xF800_08CF, 0x0403_0201, ALL_AGAIN, 0xBF81_0000]);
    w
}

/// `code` with four root constants from `s8` on and a table of one buffer in `s12`, translated as for a pack.
fn translated(code: &[u32], lds_bytes: u32) -> super::HostShader {
    let root = |root, sgprs, user_data, slot| RootParam { root, table_offset_dwords: 0, sgprs, base_register: 0, user_data, slot };
    let native = NativeProgram {
        stage: HwStage::Ms,
        wave64: false,
        vgprs: 8,
        layout: vec![root(RootType::Constants, 4, 0, 0), root(RootType::Table, 1, 4, 1)],
        used: vec![UsedResource { kind: ResourceType::Srv, root: RootType::Table, table_offset_dwords: 0, lower_bound: 0, stride: 0, dwords: 4, user_data: 4, slot: 1 }],
        io: StageIo::Ms(MeshIo { outputs: Vec::new(), clip_cntl: 0, threads: 128, max_vertices: 128, max_primitives: 128, topology: 2, lds_bytes }),
        code: code.iter().flat_map(|w| w.to_le_bytes()).collect(),
    };
    // One element, the position (float4 in row 0).
    let mut position: Vec<u8> = [1u32, 8, 0, 40, 0, 1, 3, 0, 0xF, 0].iter().flat_map(|w| w.to_le_bytes()).collect();
    position.extend_from_slice(b"SV_Position\0");
    let parts = vec![crate::dxbc::Part { fourcc: crate::dxbc::FourCC::OSG1, offset: 0, data: &position }];
    let c = crate::dxbc::Container { digest: [0; 16], version: (0, 0), size: 0, parts, raw: &[] };
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("read");
    let st = structure::structure(&p).expect("its loops and branches");
    let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("its resources");
    let io = io::raise(&p, &native).expect("what goes in and out");
    super::with_lean(true, || super::with_own_turns(|| super::with_rooted(true, || super::with_tables(true, || super::emit(&c, &native, &p, &st, &io, &res))))).expect("translated")
}

/// Where `SHIRAZ_SHAPES_TO` names a folder the three programs go there: a test of `darner-pc`'s draws with them (`src/render/testdata/strip.*.dxil`).
#[test]
fn a_mesh_program_comes_apart_into_a_vertex_program_and_its_corners() {
    let _ = super::take_vertex_pair_result();
    let mesh = super::with_vertex_pair(true, || translated(&strip(), 0));
    let pair = super::take_vertex_pair_result().expect("asked for");
    let (vertex, corners, _) = pair.expect("nothing in it that a vertex program has not");
    // (Not asked for, none is made, and the mesh program is the same either way.)
    let alone = translated(&strip(), 0);
    assert!(super::take_vertex_pair_result().is_none());
    assert_eq!(alone.dxil, mesh.dxil);
    let all = [("mesh", &mesh.dxil), ("vertex", &vertex), ("corners", &corners)];
    for (name, code) in all {
        assert_eq!((&code[..4], code[24..28] == (code.len() as u32).to_le_bytes()), (&b"DXBC"[..], true), "{name}");
        // (Where Microsoft's validator is at hand.)
        if let Ok(mut v) = super::validator::Validator::load(super::validator::Validator::default_path().as_deref()) {
            if let Err(why) = v.validate(&mut code.to_vec()) {
                panic!("{name}: {why:?}");
            }
        }
    }
    if let Some(to) = std::env::var_os("SHIRAZ_SHAPES_TO").map(std::path::PathBuf::from) {
        for (name, code) in all {
            std::fs::write(to.join(format!("strip.{name}.dxil")), code).unwrap();
        }
        println!("{:?}", mesh.user_data);
    }
}

/// A program whose threads share memory stays what it is.
#[test]
fn what_a_vertex_program_cannot_do_is_refused() {
    let _ = super::take_vertex_pair_result();
    super::with_vertex_pair(true, || translated(&strip(), 4));
    let said = super::take_vertex_pair_result().expect("asked for");
    assert_eq!(said.map(|(v, c, _)| (v.len(), c.len())), Err("the group shares memory"));
}
