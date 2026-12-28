//! Root signatures.
//!
//! Serializing goes to the host's `D3D12SerializeRootSignature` (or its
//! versioned form): the description is laid out as on PC, and the blob it
//! returns works as the console's, whose two methods sit in the same slots.
//! The console's own flags (bit 24 and up) are dropped first.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::{CStr, c_void};
use std::sync::OnceLock;

use crate::object::{
    self, E_INVALIDARG, E_NOTIMPL, HRESULT, Iid, Object, ROOT_SIGNATURE, Table, This, guid,
};
use crate::resource::PAGEABLE_IIDS;

const ROOT_SIGNATURE_IIDS: [Iid; 3] = [
    guid(
        0xc54a6b66,
        0x72df,
        0x4ee8,
        [0x8b, 0xe5, 0xa9, 0x46, 0xa1, 0x42, 0x92, 0x14],
    ),
    PAGEABLE_IIDS[1],
    PAGEABLE_IIDS[2],
];

const CONSOLE_FLAGS: u32 = 0xff00_0000;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Desc {
    parameter_count: u32,
    parameters: *const c_void,
    sampler_count: u32,
    samplers: *const c_void,
    flags: u32,
}

/// Every version's description starts with the fields of [`Desc`].
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VersionedDesc {
    version: u32,
    desc: Desc,
}

type Serialize =
    unsafe extern "system" fn(*const Desc, u32, *mut *mut c_void, *mut *mut c_void) -> HRESULT;
type SerializeVersioned =
    unsafe extern "system" fn(*const VersionedDesc, *mut *mut c_void, *mut *mut c_void) -> HRESULT;

/// An export of the host's `d3d12.dll` in System32, looked up once.
fn host_export(cache: &OnceLock<Option<usize>>, name: &CStr) -> Option<usize> {
    *cache.get_or_init(|| {
        use windows_sys::Win32::System::LibraryLoader::{
            GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
        };
        let dll: Vec<u16> = "d3d12.dll".encode_utf16().chain([0]).collect();
        // SAFETY: a NUL-terminated name; System32 only.
        let module = unsafe {
            LoadLibraryExW(
                dll.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return None;
        }
        // SAFETY: a loaded module and a NUL-terminated name.
        unsafe { GetProcAddress(module, name.as_ptr().cast()) }.map(|f| f as usize)
    })
}

/// Root signature flags (CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED 0x400 and
/// SAMPLER_HEAP_DIRECTLY_INDEXED 0x800) a `d3d12.dll` older than Windows
/// 11's refuses with `E_INVALIDARG`. The title sets them on most of its root
/// signatures; a refusal makes it drop the program without a word, and it
/// later reads the null program (title+0xb5a5f8): a crash seconds after the
/// start. Where the host refuses, it is asked again without them, and they
/// are written into the blob it returns.
///
/// Found by Aspect12 in qfv (14e63621, GPL-3.0-or-later); there they are kept
/// from every host, here only from one that has just refused them.
const NEWER_HOST_FLAGS: u32 = 0xc00;

/// Calls the host's serializer (`call`) with `desc`, and once more without
/// [`NEWER_HOST_FLAGS`] where it refuses them.
fn serialized(desc: Desc, blob: *mut *mut c_void, call: impl Fn(&Desc) -> HRESULT) -> HRESULT {
    let first = call(&desc);
    let kept = desc.flags & NEWER_HOST_FLAGS;
    if first != E_INVALIDARG || kept == 0 {
        return first;
    }
    let again = call(&Desc { flags: desc.flags & !NEWER_HOST_FLAGS, ..desc });
    if again >= 0 && !blob.is_null() {
        // SAFETY: the title's out pointer, just written by the host.
        restore_flags(unsafe { *blob }, kept);
        static TOLD: std::sync::Once = std::sync::Once::new();
        TOLD.call_once(|| {
            tracing::info!(
                flags = format_args!("{kept:#x}"),
                "root signatures: this Windows refuses flags the title sets; they are kept from it and written back into what it returns"
            );
        });
    }
    again
}

/// Writes `flags` into the flags word of a serialized root signature.
fn restore_flags(blob: *mut c_void, flags: u32) {
    if blob.is_null() {
        return;
    }
    // SAFETY: an `ID3DBlob` the host just made: its first word is its table
    // of functions, GetBufferPointer fourth and GetBufferSize fifth.
    let bytes = unsafe {
        let table = *blob.cast::<*const usize>();
        let pointer: unsafe extern "system" fn(*mut c_void) -> *mut u8 = std::mem::transmute(*table.add(3));
        let length: unsafe extern "system" fn(*mut c_void) -> usize = std::mem::transmute(*table.add(4));
        let (data, size) = (pointer(blob), length(blob));
        if data.is_null() {
            return;
        }
        std::slice::from_raw_parts_mut(data, size)
    };
    if let Some(at) = flags_at(bytes) {
        let old = u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"));
        bytes[at..at + 4].copy_from_slice(&(old | flags).to_le_bytes());
    }
}

/// Where the flags word is in a serialized root signature: in its container's
/// `RTS0` part, behind its 8-byte header, the version, and the parameters' and
/// the samplers' count and offset.
fn flags_at(bytes: &[u8]) -> Option<usize> {
    let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize);
    if bytes.get(..4)? != b"DXBC" {
        return None;
    }
    let at = (0..word(28)?).map_while(|i| word(32 + 4 * i)).find(|&at| bytes.get(at..at + 4) == Some(b"RTS0"))?;
    word(at + 28).map(|_| at + 28)
}

fn without_console_flags(desc: Desc) -> Desc {
    if desc.flags & CONSOLE_FLAGS != 0 {
        tracing::debug!(
            flags = format_args!("{:#x}", desc.flags),
            "root signature: the console's flags dropped"
        );
    }
    Desc {
        flags: desc.flags & !CONSOLE_FLAGS,
        ..desc
    }
}

/// `d3d12_xs!D3D12SerializeRootSignature`.
pub extern "system" fn serialize(
    desc: *const Desc,
    version: u32,
    blob: *mut *mut c_void,
    error: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: the title passes a description (null is tolerated).
    let Some(&desc) = (unsafe { desc.as_ref() }) else {
        return E_INVALIDARG;
    };
    static FUNCTION: OnceLock<Option<usize>> = OnceLock::new();
    let Some(address) = host_export(&FUNCTION, c"D3D12SerializeRootSignature") else {
        tracing::warn!("root signatures: no host d3d12.dll to serialize them");
        return E_NOTIMPL;
    };
    serialized(without_console_flags(desc), blob, |desc| {
        // SAFETY: the export has this signature; it takes what the title passed.
        unsafe { std::mem::transmute::<usize, Serialize>(address)(desc, version, blob, error) }
    })
}

/// `d3d12_xs!D3D12SerializeVersionedRootSignature`.
pub extern "system" fn serialize_versioned(
    desc: *const VersionedDesc,
    blob: *mut *mut c_void,
    error: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: the title passes a description (null is tolerated).
    let Some(&desc) = (unsafe { desc.as_ref() }) else {
        return E_INVALIDARG;
    };
    static FUNCTION: OnceLock<Option<usize>> = OnceLock::new();
    let Some(address) = host_export(&FUNCTION, c"D3D12SerializeVersionedRootSignature") else {
        tracing::warn!("root signatures: no host d3d12.dll to serialize them");
        return E_NOTIMPL;
    };
    let serialize = |inner: &Desc| {
        let desc = VersionedDesc { desc: *inner, ..desc };
        // SAFETY: the export has this signature; it takes what the title passed.
        unsafe { std::mem::transmute::<usize, SerializeVersioned>(address)(&desc, blob, error) }
    };
    serialized(without_console_flags(desc.desc), blob, serialize)
}

type Deserialize =
    unsafe extern "system" fn(*const u8, usize, *const Iid, *mut *mut c_void) -> HRESULT;

/// `d3d12_xs!D3D12CreateRootSignatureDeserializer`: our blobs are the
/// host's serialization, so the host's deserializer reads them, and its
/// object (IUnknown, then the description getter) is laid out as the
/// console's. The title's upscaler asks with the PC interface id.
pub extern "system" fn create_deserializer(
    blob: *const u8,
    size: usize,
    iid: *const Iid,
    out: *mut *mut c_void,
) -> HRESULT {
    if blob.is_null() || out.is_null() {
        return E_INVALIDARG;
    }
    static FUNCTION: OnceLock<Option<usize>> = OnceLock::new();
    let Some(address) = host_export(&FUNCTION, c"D3D12CreateRootSignatureDeserializer") else {
        tracing::warn!("root signatures: no host d3d12.dll to deserialize them");
        return E_NOTIMPL;
    };
    // SAFETY: the export has this signature; it takes what the title passed.
    unsafe { std::mem::transmute::<usize, Deserialize>(address)(blob, size, iid, out) }
}

#[repr(C)]
struct RootSignature {
    object: Object,
    /// The serialized form, kept for translating pipelines later.
    blob: Vec<u8>,
}

/// Device method.
pub(crate) extern "system" fn create(
    _: This,
    _nodes: u32,
    blob: *const u8,
    size: usize,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    if blob.is_null() || size == 0 {
        return E_INVALIDARG;
    }
    // SAFETY: the title passes `size` bytes.
    let blob = unsafe { std::slice::from_raw_parts(blob, size) }.to_vec();
    tracing::debug!(size, "root signature: created");
    let root = Box::new(RootSignature {
        object: Object::new(&FUNCTIONS),
        blob,
    });
    object::hand_out(ROOT_SIGNATURE, root, iid, &ROOT_SIGNATURE_IIDS, out)
}

extern "system" fn query(this: This, iid: *const Iid, out: *mut This) -> HRESULT {
    let found = object::is(iid, &ROOT_SIGNATURE_IIDS).then_some(this);
    object::answer(ROOT_SIGNATURE, iid, found, out)
}
extern "system" fn release(this: This) -> u32 {
    object::release_boxed::<RootSignature>(this)
}

/// IUnknown 3, object 4, device child 1.
static FUNCTIONS: Table<24> = {
    let mut f = object::d3d12_object(object::missing_table::<ROOT_SIGNATURE, 24>());
    f[0] = query as *const ();
    f[2] = release as *const ();
    f[7] = object::parent_device as *const (); // 0x38
    Table(f)
};

/// A host that refuses the flags is asked again without them; one that takes them is asked once,
/// and every other refusal stays one. The flags word is found in a serialized root signature.
#[cfg(test)]
#[test]
fn flags_an_older_windows_refuses_are_kept_from_it() {
    let desc = |flags| Desc { parameter_count: 0, parameters: std::ptr::null(), sampler_count: 0, samplers: std::ptr::null(), flags };
    let asked = std::cell::RefCell::new(Vec::new());
    let older = |d: &Desc| {
        asked.borrow_mut().push(d.flags);
        if d.flags & NEWER_HOST_FLAGS != 0 { E_INVALIDARG } else { object::S_OK }
    };
    assert_eq!(serialized(desc(0xc01), std::ptr::null_mut(), older), object::S_OK);
    assert_eq!(asked.take(), [0xc01, 1]);
    assert_eq!(serialized(desc(1), std::ptr::null_mut(), older), object::S_OK);
    assert_eq!(asked.take(), [1]);
    assert_eq!(serialized(desc(1), std::ptr::null_mut(), |_| E_INVALIDARG), E_INVALIDARG);

    let mut bytes = vec![0; 36 + 8 + 24];
    bytes[..4].copy_from_slice(b"DXBC");
    bytes[28] = 1;
    bytes[32] = 36;
    bytes[36..40].copy_from_slice(b"RTS0");
    assert_eq!(flags_at(&bytes), Some(36 + 28));
    assert_eq!(flags_at(&bytes[..60]), None);
    assert_eq!(flags_at(b"none of ours"), None);
}
