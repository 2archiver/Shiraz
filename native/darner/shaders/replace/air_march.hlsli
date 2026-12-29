#ifndef AIR_MARCH_HLSLI
#define AIR_MARCH_HLSLI

// What the passes that march through air, haze and clouds share (CS_Gather_Classified_0, 2 and 18), for a program that has `product`, `product3`
// and `LARP_PRECISE`. The cascades are from LarpCity v1.4-rc.4 (794fb715, GPL-3.0-or-later); the rest is Shiraz's.

// Shiraz: the title's five constant buffers this program reads, at root registers (`.cbvs`), as in the game's own program after its translation.
// Opened through the heap they are plain memory: about a hundred reads in a step of the march, and two hundred more on the way to the sun.
cbuffer FrameRows  : register(b128, space1) { uint4 frameRows[214]; };
cbuffer ShadowRows : register(b129, space1) { uint4 shadowRows[36]; };
cbuffer SkyRows    : register(b130, space1) { uint4 skyRows[15]; };
cbuffer OriginRows : register(b131, space1) { uint4 originRows[30]; };
cbuffer ScreenRows : register(b132, space1) { uint4 screenRows[1]; };

// (By the byte. More than one word is asked for at the beginning of a row alone.)
#define ROWS_AT(name)                                                             \
    uint  name##At1(uint at) { return name##Rows[at >> 4][(at >> 2) & 3]; }       \
    uint2 name##At2(uint at) { return name##Rows[at >> 4].xy; }                   \
    uint3 name##At3(uint at) { return name##Rows[at >> 4].xyz; }                  \
    uint4 name##At4(uint at) { return name##Rows[at >> 4]; }
ROWS_AT(frame)
ROWS_AT(shadow)
ROWS_AT(sky)
ROWS_AT(origin)
ROWS_AT(screen)

// Shiraz: the same product in one operation, where it is known that no factor is an infinity or no number at all. (Added to nought, a nought
// has the sign the product above gives it.)
LARP_PRECISE float plain(float a, float b) { return mad(a, b, 0.0f); }
LARP_PRECISE float3 plain3(float3 a, float3 b) { return mad(a, b, 0.0f); }
// And by a number of the program's own, which is neither that nor nought: then the other factor may be anything.
LARP_PRECISE float scaled(float k, float b) { return mad(k, b, 0.0f); }
LARP_PRECISE float3 scaled3(float k, float3 b) { return mad(k, b, 0.0f); }

struct Cascades
{
    float limit;
    bool useDepth, useFirst;
};

struct Projection
{
    uint level;
    float3 coord;
    float row;
    float extent;
};

LARP_PRECISE float extent(float3 p, bool useDepth)
{
    LARP_PRECISE float r = max(abs(p.x), abs(p.y));
    if (useDepth)
        r = max(scaled(5.0000005f, max(0, abs(p.z - 0.5f) - 0.4f)), r);
    return r;
}

// Pick the first cascade inside the margin, falling back to the fourth.
// The unscaled row is needed when interpolating taps in one cascade.
Projection project(Cascades c, float3 pointInLight)
{
    Projection p;
    // Load only the candidate being tested. The last level also covers unordered comparisons.
    [loop] for (uint i = c.useFirst ? 0u : 1u; i < 4; ++i)
    {
        LARP_PRECISE float3 scale = asfloat(shadowAt3(144 + 16 * i));
        LARP_PRECISE float3 offset = asfloat(shadowAt3(208 + 16 * i));
        LARP_PRECISE float3 q = mad(scale, pointInLight, offset);
        LARP_PRECISE float r = extent(q, c.useDepth);
        p.level = i;
        p.extent = r;
        p.coord = q;
        if ((i == 3) | (c.limit > r))
            break;
    }
    LARP_PRECISE float row = (0.5f + float(p.level)) + p.coord.y;
    p.row = row;
    p.coord.xy = float2(0.5f + p.coord.x, scaled(0.25f, row));
    return p;
}

bool inside(Projection p)
{
    return !((p.coord.z < 0) | (p.coord.z > 1)) & (abs(p.extent) <= 0.5f);
}

LARP_PRECISE float3 lightSpace(float3 q)
{
    LARP_PRECISE float3 x = asfloat(shadowAt3(0));
    LARP_PRECISE float3 y = asfloat(shadowAt3(16));
    LARP_PRECISE float3 z = asfloat(shadowAt3(32));
    return mad(z, q.z, mad(y, q.y, product3(x, q.x)));
}

// The map of local haze at a place. Shiraz: looked up only where its fade by height and by distance leaves something of it; the product is
// nought there whatever the map says.
LARP_PRECISE float3 localHaze(Texture2D<float4> map, SamplerState smp, float3 place, float3 fromEye, float mipBias)
{
    uint4 range = frameAt4(2240);
    uint4 vertical = frameAt4(2192);
    LARP_PRECISE float away = sqrt(mad(fromEye.z, fromEye.z, mad(fromEye.x, fromEye.x, fromEye.y * fromEye.y)));
    LARP_PRECISE float verticalFade = saturate(1 - mad(asfloat(vertical.z), place.z, asfloat(vertical.y)));
    LARP_PRECISE float fade = mad(asfloat(range.w) - asfloat(range.z), saturate(mad(away, asfloat(range.x), asfloat(range.y))), asfloat(range.z));
    LARP_PRECISE float scale = exp2(product(asfloat(vertical.w), log2(verticalFade)));
    [branch] if ((scale == 0) | (fade == 0)) return 0;

    uint4 gain = frameAt4(2176);
    uint4 rows = frameAt4(2224);
    uint4 radial = frameAt4(2256);
    uint4 bias = frameAt4(2880);
    LARP_PRECISE float lodDepth = product(place.z, 1 / asfloat(frameAt1(2216)));
    LARP_PRECISE float2 at = mad(asfloat(rows.zw), place.xy, asfloat(rows.xy));
    LARP_PRECISE float mip = max(0, mipBias + (1 + log2(lodDepth)));
    LARP_PRECISE float3 there = map.SampleLevel(smp, at, mip).xyz;
    LARP_PRECISE float3 haze = product3(scale, mad(asfloat(gain.xyz), there, asfloat(bias.yzw)));
    LARP_PRECISE float radialFade = 1;
    if (asfloat(radial.z) != -1)
    {
        LARP_PRECISE float2 d = place.xy - asfloat(radial.xy);
        LARP_PRECISE float outside = mad(asfloat(radial.z), sqrt(mad(d.x, d.x, d.y * d.y)), -asfloat(radial.w));
        LARP_PRECISE float t = saturate(product(outside, 1 / (1 - asfloat(radial.w))));
        radialFade = mad(t * t, -2 * t + 3, 0.0001f);
    }
    return product3(product3(haze, fade), radialFade);
}

#endif
