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
    float4 window;
    float window_corner;
    uint is_see_through;
};

static const float3 BRIGHTNESS = float3(0.2627, 0.6780, 0.0593);

static const uint FLAT = 0;
static const uint EDGE = 1;
static const uint SHADE = 2;
static const uint LIGHT = 3;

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

float within_box(float2 pixel, float2 at, float2 size, float corner)
{
    if (corner <= 0.0)
        return 1.0;

    return saturate(0.5 - distance_to_box(pixel - at - size / 2.0, size / 2.0, corner));
}

float within_the_window(float2 pixel)
{
    return within_box(pixel, look.window.xy, look.window.zw, look.window_corner);
}

float as_seen(float light)
{
    return light <= 0.0031308 ? light * 12.92 : 1.055 * pow(light, 1.0 / 2.4) - 0.055;
}

float as_light(float seen)
{
    return seen <= 0.04045 ? seen / 12.92 : pow((seen + 0.055) / 1.055, 2.4);
}

float evened(float covered, float letter, float behind)
{
    if (abs(letter - behind) < 0.001)
        return covered;

    float mixed = as_light(lerp(as_seen(behind), as_seen(letter), covered));

    return saturate((mixed - behind) / (letter - behind));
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
    float2 within = corner.pixel - quad.area.xy;
    float2 from_center = within - half_size;
    float in_window = within_the_window(corner.pixel);
    float4 made = quad.across_and_down;
    uint kind = uint(quad.origin.x);
    float shown = quad.colour.a;

    if (kind == EDGE)
    {
        float edge = distance_to_box(from_center, half_size, quad.corner);

        shown *= saturate(0.5 - edge) * saturate(0.5 + edge + made.x);
    }
    else if (kind == SHADE)
    {
        float reach = made.x;
        float outside = distance_to_box(from_center, half_size - reach, made.y);
        float near = saturate(1.0 - outside / reach);

        shown *= near * near * near;
        in_window = made.z > 0.0 ? 1.0 - in_window : in_window;
    }
    else if (quad.corner > 0.0)
    {
        shown *= saturate(0.5 - distance_to_box(from_center, half_size, quad.corner));
    }

    if (kind == LIGHT)
    {
        float away = made.y > 0.0 ? (within.x - made.x) / made.y : 0.0;
        bool is_in_a_gap = made.w > 0.0 && fmod(floor(within.x), made.w) >= made.z;

        shown *= is_in_a_gap ? 0.0 : exp(-away * away);
    }

    shown *= in_window;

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

    float shown = found.a * quad.colour.a * within_the_window(corner.pixel);

    return float4(working_light(saturate(found.rgb / found.a)) * shown, shown);
}

[shader("fragment")]
float4 letter_pixel(Corner corner) : SV_Target
{
    Quad quad = quads[corner.quad];
    float2 place = (corner.pixel - quad.area.xy) / quad.area.zw;
    float2 across = quad.across_and_down.xy;
    float2 down = quad.across_and_down.zw;
    float covered = picture.SampleLevel(quad.origin + place.x * across + place.y * down, 0.0).a;
    float shown = evened(covered, dot(quad.colour.rgb, BRIGHTNESS), quad.corner);

    shown *= quad.colour.a * within_the_window(corner.pixel);

    return float4(quad.colour.rgb * shown, shown);
}

[shader("vertex")]
float4 screen_corner(uint vertex : SV_VulkanVertexID) : SV_Position
{
    return float4(float2(vertex & 1, vertex >> 1) * 4.0 - 1.0, 0.0, 1.0);
}

[shader("fragment")]
float4 screen_pixel(float4 position : SV_Position) : SV_Target
{
    float4 found = light.Load(int3(int2(position.xy), 0));
    float alpha = look.is_see_through != 0 ? found.a : 1.0;

    if (alpha <= 0.0)
        return float4(0.0);

    float3 working = found.rgb / alpha;
    float3 display = float3(
        dot(look.rows[0].rgb, working), dot(look.rows[1].rgb, working), dot(look.rows[2].rgb, working));

    return float4(float3(encoded(display.r), encoded(display.g), encoded(display.b)) * alpha, alpha);
}
