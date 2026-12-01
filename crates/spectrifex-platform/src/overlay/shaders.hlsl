// One instance is one rectangle of the window. What it shows depends on its
// kind: a plain or rounded shape, a gradient, a glow, a line of text from the
// atlas, or a piece of the overlay's own texture. Drawn as a strip of four
// corners, with no vertex buffer for them. Everything is written premultiplied.

cbuffer Frame : register(b0) {
    float2 target_size; // in pixels
    float2 unused;
};

Texture2D<float> atlas : register(t0);
Texture2D<float4> overlay : register(t1);

struct Instance {
    float4 area : AREA;      // left, top, width, height, in pixels
    float4 color : COLOR;
    float4 color_b : COLORB;
    float4 color_c : COLORC;
    float4 source : SOURCE;  // the same in the atlas, for text
    float4 params : PARAMS;  // kind, radius, spread, middle of a gradient
};

struct Pixel {
    float4 position : SV_Position;
    float4 color : COLOR;
    float4 color_b : COLORB;
    float4 color_c : COLORC;
    float2 texel : TEXCOORD0;
    float2 inside : TEXCOORD1;  // from the middle of the rectangle, in pixels
    float2 corner : TEXCOORD2;  // 0 to 1 across the rectangle
    nointerpolation float2 half_size : TEXCOORD3;
    nointerpolation float4 params : PARAMS;
};

Pixel vs_main(Instance instance, uint id : SV_VertexID) {
    float2 corner = float2(id & 1, id >> 1);
    float2 at = instance.area.xy + corner * instance.area.zw;
    Pixel pixel;
    pixel.position = float4(at.x / target_size.x * 2.0 - 1.0,
                            1.0 - at.y / target_size.y * 2.0,
                            0.0, 1.0);
    pixel.color = instance.color;
    pixel.color_b = instance.color_b;
    pixel.color_c = instance.color_c;
    pixel.texel = instance.source.xy + corner * instance.source.zw;
    pixel.inside = (corner - 0.5) * instance.area.zw;
    pixel.corner = corner;
    pixel.half_size = instance.area.zw * 0.5;
    pixel.params = instance.params;
    return pixel;
}

// How far a point is from the edge of a rounded rectangle: negative inside.
float distance_to(float2 inside, float2 half_size, float radius) {
    float2 past = abs(inside) - (half_size - radius);
    return length(max(past, 0.0)) + min(max(past.x, past.y), 0.0) - radius;
}

float4 premultiplied(float4 color, float coverage) {
    float alpha = color.a * coverage;
    return float4(color.rgb * alpha, alpha);
}

float4 gradient_color(Pixel pixel) {
    float middle = pixel.params.w;
    float t = pixel.corner.x;
    return t < middle
        ? lerp(pixel.color, pixel.color_b, t / middle)
        : lerp(pixel.color_b, pixel.color_c, (t - middle) / (1.0 - middle));
}

float4 ps_main(Pixel pixel) : SV_Target {
    int kind = (int)(pixel.params.x + 0.5);
    float radius = pixel.params.y;
    if (kind == 4) {
        return overlay.Load(int3(pixel.position.xy, 0));
    }
    if (kind == 3) {
        // Letters fall on whole pixels, so the atlas is read without filtering.
        return premultiplied(pixel.color, atlas.Load(int3(pixel.texel, 0)));
    }
    if (kind == 2) {
        float spread = pixel.params.z;
        float d = distance_to(pixel.inside, pixel.half_size - spread, radius);
        float light = saturate(1.0 - d / spread);
        return premultiplied(pixel.color, light * light);
    }
    float d = distance_to(pixel.inside, pixel.half_size, radius);
    float coverage = saturate(0.5 - d);
    float4 color = kind == 1 ? gradient_color(pixel) : pixel.color;
    return premultiplied(color, coverage);
}
