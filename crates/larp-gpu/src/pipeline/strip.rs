//! A mesh pipeline for tests of the draws (`crate::draw`'s `vertices_test`): a strip over the target's left half, with the vertex program it once was and
//! the one for its corners. `larp-shader`'s `shapes_tests` writes the three down; there is no program of a console's in it.
use super::*;
use larp_shader::emit::{AsVertices, HostShader, UserData};

/// In the place of the console's container.
pub(super) const CONTAINER: &[u8] = b"strip";

/// What any of them reads: the first two of the root constants (how far to the right, and how many triangles).
fn program(stage: larp_shader::HwStage, dxil: &[u8]) -> HostShader {
    let constant = |n| UserData { index: n, slot: 0, root: larp_shader::RootType::Constants, dword: n };
    HostShader {
        stage,
        dxil: dxil.to_vec(),
        user_data: vec![constant(0), constant(1)],
        samplers: Vec::new(),
        static_samplers: Vec::new(),
        root_cbvs: Vec::new(),
        root_srvs: Vec::new(),
        root_uavs: Vec::new(),
        root_indexed_views: Vec::new(),
        half_views: Vec::new(),
        half_accesses: 0,
        lds_meetings: [0; 2],
        constant_reads: Vec::new(),
        slot_views: Vec::new(),
        promoted_cbvs: Vec::new(),
        promoted_srvs: Vec::new(),
        promoted_table_srvs: Vec::new(),
        promoted_bundle: 0,
        promoted_samplers: Vec::new(),
        promoted_table_uavs: Vec::new(),
        raw_uav_shift_base: 0,
        packed_shifts: false,
    }
}

/// [`larp_shader::emit::mesh_as_vertices`] of [`CONTAINER`].
pub(super) fn apart(_: &[u8], _: &[u8], _: Option<&[u8]>, _: bool) -> Result<AsVertices, String> {
    Ok(AsVertices {
        vertex: program(larp_shader::HwStage::Ms, include_bytes!("../draw/testdata/strip.vertex.dxil")),
        corners: program(larp_shader::HwStage::Ms, include_bytes!("../draw/testdata/strip.corners.dxil")),
        reads: vec![(0, larp_shader::emit::USER_DATA_SPACE, 2)],
    })
}

/// Two pipelines of the title's, alike but that the second one's draws have the vertex program too.
pub(crate) fn pipelines() -> [This; 2] {
    let mut mesh = Translated {
        host: program(larp_shader::HwStage::Ms, include_bytes!("../draw/testdata/strip.mesh.dxil")),
        used: Vec::new(),
        stores: false,
        stores_by_address: false,
        stores_images: false,
        threads: None,
        replaced: false,
        dxil: Mutex::new(None),
        plan: OnceLock::new(),
    };
    mesh.store_dxil();
    let shaders = vec![Arc::new(Shader {
        stage: "mesh",
        hash: "000000000000517a".to_owned(),
        cull: false,
        once: false,
        ambient: None,
        container: CONTAINER.to_vec(),
        builder_spilled: OnceLock::new(),
        translated: OnceLock::from(Some(mesh)),
        compile_started: Default::default(),
        unreplaced: OnceLock::new(),
        quad: OnceLock::new(),
    })];
    let state = host::GraphicsState::depth_alone();
    let meshes = make::made_already(shaders.clone(), host::HostPipeline::new(&shaders, Some(&state), false).expect("a mesh pipeline"));
    let vertices = make::made_already(shaders.clone(), host::HostPipeline::as_vertices(&shaders, &state).expect("a pipeline with a vertex program"));
    [None, Some(vertices)].map(|vertices| {
        let p = Box::new(Pipeline {
            object: Object::new(&FUNCTIONS),
            packet: [0; 8],
            host: meshes.clone(),
            quad: OnceLock::new(),
            vertices: OnceLock::from(vertices),
            builder: false,
            shaders: shaders.clone(),
            bound: std::sync::atomic::AtomicBool::new(false),
            screen: phone::role_of(&shaders),
            phone: OnceLock::new(),
        });
        Box::into_raw(p).cast_const().cast()
    })
}
