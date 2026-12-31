struct Part
{
    float2 origin;
    float2 step;
    int2 corner;
    int2 shown;
    int2 size;
};

interface Written
{
    static float3 lightness();
    static float blue_span();
    static float red_span();
    static void put_light(int2 pixel, float light);
    static void put_colour(uint2 pixel, float2 apart);
};

[[vk::push_constant]] Part part;

[[vk::binding(0)]] Sampler2D seen;
[[vk::binding(1)]] [format("r8")] RWTexture2D<float> luma;
[[vk::binding(2)]] [format("rg8")] RWTexture2D<float2> chroma;
[[vk::binding(3)]] [format("r16")] RWTexture2D<float> deep_luma;
[[vk::binding(4)]] [format("rg16")] RWTexture2D<float2> deep_chroma;

struct Bt709InEight : Written
{
    static float3 lightness() { return float3(0.2126, 0.7152, 0.0722); }
    static float blue_span() { return 1.8556; }
    static float red_span() { return 1.5748; }

    static void put_light(int2 pixel, float light)
    {
        luma[pixel] = (16.0 + 219.0 * light) / 255.0;
    }

    static void put_colour(uint2 pixel, float2 apart)
    {
        chroma[pixel] = (128.0 + 224.0 * apart) / 255.0;
    }
};

struct Bt2020InTen : Written
{
    static const float STEP = 64.0 / 65535.0;

    static float3 lightness() { return float3(0.2627, 0.6780, 0.0593); }
    static float blue_span() { return 1.8814; }
    static float red_span() { return 1.4746; }

    static void put_light(int2 pixel, float light)
    {
        deep_luma[pixel] = round(64.0 + 876.0 * light) * STEP;
    }

    static void put_colour(uint2 pixel, float2 apart)
    {
        deep_chroma[pixel] = round(512.0 + 896.0 * apart) * STEP;
    }
};

float3 picture_at(int2 pixel)
{
    int2 within = clamp(pixel, int2(0), part.size - 1) - part.corner;

    if (any(within < 0) || any(within >= part.shown))
        return float3(0.0);

    return seen.SampleLevel(part.origin + (float2(within) + 0.5) * part.step, 0.0).rgb;
}

void part_as<W : Written>(uint2 at)
{
    int2 corner = int2(at) * 2;
    float3 whole = float3(0.0);

    for (int down = 0; down < 2; down += 1)
    {
        for (int across = -1; across < 2; across += 1)
        {
            int2 pixel = corner + int2(across, down);
            float3 colour = picture_at(pixel);

            whole += colour * (across == 0 ? 0.25 : 0.125);

            if (across >= 0)
                W::put_light(pixel, dot(colour, W::lightness()));
        }
    }

    float light = dot(whole, W::lightness());

    float2 apart = float2((whole.b - light) / W::blue_span(), (whole.r - light) / W::red_span());

    W::put_colour(at, apart);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void parted(uint3 at : SV_DispatchThreadID)
{
    part_as<Bt709InEight>(at.xy);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void parted_deep(uint3 at : SV_DispatchThreadID)
{
    part_as<Bt2020InTen>(at.xy);
}
