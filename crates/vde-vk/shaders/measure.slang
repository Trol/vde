#include "pq.slang"

struct Asked
{
    float4 into_rgb[3];
    float4 into_light[3];
    float2 origin;
    float2 across;
    float2 down;
    uint2 looks;
};

static const uint STEPS = 512;

static const uint OPTICAL = 1;
static const uint STRAIGHT = 2;
static const uint IN_YUV = 3;
static const uint IN_LINEAR_LIGHT = 4;

[[vk::push_constant]]
ConstantBuffer<Asked> asked;

[[vk::binding(0, 0)]]
RWStructuredBuffer<uint> counts;
[[vk::binding(0, 1)]]
Sampler2D picture;
[[vk::binding(1, 1)]]
Sampler2D plane_of_colour;

float2 colour_at(float2 at)
{
    static const float HARDLY = 1.0 / 64.0;

    float2 opposite = asked.origin + asked.across + asked.down;
    float2 texels;

    plane_of_colour.GetDimensions(texels.x, texels.y);

    float2 first = floor(min(asked.origin, opposite) * texels + HARDLY) + 0.5;
    float2 last = max(ceil(max(asked.origin, opposite) * texels - HARDLY) - 0.5, first);
    float2 moved = float2(asked.into_light[1].w, asked.into_light[2].w);

    return plane_of_colour.SampleLevel(clamp(at * texels + moved, first, last) / texels, 0.0).rg;
}

float brightest_at(float2 at)
{
    uint asked_as = uint(asked.into_light[0].w);
    uint kind = asked_as % IN_LINEAR_LIGHT;
    float4 texel = picture.SampleLevel(at, 0.0);
    float alpha = kind == IN_YUV ? 1.0 : texel.a;

    if (alpha <= 0.0)
        return 0.0;

    float3 lifted = float3(asked.into_rgb[0].w, asked.into_rgb[1].w, asked.into_rgb[2].w);
    float3 sample = (kind == IN_YUV ? float3(texel.r, colour_at(at)) : texel.rgb) - lifted;
    float3 signal = float3(
        dot(asked.into_rgb[0].xyz, sample),
        dot(asked.into_rgb[1].xyz, sample),
        dot(asked.into_rgb[2].xyz, sample));
    bool is_multiplied_before = kind != OPTICAL && kind != STRAIGHT;
    float3 unmultiplied = is_multiplied_before ? signal / alpha : signal;
    float3 decoded = asked_as < IN_LINEAR_LIGHT ? pq_decoded(unmultiplied) : unmultiplied;
    float3 light = decoded / (kind == OPTICAL ? alpha : 1.0);

    return max(
        dot(asked.into_light[0].xyz, light),
        max(dot(asked.into_light[1].xyz, light), dot(asked.into_light[2].xyz, light)));
}

[shader("compute")]
[numthreads(8, 8, 1)]
void measured(uint3 look : SV_DispatchThreadID)
{
    if (any(look.xy >= asked.looks))
        return;

    float2 place = (float2(look.xy) + 0.5) / float2(asked.looks);
    float2 texels;

    picture.GetDimensions(texels.x, texels.y);

    float2 seen = asked.origin + place.x * asked.across + place.y * asked.down;
    float2 at = (clamp(floor(seen * texels), 0.0, texels - 1.0) + 0.5) / texels;
    float signal = pq_encoded(brightest_at(at) * NITS_OF_A_WHITE / PQ_PEAK_NITS);

    InterlockedAdd(counts[min(uint(signal * float(STEPS)), STEPS - 1)], 1);
}
