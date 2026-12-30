struct Quad
{
    float4 area;
    float4 colour;
    float4 across_and_down;
    float2 origin;
    float corner;
};

struct Look
{
    float4 rows[3];
    float2 size;
    uint curve;
    float parameter;
};

static const uint SRGB = 0;
static const uint GAMMA = 1;
static const uint PQ = 2;

static const float PQ_PEAK_NITS = 10000.0;
static const float PQ_M1 = 2610.0 / 16384.0;
static const float PQ_M2 = 2523.0 / 4096.0 * 128.0;
static const float PQ_C1 = 3424.0 / 4096.0;
static const float PQ_C2 = 2413.0 / 4096.0 * 32.0;
static const float PQ_C3 = 2392.0 / 4096.0 * 32.0;

[[vk::push_constant]]
ConstantBuffer<Look> look;

[[vk::binding(0, 0)]]
StructuredBuffer<Quad> quads;
[[vk::binding(1, 0)]]
Texture2D<float4> light;
[[vk::binding(0, 1)]]
Sampler2D picture;

struct Corner
{
    float4 position : SV_Position;
    float2 pixel : PIXEL;
    nointerpolation uint quad : QUAD;
};

float distance_to_box(float2 from_center, float2 half_size, float radius)
{
    float2 outside = abs(from_center) - half_size + radius;

    return length(max(outside, 0.0)) + min(max(outside.x, outside.y), 0.0) - radius;
}

float3 working_light(float3 shown)
{
    float3 low = shown / 12.92;
    float3 high = pow((shown + 0.055) / 1.055, 2.4);
    float3 light = select(shown <= 0.04045, low, high);

    return float3(
        dot(float3(0.6274039, 0.3292830, 0.0433131), light),
        dot(float3(0.0690973, 0.9195404, 0.0113623), light),
        dot(float3(0.0163914, 0.0880133, 0.8955953), light));
}

float encoded(float linear_light)
{
    if (look.curve == PQ)
    {
        float powered = pow(saturate(linear_light * look.parameter / PQ_PEAK_NITS), PQ_M1);

        return pow((PQ_C1 + PQ_C2 * powered) / (1.0 + PQ_C3 * powered), PQ_M2);
    }

    float shown = saturate(linear_light);

    if (look.curve == GAMMA)
        return pow(shown, 1.0 / look.parameter);

    return shown <= 0.0031308 ? shown * 12.92 : 1.055 * pow(shown, 1.0 / 2.4) - 0.055;
}

[shader("vertex")]
Corner quad_corner(uint vertex : SV_VulkanVertexID, uint instance : SV_VulkanInstanceID)
{
    static const float2 CORNERS[6] = {
        float2(0, 0), float2(1, 0), float2(0, 1), float2(0, 1), float2(1, 0), float2(1, 1)
    };

    Quad quad = quads[instance];
    Corner corner;

    corner.pixel = quad.area.xy + quad.area.zw * CORNERS[vertex];
    corner.position = float4(corner.pixel / look.size * 2.0 - 1.0, 0.0, 1.0);
    corner.quad = instance;

    return corner;
}

[shader("fragment")]
float4 quad_pixel(Corner corner) : SV_Target
{
    Quad quad = quads[corner.quad];
    float2 half_size = quad.area.zw / 2.0;
    float2 from_center = corner.pixel - quad.area.xy - half_size;
    float shown = quad.colour.a;

    if (quad.corner > 0.0)
        shown *= saturate(0.5 - distance_to_box(from_center, half_size, quad.corner));

    return float4(quad.colour.rgb * shown, shown);
}

[shader("fragment")]
float4 picture_pixel(Corner corner) : SV_Target
{
    Quad quad = quads[corner.quad];
    float2 across = quad.across_and_down.xy;
    float2 down = quad.across_and_down.zw;
    float2 texels;

    picture.GetDimensions(texels.x, texels.y);

    float2 half_a_texel = min(0.5 / float2(length(across * texels), length(down * texels)), 0.5);
    float2 place = clamp((corner.pixel - quad.area.xy) / quad.area.zw, half_a_texel, 1.0 - half_a_texel);
    float4 found = picture.SampleLevel(quad.origin + place.x * across + place.y * down, 0.0);

    if (found.a <= 0.0)
        return float4(0.0);

    return float4(working_light(saturate(found.rgb / found.a)) * found.a, found.a);
}

[shader("vertex")]
float4 screen_corner(uint vertex : SV_VulkanVertexID) : SV_Position
{
    return float4(float2(vertex & 1, vertex >> 1) * 4.0 - 1.0, 0.0, 1.0);
}

[shader("fragment")]
float4 screen_pixel(float4 position : SV_Position) : SV_Target
{
    float3 working = light.Load(int3(int2(position.xy), 0)).rgb;
    float3 display = float3(
        dot(look.rows[0].rgb, working), dot(look.rows[1].rgb, working), dot(look.rows[2].rgb, working));

    return float4(encoded(display.r), encoded(display.g), encoded(display.b), 1.0);
}
