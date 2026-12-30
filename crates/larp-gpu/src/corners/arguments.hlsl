// The arguments of many draws with vertex programs in the place of mesh programs (../corners.rs). The same as Native's native/crates/darner-pc/shaders/corners_arguments.hlsl.
//
//   dxc -T cs_6_0 -E main -Fo arguments.dxil arguments.hlsl
//
// The engine draws with {groups, 1, 1}, which the card wrote itself. For each draw this takes a piece of a ring of numbers of corners, 384 a
// group, and writes into the draw's slot: an indexed draw's {384 x groups, 1, start, 0, 0}, then the {groups, 1, 1} of the program that writes
// those numbers. The ring has one counter that never goes back. Where a piece would lie over the ring's end, the next one is taken from its
// beginning.
//
// A slot with its highest bit set belongs to a mesh program in quarters: it gets {4, groups, 1} and nothing else.
ByteAddressBuffer from : register(t0, space7);      // a buffer with the engine's arguments
ByteAddressBuffer draws : register(t1, space7);     // for each draw: where its arguments lie in `from`, and its slot
RWByteAddressBuffer to : register(u0, space7);      // the slots, 32 bytes each, and the ring's counter behind them
cbuffer B : register(b0, space7) { uint count; uint room; uint max_groups; };

static const uint COUNTER = 65536 * 32;

[numthreads(64, 1, 1)]
void main(uint i : SV_DispatchThreadID) {
    if (i >= count) return;
    uint2 d = draws.Load2(8 * i);
    uint3 g = from.Load3(d.x);
    uint groups = g.y && g.z ? g.x : 0;
    // Half of the active ring (`room / 2 / 384`): twice as many still fit in the ring.
    if (groups > max_groups) groups = 0;
    if (d.y >> 31) {
        to.Store3((d.y & 0x7fffffff) * 32, uint3(4, groups, 1));
        return;
    }
    uint n = groups * 384, at = 0;
    if (n) {
        uint mask = room - 1;
        to.InterlockedAdd(COUNTER, n, at);
        // (The others take theirs meanwhile, so the next piece may lie over the end as well.)
        [loop] while ((at & mask) + n > room) to.InterlockedAdd(COUNTER, n, at);
        at &= mask;
    }
    to.Store4(d.y * 32, uint4(n, 1, at, 0));
    to.Store4(d.y * 32 + 16, uint4(0, groups, 1, 1));
}
