// The passes of the ambient light as Shiraz 4.1 had them, bounce light and all, for the test that they make the same picture without it.
// Depth SRV is VOLATILE: keep/mean/air/reflect do not bind a depth SRV.
// Shiraz 3.5: t1 is the bounce light's own depth (only `raise` reads it, with the bounce light on).
#define RS "RootConstants(num32BitConstants=17, b0), DescriptorTable(SRV(t0, flags=DESCRIPTORS_VOLATILE)), DescriptorTable(UAV(u0)), UAV(u1), UAV(u2), UAV(u3), UAV(u4), DescriptorTable(SRV(t1, flags=DESCRIPTORS_VOLATILE))"
#define CX 64
#define CY 36
#define CELLS (CX * CY)
#define PX 160
#define PY 90
// Shiraz 3.1 bounce light: the light the surfaces seen send out, at 320x180.
#define NX 320
#define NY 180
cbuffer Set : register(b0) {
    float level; float constant; float strength; float radius;
    float near; float tan_y; uint width; uint height;
    float follow; float most; float air; float jump;
    float fresh; float dt; float detail;
    float bounce; float bounce_radius;
};
Texture2D<float> depth : register(t0);
// Shiraz 3.5: the depth the bounce light reads, apart from the ambient light's (`depth`), so the
// ambient light comes out as it did whatever this one holds.
Texture2D<float> depth_b : register(t1);
RWStructuredBuffer<float4> cells : register(u1);
RWStructuredBuffer<float4> points : register(u2);
RWStructuredBuffer<float4> nearby : register(u3);
// Shiraz 3.2: a tally of every 256th pixel (16 x 16) of `raise` with the bounce light on: those
// looked at, those it added light to, and those it made brighter in the end (see `log_time`).
RWByteAddressBuffer tally : register(u4);
static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);

float3 seen(int2 p, float2 size) {
    float d = depth.Load(int3(clamp(p, int2(0, 0), int2(size) - 1), 0));
    float z = min(near / max(d, 1e-7), 1000.0);
    float2 ndc = (float2(p) + 0.5) / size * 2.0 - 1.0;
    return float3(ndc.x * tan_y * size.x / size.y * z, -ndc.y * tan_y * z, z);
}

// Shiraz 3.5: `seen` from the bounce light's depth.
float3 seen_b(int2 p, float2 size) {
    float d = depth_b.Load(int3(clamp(p, int2(0, 0), int2(size) - 1), 0));
    float z = min(near / max(d, 1e-7), 1000.0);
    float2 ndc = (float2(p) + 0.5) / size * 2.0 - 1.0;
    return float3(ndc.x * tan_y * size.x / size.y * z, -ndc.y * tan_y * z, z);
}

#ifdef KEEP
RWTexture2D<float3> radiance : register(u0);
[RootSignature(RS)]
[numthreads(8, 4, 1)]
void keep(uint3 at : SV_DispatchThreadID) {
    uint w, h;
    radiance.GetDimensions(w, h);
    float3 sum = 0;
    for (uint y = 0; y < 5; y++) for (uint x = 0; x < 5; x++) {
        uint2 p = uint2((float2(at.xy) + (float2(x, y) + 0.5) / 5.0) * float2(w, h) / float2(CX, CY));
        float3 c = max(radiance[p], 0.0);
        c = any(isnan(c)) || any(isinf(c)) ? 0.0 : c;
        // Soft Reinhard compression at 18.0 linear HDR: preserves true Miami
        // outdoor daylight HDR (so metallic/white vehicles stay bright white
        // instead of dark charcoal) while keeping sunlit window glints (100+)
        // from blowing out indoor diffuse bounce light.
        float lum = dot(c, LUMA);
        sum += c / (1.0 + lum / 18.0);
    }
    cells[at.y * CX + at.x] = float4(sum / 25.0, 1.0);
}
// Shiraz 3.1 bounce light: the same compressed light as `keep`, at NX x NY.
[RootSignature(RS)]
[numthreads(8, 4, 1)]
void keep_near(uint3 at : SV_DispatchThreadID) {
    if (at.x >= NX || at.y >= NY) return;
    uint w, h;
    radiance.GetDimensions(w, h);
    float3 sum = 0;
    for (uint y = 0; y < 2; y++) for (uint x = 0; x < 2; x++) {
        uint2 p = min(uint2((float2(at.xy) + (float2(x, y) + 0.5) / 2.0) * float2(w, h) / float2(NX, NY)), uint2(w, h) - 1);
        float3 c = max(radiance[p], 0.0);
        c = any(isnan(c)) || any(isinf(c)) ? 0.0 : c;
        float lum = dot(c, LUMA);
        sum += c / (1.0 + lum / 18.0);
    }
    nearby[at.y * NX + at.x] = float4(sum / 4.0, 1.0);
}
groupshared float3 gs_mean[64];
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void mean(uint tid : SV_GroupIndex) {
    float3 sum = 0;
    for (uint i = tid; i < CELLS; i += 64) sum += cells[i].rgb;
    gs_mean[tid] = sum;
    GroupMemoryBarrierWithGroupSync();
    if (tid < 32) gs_mean[tid] += gs_mean[tid + 32];
    GroupMemoryBarrierWithGroupSync();
    if (tid < 16) gs_mean[tid] += gs_mean[tid + 16];
    GroupMemoryBarrierWithGroupSync();
    if (tid < 8) gs_mean[tid] += gs_mean[tid + 8];
    GroupMemoryBarrierWithGroupSync();
    if (tid < 4) gs_mean[tid] += gs_mean[tid + 4];
    GroupMemoryBarrierWithGroupSync();
    if (tid < 2) gs_mean[tid] += gs_mean[tid + 2];
    GroupMemoryBarrierWithGroupSync();
    if (tid == 0) {
        float4 was = cells[CELLS];
        float3 now = (gs_mean[0] + gs_mean[1]) / CELLS;
        float a = max(dot(now, LUMA), 1e-5), b = max(dot(was.rgb, LUMA), 1e-5);
        bool jumped = jump > 0.0 && max(a / b, b / a) > jump;
        float age = was.a > 0.0 && !jumped ? was.a + dt : 0.001;
        cells[CELLS] = float4(was.a > 0.0 ? lerp(was.rgb, now, jumped ? 1.0 : follow) : now, age);
    }
}
#endif

#ifdef PLACE
[RootSignature(RS)]
[numthreads(8, 4, 1)]
void place(uint3 at : SV_DispatchThreadID) {
    float2 size = float2(width, height);
    float3 p = seen(int2((float2(at.xy) + 0.5) * size / float2(CX, CY)), size);
    // Cap cell solid-angle weight at 600.0: preserves natural bright outdoor sky
    // illumination (p.z = 10-50m -> weight 100-600) while preventing a tiny window
    // seen from inside a room from having weight 1,000,000 and flooding the room.
    // AURA: 600 still let a sunlit window (a street 25 m away) outweigh a
    // wall 3 m away about thirty to one and blow the room out; 100 (10 m)
    // keeps outdoors even (every far cell alike) and windows near the room's.
    float area_w = min(p.z * p.z, 100.0);
    cells[CELLS + 1 + at.y * CX + at.x] = float4(p, area_w);
}
#endif

#ifdef GATHER
// LDS-tiled gather (64x fewer global VRAM reads on RDNA 1 / Vega / Polaris).
groupshared float4 gs_pos[64];
groupshared float3 gs_lit[64];
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void gather(uint3 at : SV_DispatchThreadID, uint gid : SV_GroupIndex) {
    bool inside = at.x < PX && at.y < PY;
    float2 size = float2(width, height);
    uint2 clamped = min(at.xy, uint2(PX - 1, PY - 1));
    float3 p = seen(int2((float2(clamped) + 0.5) * size / float2(PX, PY)), size);
    float r2 = 0.25 + 0.0025 * p.z * p.z;
    float whole = 0;
    float3 toward = 0, light = 0, red = 0, green = 0, blue = 0;
    for (uint base = 0; base < CELLS; base += 64) {
        uint idx = base + gid;
        gs_pos[gid] = cells[CELLS + 1 + idx];
        gs_lit[gid] = cells[idx].rgb;
        GroupMemoryBarrierWithGroupSync();
        [unroll(4)]
        for (uint j = 0; j < 64; j++) {
            float4 c = gs_pos[j];
            float3 L = gs_lit[j];
            float3 d = c.xyz - p;
            float dd = dot(d, d);
            float w = c.w / (dd + r2);
            float3 wdir = (w * rsqrt(dd + 0.25 * r2)) * d;
            whole += w;
            toward += wdir;
            light += w * L;
            red += L.r * wdir;
            green += L.g * wdir;
            blue += L.b * wdir;
        }
        GroupMemoryBarrierWithGroupSync();
    }
    if (!inside) return;
    float inv = rcp(max(whole, 1e-6));
    light *= inv;
    toward *= inv;
    uint at0 = (at.y * PX + at.x) * 3;
    points[at0] = float4(red * inv - light.r * toward, light.r);
    points[at0 + 1] = float4(green * inv - light.g * toward, light.g);
    points[at0 + 2] = float4(blue * inv - light.b * toward, light.b);
}
#endif

#if defined(REFLECT) || defined(RAISE) || defined(AIR)
// 5-rule scrubber for uninitialized/corrupted RT-off screen-probe, reflection,
// and volumetric air garbage (magenta/violet/neon-green/cyan/lime sparkles)
// while keeping natural blue skies, foliage bounce, and warm indoor lamps intact.
bool is_probe_garbage(float3 c) {
    if (any(isnan(c)) || any(isinf(c))) return true;
    if (c.g < 0.78 * min(c.r, c.b) && max(c.r, c.b) > 0.015) return true;
    if (c.b > 3.5 * c.g && c.b > 1.35 * c.r && c.b > 0.015) return true;
    if (c.g > 1.42 * max(c.r, c.b) && c.g > 0.015) return true;
    if (c.r < 0.30 * min(c.g, c.b) && c.g > 0.85 * c.b && max(c.g, c.b) > 0.015) return true;
    if (c.b < 0.25 * min(c.r, c.g) && c.g > 0.88 * c.r && max(c.r, c.g) > 0.04) return true;
    return false;
}
#endif

#ifdef AIR
RWTexture3D<float3> scattered : register(u0);
[RootSignature(RS)]
[numthreads(8, 8, 2)]
void clear_air(uint3 at : SV_DispatchThreadID) {
    uint w, h, d;
    scattered.GetDimensions(w, h, d);
    if (at.x >= w || at.y >= h || at.z >= d) return;
    uint2 q = min(uint2((float2(at.xy) + 0.5) / float2(w, h) * float2(PX, PY)), uint2(PX - 1, PY - 1));
    uint at0 = (q.y * PX + q.x) * 3;
    float3 seen_there = float3(points[at0].w, points[at0 + 1].w, points[at0 + 2].w);
    float far = float(at.z) / float(d);
    float room_luma = dot(cells[CELLS].rgb, LUMA);
    float local_luma = dot(seen_there, LUMA);
    // Scene-adaptive indoor air clamp: tracks room brightness indoors without
    // dimming bright outdoor daylight atmosphere.
    float base_luma = lerp(min(room_luma, local_luma), local_luma, far);
    float cap = air * base_luma;
    float3 c = scattered[at];
    if (any(isnan(c)) || any(isinf(c))) {
        scattered[at] = 0.0;
        return;
    }
    c = max(c, 0.0);
    if (is_probe_garbage(c)) {
        scattered[at] = 0.0;
        return;
    }
    float has = dot(c, LUMA);
    if (has > cap && has > 1e-6) scattered[at] = c * (cap / has);
}
#endif

#ifdef REFLECT
RWTexture2D<float4> mirror : register(u0);
// Caps missed reflection sky-probe rays (CS_RayMiss_de6b91a6) to a multiple of
// surrounding room radiance so indoor glossy wooden floors & kitchen cabinets
// never blow out to blinding white when RT is off.
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void cap_reflect(uint3 at : SV_DispatchThreadID) {
    if (at.x >= width || at.y >= height) return;
    float2 g = (float2(at.xy) + 0.5) / float2(width, height) * float2(PX, PY) - 0.5;
    int2 g0 = int2(floor(g));
    float2 f = g - float2(g0);
    float3 all = 0;
    for (int k = 0; k < 4; k++) {
        int2 q = clamp(g0 + int2(k & 1, k >> 1), int2(0, 0), int2(PX, PY) - 1);
        float2 b = float2(k & 1 ? f.x : 1 - f.x, k >> 1 ? f.y : 1 - f.y);
        uint at0 = (q.y * PX + q.x) * 3;
        all += b.x * b.y * float3(points[at0].w, points[at0 + 1].w, points[at0 + 2].w);
    }
    all = lerp(all, cells[CELLS].rgb, 0.20) * level;
    // Purely scene-adaptive cap (no hardcoded indoor ceiling): preserves bright
    // outdoor daylight sky reflections on metallic cars & windows while clamping
    // indoor glossy wood floors & cabinets to room radiance.
    float cap = max(dot(all, LUMA) * most, 1e-6);
    float4 c = mirror[at.xy];
    float3 rgb = max(c.rgb, 0.0);
    if (any(isnan(c.rgb)) || any(isinf(c.rgb)) || is_probe_garbage(rgb)) {
        mirror[at.xy] = float4(all, c.a);
        return;
    }
    float has = dot(rgb, LUMA);
    if (has > cap && has > 1e-6) {
        mirror[at.xy] = float4(rgb * (cap / has), c.a);
    }
}
#endif

#ifdef RAISE
RWTexture2D<uint> light : register(u0);
float3 unpack(uint v) {
    return float3(v & 511, (v >> 9) & 511, (v >> 18) & 511) * exp2(float(v >> 27) - 24.0);
}
uint pack(float3 c) {
    c = clamp(c, 0.0, 65408.0);
    float top = max(c.r, max(c.g, c.b));
    int e = clamp(int(floor(log2(max(top, 1e-9)))) + 16, 0, 31);
    float scale = exp2(float(24 - e));
    if (top * scale >= 511.5) { e = min(e + 1, 31); scale = exp2(float(24 - e)); }
    uint3 m = min(uint3(c * scale + 0.5), 511u);
    return m.r | (m.g << 9) | (m.b << 18) | (uint(e) << 27);
}
float scrub1(float x) {
    return (isnan(x) || isinf(x)) ? 0.0 : max(x, 0.0);
}
float3 scrub3(float3 v) {
    return float3(scrub1(v.x), scrub1(v.y), scrub1(v.z));
}
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void raise(uint3 at : SV_DispatchThreadID) {
    float2 size = float2(width, height);
    if (at.x >= width || at.y >= height) return;
    int2 p = int2(at.xy);
    float3 c = seen(p, size);
    float3 l = seen(p + int2(-1, 0), size), r = seen(p + int2(1, 0), size);
    float3 u = seen(p + int2(0, -1), size), d = seen(p + int2(0, 1), size);
    float3 dx = abs(l.z - c.z) < abs(r.z - c.z) ? c - l : r - c;
    float3 dy = abs(u.z - c.z) < abs(d.z - c.z) ? c - u : d - c;
    float3 n = normalize(cross(dy, dx) + float3(0, 0, -1e-9));
    if (dot(n, c) > 0.0) n = -n;
    float open = 1.0;
    float px = min(radius * size.y / (2.0 * tan_y * c.z), 48.0);
    // Deterministic 2x2 Bayer phase (zero chaotic 1-pixel salt-and-pepper grain on car paint & foliage).
    float bayer = float(((p.x & 1) * 2 + (p.y & 1) * 3) & 3) * 0.25;
    if (strength > 0.0 && px >= 1.5 && c.z < 180.0) {
        float sum = 0.0;
        const int N = 8;
        float inv_r2 = rcp(radius * radius);
        [unroll]
        for (int i = 0; i < N; i++) {
            float a = (i + bayer) * (6.2831853 / N);
            float sa, ca;
            sincos(a, sa, ca);
            float2 o = float2(ca, sa) * (sqrt((i + 0.5) / N) * px);
            float3 sp = seen(p + int2(round(o)), size);
            // Ignore sky & distant background samples so thin palm leaves/branches never get dark halos.
            if (sp.z >= 180.0) continue;
            float3 v = sp - c;
            float vv = dot(v, v);
            float over = dot(v, n) - 0.012 * c.z - 0.025;
            float range_w = saturate(1.0 - vv * inv_r2);
            // Tight silhouette depth-jump rejection (prevents black speckles on car fenders, wheels & leaves).
            float depth_jump = abs(v.z) / max(0.055 * c.z, 0.14);
            range_w *= smoothstep(1.0, 0.0, depth_jump);
            sum += max(over, 0.0) * rsqrt(vv + 1e-6) * range_w;
        }
        float ao = saturate(1.0 - strength * 1.15 * sum / N);
        // Physical ambient floor so shadowed undersides (bridges/canopies) never collapse to solid black.
        open = lerp(0.55, 1.0, ao);
    }
    float3 found;
    if (constant > 0.0) {
        found = float3(1.0, 0.98, 0.94) * constant * open;
        float3 was = scrub3(unpack(light[p]));
        if (is_probe_garbage(was)) was = 0.0;
        float top = max(dot(found, LUMA) * most, 1e-6);
        float has = dot(was, LUMA);
        was *= min(1.0, top / max(has, 1e-6));
        light[p] = pack(max(was, found));
        return;
    }
    // Smooth depth-aware bilinear probe lookup (no random spatial dither noise on glossy car paint).
    float2 g = (float2(p) + 0.5) / size * float2(PX, PY) - 0.5;
    int2 g0 = int2(floor(g));
    float2 f = g - float2(g0);
    float4 sr = 0, sg = 0, sb = 0;
    float sum = 0;
    for (int k = 0; k < 4; k++) {
        int2 q = clamp(g0 + int2(k & 1, k >> 1), int2(0, 0), int2(PX, PY) - 1);
        float z = seen(int2((float2(q) + 0.5) * size / float2(PX, PY)), size).z;
        float2 b = float2(k & 1 ? f.x : 1 - f.x, k >> 1 ? f.y : 1 - f.y);
        float w = (b.x * b.y + 1e-3) / (0.02 + abs(z - c.z) / c.z);
        uint at0 = (q.y * PX + q.x) * 3;
        sr += w * points[at0];
        sg += w * points[at0 + 1];
        sb += w * points[at0 + 2];
        sum += w;
    }
    float3 all = float3(sr.w, sg.w, sb.w) / sum;
    // Shiraz 2.2 (SHIRAZ_AMBIENT_DETAIL): a little more of the light's direction (1.15 -> 1.3)
    // and a little less pull toward the whole screen's mean (0.22 -> 0.16), so walls, faces and
    // corners keep more of their own shape. detail = 0 is AURA's and Shiraz 2.1's exactly.
    float lean = lerp(1.15, 1.30, detail);
    found = all + lean * float3(dot(sr.xyz, n), dot(sg.xyz, n), dot(sb.xyz, n)) / sum;
    found = clamp(found, 0.25 * all, 2.2 * all);
    found = lerp(found, cells[CELLS].rgb, lerp(0.22, 0.16, detail)) * level * open;
    found = scrub3(found);
    // Shiraz 3.1 bounce light (`SHIRAZ_BOUNCE_LIGHT`, off unless set): light from the
    // surfaces seen within `bounce_radius` metres that face this point, each sample's
    // light weighted by the cosine at this point and by distance. Nearby walls and floors
    // tint each other. Bounded by a share of the estimate so a sunlit wall cannot flood a
    // dark room.
    // Shiraz 3.2: made strong enough to see. 3.1 capped the reach at 64 pixels (about 30 cm
    // at 3 m), dropped samples more than about 20 cm apart in depth (most of a corner's other
    // wall), and was then mostly lost in the `max` with the title's own light below. Now: up to
    // 160 pixels, the distance weight alone rejects far samples, twice the weight, and up to
    // `bounce` times the estimate (High 1.5: a corner can reach 2.5 times the room's light).
    // Still raised to with `max`, never added on top of the title's light, so a frame's
    // result fed back as the next frame's history cannot build up.
    float3 alone = found;
    // Shiraz 3.4: for the tally, why it added nothing (reached, samples taken, kept).
    uint b_reach = 0, b_taken = 0, b_kept = 0;
    // Shiraz 3.5: the point and its facing from the bounce light's own depth (`depth_b`). In the
    // 3.4 logs the ambient light's depth read 200 m or more at every pixel, so the bounce light
    // never reached a pixel; the ambient light keeps reading `depth` as it did.
    float3 bc = c, bn = n;
    if (bounce > 0.0) {
        bc = seen_b(p, size);
        float3 bl = seen_b(p + int2(-1, 0), size), br = seen_b(p + int2(1, 0), size);
        float3 bu = seen_b(p + int2(0, -1), size), bd = seen_b(p + int2(0, 1), size);
        float3 bdx = abs(bl.z - bc.z) < abs(br.z - bc.z) ? bc - bl : br - bc;
        float3 bdy = abs(bu.z - bc.z) < abs(bd.z - bc.z) ? bc - bu : bd - bc;
        bn = normalize(cross(bdy, bdx) + float3(0, 0, -1e-9));
        if (dot(bn, bc) > 0.0) bn = -bn;
    }
    if (bounce > 0.0 && bc.z < 180.0) {
        float bpx = min(bounce_radius * size.y / (2.0 * tan_y * bc.z), 160.0);
        if (bpx >= 2.0) {
            b_reach = 1;
            float3 got = 0;
            const int M = 8;
            float inv_b2 = rcp(bounce_radius * bounce_radius);
            [unroll]
            for (int i = 0; i < M; i++) {
                float a = (i + bayer + 0.5) * (6.2831853 / M);
                float sa, ca;
                sincos(a, sa, ca);
                int2 q = p + int2(round(float2(ca, sa) * (sqrt((i + 0.5) / M) * bpx)));
                float3 sp = seen_b(q, size);
                b_taken++;
                if (sp.z >= 180.0) continue;
                float3 v = sp - bc;
                float vv = dot(v, v);
                float cosr = dot(bn, v) * rsqrt(vv + 1e-6);
                if (cosr <= 0.05) continue;
                float w = saturate(1.0 - vv * inv_b2);
                if (w > 0.0) b_kept++;
                int2 nq = clamp(int2((float2(q) + 0.5) / size * float2(NX, NY)), int2(0, 0), int2(NX, NY) - 1);
                got += nearby[nq.y * NX + nq.x].rgb * (cosr * w);
            }
            float3 add = scrub3(got * (2.0 / M)) * (bounce * level * open);
            float most_add = bounce * max(dot(found, LUMA), 0.02);
            add *= min(1.0, most_add / max(dot(add, LUMA), 1e-6));
            found += add;
        }
    }
    // Soft shadow fill so shadowed architectural undersides (bridges, awnings, canopies) stay readable.
    float3 floor_light = float3(0.028, 0.030, 0.033) * open;
    found = max(found, floor_light);
    alone = max(alone, floor_light);
    float3 was = scrub3(unpack(light[p]));
    if (is_probe_garbage(was)) was = 0.0;
    float bound = fresh > 0.0 ? lerp(1.0, most, saturate(cells[CELLS].a / fresh)) : most;
    // Scene-adaptive HDR bound (no hardcoded low ceiling): keeps outdoor bright
    // daylight & metallic white car paint crisp while capping indoor rooms cleanly.
    // Shiraz 3.2: bound by the estimate without the bounce light (the same as
    // `found` with it off), so the bounce light does not let the title's own go higher.
    float top = max(dot(alone, LUMA) * bound, 1e-6);
    float has = dot(was, LUMA);
    was *= min(1.0, top / max(has, 1e-6));
    float3 result = max(was, found);
    light[p] = pack(result);
    if (bounce > 0.0 && ((p.x | p.y) & 15) == 0) {
        uint _t;
        tally.InterlockedAdd(0, 1, _t);
        if (dot(found - alone, LUMA) > 0.01 * dot(alone, LUMA)) tally.InterlockedAdd(4, 1, _t);
        if (dot(result, LUMA) > 1.05 * dot(max(was, alone), LUMA)) tally.InterlockedAdd(8, 1, _t);
        tally.InterlockedAdd(12, b_reach, _t);
        tally.InterlockedAdd(16, b_taken, _t);
        tally.InterlockedAdd(20, b_kept, _t);
        tally.InterlockedAdd(24, uint(min(bc.z, 200.0) * 10.0), _t);
        // Shiraz 3.5: the raw depth, the ambient light's then the bounce light's.
        float raw = depth.Load(int3(clamp(int2(p), int2(0, 0), int2(size) - 1), 0));
        if (raw == 0.0) tally.InterlockedAdd(28, 1, _t);
        tally.InterlockedMax(32, asuint(max(raw, 0.0)), _t);
        float raw_b = depth_b.Load(int3(clamp(int2(p), int2(0, 0), int2(size) - 1), 0));
        if (raw_b == 0.0) tally.InterlockedAdd(36, 1, _t);
        tally.InterlockedMax(40, asuint(max(raw_b, 0.0)), _t);
    }
}
#endif
