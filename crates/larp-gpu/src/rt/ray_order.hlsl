// What one ray finds in the top level at `t0`: how it ended (0: it met nothing), then the instance it met.
// For `ray_order_tests.rs`, which compiles it with the Windows SDK's dxc.
RaytracingAccelerationStructure scene : register(t0);
RWByteAddressBuffer found : register(u0);

[numthreads(1, 1, 1)]
void main() {
    RayDesc ray;
    ray.Origin = float3(0.25, 0.25, -1.0);
    ray.TMin = 0.0;
    ray.Direction = float3(0.0, 0.0, 1.0);
    ray.TMax = 1000.0;
    RayQuery<RAY_FLAG_FORCE_OPAQUE> query;
    query.TraceRayInline(scene, RAY_FLAG_NONE, 0xFF, ray);
    query.Proceed();
    bool met = query.CommittedStatus() == COMMITTED_TRIANGLE_HIT;
    found.Store2(0, uint2(query.CommittedStatus(), met ? query.CommittedInstanceID() : 0u));
}
