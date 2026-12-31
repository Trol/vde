static const float PQ_PEAK_NITS = 10000.0;
static const float NITS_OF_A_WHITE = 203.0;
static const float PQ_M1 = 2610.0 / 16384.0;
static const float PQ_M2 = 2523.0 / 4096.0 * 128.0;
static const float PQ_C1 = 3424.0 / 4096.0;
static const float PQ_C2 = 2413.0 / 4096.0 * 32.0;
static const float PQ_C3 = 2392.0 / 4096.0 * 32.0;

float pq_encoded(float fraction)
{
    float powered = pow(saturate(fraction), PQ_M1);

    return pow((PQ_C1 + PQ_C2 * powered) / (1.0 + PQ_C3 * powered), PQ_M2);
}

float3 pq_decoded(float3 signal)
{
    float3 rooted = pow(saturate(signal), 1.0 / PQ_M2);

    return pow(max(rooted - PQ_C1, 0.0) / (PQ_C2 - PQ_C3 * rooted), 1.0 / PQ_M1);
}
