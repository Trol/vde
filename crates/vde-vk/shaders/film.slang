struct Part
{
    float2 origin;
    float2 step;
    int2 corner;
    int2 shown;
    int2 size;
};

[[vk::push_constant]] Part part;

[[vk::binding(0)]] Sampler2D seen;
[[vk::binding(1)]] [format("r8")] RWTexture2D<float> luma;
[[vk::binding(2)]] [format("rg8")] RWTexture2D<float2> chroma;

static const float3 LIGHTNESS = float3(0.2126, 0.7152, 0.0722);
static const float BLUE_SPAN = 1.8556;
static const float RED_SPAN = 1.5748;

float3 picture_at(int2 pixel)
{
    int2 within = clamp(pixel, int2(0), part.size - 1) - part.corner;

    if (any(within < 0) || any(within >= part.shown))
        return float3(0.0);

    return seen.SampleLevel(part.origin + (float2(within) + 0.5) * part.step, 0.0).rgb;
}

[shader("compute")]
[numthreads(8, 8, 1)]
void parted(uint3 at : SV_DispatchThreadID)
{
    int2 corner = int2(at.xy) * 2;
    float3 whole = float3(0.0);

    for (int down = 0; down < 2; down += 1)
    {
        for (int across = -1; across < 2; across += 1)
        {
            int2 pixel = corner + int2(across, down);
            float3 colour = picture_at(pixel);

            whole += colour * (across == 0 ? 0.25 : 0.125);

            if (across >= 0)
                luma[pixel] = (16.0 + 219.0 * dot(colour, LIGHTNESS)) / 255.0;
        }
    }

    float light = dot(whole, LIGHTNESS);
    float2 apart = float2((whole.b - light) / BLUE_SPAN, (whole.r - light) / RED_SPAN);

    chroma[at.xy] = (128.0 + 224.0 * apart) / 255.0;
}
