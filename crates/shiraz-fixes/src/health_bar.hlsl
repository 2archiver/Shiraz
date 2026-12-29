// Shiraz 3.9: the health bar's rows of the game's interface, drawn clear of the F9 panel (`health_bar.rs`), in both renderers.
//
// The game draws its whole interface into a picture of its own, which each renderer lays over the finished frame. Only there anything is moved: of that
// picture a row of the health bar, and only where the row's own round icon is seen in its place. All the rest is sampled from where the game put it, so
// nothing else can move: no page's title, no clock, no sign of the radar. (Until 3.8 the Default renderer moved the game's draws, and guessed which of
// them were the bar's.)
//
// Places are in 2160ths of the interface's height, measured on a picture of play at 1920x1080: the icon's circle is 22 pixels wide around (45, 36), and
// the bar beside it goes from 62 to 202. A row for armour or stamina is 30 pixels further down.
static const float2 HB_ICON = float2(90.0, 72.0);
static const float HB_ROW = 60.0, HB_HALF = 28.0, HB_LEFT = 56.0, HB_RIGHT = 416.0, HB_LONGEST = 640.0;
static const uint HB_ROWS = 3;

float4 hb_at(Texture2D<float4> laid, SamplerState stretch, float2 place, float2 unit) {
    return laid.SampleLevel(stretch, place * unit, 0.0);
}

// The round icon of a row: one flat colour all the way round, and nothing just outside of it. (Not looked at to its right, where the bar begins.)
bool hb_icon(Texture2D<float4> laid, SamplerState stretch, float2 unit, float2 middle) {
    float4 flat_ = hb_at(laid, stretch, middle + float2(0.0, -19.0), unit);
    if (flat_.a < 0.04)
        return false;
    bool there = true;
    [unroll] for (uint i = 0; i < 12; i++) {
        float angle = 6.2831853 * i / 12.0, s, c;
        sincos(angle, s, c);
        float2 way = float2(c, s);
        there = there && all(abs(hb_at(laid, stretch, middle + 19.0 * way, unit) - flat_) < 0.03);
        there = there && (i <= 1 || i == 11 || hb_at(laid, stretch, middle + 31.0 * way, unit).a < 0.25 * flat_.a);
    }
    return there;
}

// Which rows are there, a bit for each, and four bits higher whether its bar goes on past its usual end. No row without the heart's.
uint hb_rows(Texture2D<float4> laid, SamplerState stretch) {
    float width, height;
    laid.GetDimensions(width, height);
    float2 unit = float2(height / max(width, 1.0), 1.0) / 2160.0;
    uint rows = 0;
    [unroll] for (uint row = 0; row < HB_ROWS; row++) {
        float2 middle = HB_ICON + float2(0.0, HB_ROW * row);
        if ((row == 0 || rows != 0) && hb_icon(laid, stretch, unit, middle)) {
            rows |= 1u << row;
            bool on = true;
            [unroll] for (uint i = 0; i < 4; i++)
                on = on && hb_at(laid, stretch, float2(HB_RIGHT - 18.0 + 8.0 * i, middle.y), unit).a > 0.04;
            rows |= on ? 16u << row : 0;
        }
    }
    return rows;
}

bool hb_in(float2 place, uint rows) {
    float row = floor((place.y - HB_ICON.y) / HB_ROW + 0.5);
    if (row < 0.0 || row >= HB_ROWS || abs(place.y - HB_ICON.y - HB_ROW * row) >= HB_HALF || (rows >> uint(max(row, 0.0)) & 1) == 0)
        return false;
    return place.x >= HB_LEFT && place.x < ((rows >> uint(row) & 16) != 0 ? HB_LONGEST : HB_RIGHT);
}

// The interface at `uv`, with the health bar's rows further right and down by `moved` (in shares of the interface's height).
float4 hb_sample(Texture2D<float4> laid, SamplerState stretch, float2 uv, uint rows, float2 moved) {
    float4 c = laid.SampleLevel(stretch, uv, 0.0);
    if (rows == 0)
        return c;
    float width, height;
    laid.GetDimensions(width, height);
    float2 unit = float2(height / max(width, 1.0), 1.0) / 2160.0;
    float2 place = uv / unit, from = place - 2160.0 * moved;
    if (hb_in(place, rows))
        c = 0.0;
    if (hb_in(from, rows)) {
        float4 bar = laid.SampleLevel(stretch, from * unit, 0.0);
        c = bar + c * (1.0 - bar.a);
    }
    return c;
}
