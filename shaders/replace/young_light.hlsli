// The bounced light of ground that has just come into view, for the program that gathers that light over the
// frames (34fb51b8a0312e82).
//
// Each frame the title takes one noisy sample a pixel and averages up to 15 frames of them. Ground a moving car
// uncovers has no older frames: it shows this frame's sample as it is, coarse dark grain behind every car on a
// road in the shade. The title has no filter for that, and an upscaler keeps the grain as detail.
//
// Not the title's: while a pixel's light is of YOUNG_FRAMES frames or fewer, this frame's sample is replaced by the mean
// of the samples round it that lie on the same surface, before it is blended and stored. Which old light fits, how long it
// counts and what is stored beside the light stay the title's. At 10 to 15 frames a second it shows longest: the title's
// own average then takes up to a second and a half.
//
// From LarpCity (gamingwithhomie, f72da684e and 56f63a372, GPL-3.0-or-later), which ported `light_round` of Darner
// (trustno1-coder and VictorGabb, GPL-3.0-or-later). The cause was found by pixzl and, on their own, by VictorGabb.
// Shiraz's: 9 places at the most where those read 25, for a GTX 1650's sake (32 reads for each new pixel and not 96), and
// no build without it.
#ifndef YOUNG_LIGHT_INCLUDED
#define YOUNG_LIGHT_INCLUDED

static const int YOUNG_FRAMES = 3;
/// The kind of surface leaves are (`young_kind`): thin, moving and facing every way, so no plane to go by.
static const uint YOUNG_LEAVES = 3u;
/// With fewer samples than this, one that stands out may be all there is of a small surface.
static const uint YOUNG_LIMIT_FROM = 4u;

/// The pixel whose light is evened out.
struct YoungPoint
{
    int2 pixel;
    int2 last;       // the last pixel of the picture
    uint kind;
    float3 normal;
    float depth;     // along the view
    float3 ray;      // times the depth: the place, from the camera
    float3 right;    // what the ray is more by one pixel to the right
    float3 down;     // and one pixel down
    float2 toDepth;  // the camera's two numbers that make a depth of the depth buffer's value
    float exposure;
};

/// Whether light of `frames` frames on a surface of this kind is evened out.
bool young(int frames, uint kind) { return frames <= YOUNG_FRAMES && kind != YOUNG_LEAVES; }

/// The kind of surface a pixel's flags name, as the title tells them apart for the light's history.
uint young_kind(uint flags)
{
    const uint low = flags & 7u;
    if ((low & 3u) == 1u) return 1u;
    if (low == 2u) return 2u;
    return (low == 3u || (flags & 64u) != 0u) ? YOUNG_LEAVES : 0u;
}

/// The direction in the G-buffer: two numbers of 12 bits in three bytes.
float3 young_normal(float3 stored)
{
    const uint3 bytes = uint3(255.0f * stored);
    const uint word = bytes.x | (bytes.y << 8u) | (bytes.z << 16u);
    const float2 e = float2(uint2(word & 4095u, (word >> 12u) & 4095u)) * asfloat(0x3a000801u) - 1.0f;
    const float z = 1.0f - abs(e.x) - abs(e.y);
    const float t = saturate(-z);
    return normalize(float3(e.x + (e.x >= 0.0f ? -t : t), e.y + (e.y >= 0.0f ? -t : t), z));
}

/// Light as the title mixes it: what is brighter than one counts for less.
float3 young_pressed(float3 c) { return select(c > 1.0f, sqrt(c), c); }
float3 young_released(float3 c) { return select(c > 1.0f, c * c, c); }

/// Neither an infinity nor a NaN in it (by the bits, which no fast arithmetic folds away).
bool young_sound(float3 c) { return all((asuint(c) & 0x7f800000u) != 0x7f800000u); }

/// This frame's light of the point `p`, `own`, evened out with that of the pixels round it on the same surface.
/// `frames`: of how many frames the point's light is with this one. 9 places up to three pixels away in the first two frames,
/// then up to two away. The last two frames are evened out less and less.
float3 young_light(Texture2D<float4> depths, Texture2D<float4> normals, Texture2D<float4> kinds,
                   Texture2D<float4> lights, YoungPoint p, float3 own, int frames)
{
    const int reach = 1;
    const int apart = frames > 2 ? 2 : 3;
    // Two hundredths of the depth out of the plane is too far.
    const float strict = 50.0f / max(9.99999975e-06f, p.depth);
    const float3 place = p.depth * p.ray;

    float4 sum = 0.0f;
    float3 brightest = 0.0f;
    float most = -1.0f;
    float next = -1.0f;
    uint taken = 0u;
    for (int y = -reach; y <= reach; ++y)
    {
        for (int x = -reach; x <= reach; ++x)
        {
            // A regular stride reads the same phase of two-pixel checks or three-pixel stripes at every place, so the four corners lie
            // further in. Three apart: by one both ways, all eight on a ring, half of them on each colour of checks. Two apart: by one
            // along one axis, opposite ones in pairs.
            const int2 inset = apart == 3 ? (x * y != 0 ? int2(x, y) : int2(0, 0)) : int2(x * y > 0 ? x : 0, x * y < 0 ? y : 0);
            const int2 off = apart * int2(x, y) - inset;
            float3 light = own;
            float weight = 1.0f;
            if (any(off != 0))
            {
                const int2 at = p.pixel + off;
                if (any(at < 0) || any(at > p.last)) continue;
                const float stored = depths.Load(int3(at, 0)).x;
                // (0 is the sky.)
                if (stored == 0.0f || young_kind(asuint(kinds.Load(int3(at, 0)).y)) != p.kind) continue;
                const float depth = p.toDepth.x / ((p.toDepth.y + 1.0f) - stored);
                const float3 there = depth * (p.ray + float(off.x) * p.right + float(off.y) * p.down);
                const float alike = dot(p.normal, young_normal(normals.Load(int3(at, 0)).xyz));
                // Sixty degrees off is too far as well. (A saturated NaN is 0: a place that is no number counts
                // for nothing.)
                weight = saturate(1.0f - strict * abs(dot(p.normal, there - place))) * saturate(4.0f * alike - 2.0f);
                if (!(weight > 0.0f)) continue;
                light = lights.Load(int3(at, 0)).xyz * p.exposure;
            }
            if (!young_sound(light)) continue;
            light = young_pressed(max(light, 0.0f));
            const float bright = max(light.x, max(light.y, light.z));
            if (bright > most)
            {
                next = most;
                most = bright;
                brightest = weight * light;
            }
            else
            {
                next = max(next, bright);
            }
            sum += float4(weight * light, weight);
            ++taken;
        }
    }
    if (taken == 0u) return own;
    // One sample far above all others would leave a bright spot wherever it is taken: it counts as the second.
    if (taken >= YOUNG_LIMIT_FROM && most > next) sum.xyz -= brightest * (1.0f - next / most);
    const float3 mean = sum.xyz / sum.w;
    if (!young_sound(own)) return young_released(mean);
    const float share = saturate(float(YOUNG_FRAMES + 1 - frames) / 3.0f);
    return young_released(lerp(young_pressed(max(own, 0.0f)), mean, share));
}

#endif
