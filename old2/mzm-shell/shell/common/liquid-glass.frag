// Liquid Glass material overlay for mzm-shell.
// The rounded-rect SDF, edge lensing, Fresnel rim and chromatic dispersion
// bands are adapted from the liquid-glass.frag technique in
// https://github.com/bea4dev/liquid-glass-config-shojiwm (ShojiWM).
// ShojiWM's backdropSource()/compileEffect() hooks are not portable to Niri;
// this shader only draws the portable rim/bevel/specular layer. The live
// backdrop blur is requested through ext-background-effect-v1 instead.
#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    vec2 rectSize;
    float cornerRadius;
    vec4 rimColor;
    vec4 specColor;
    float dispersionPx;
    float strength;
} ubuf;

float sdRoundBox(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float lensEdge(vec2 p, vec2 size, float r, float width) {
    vec2 halfSize = size * 0.5;
    float dOut = sdRoundBox(p - halfSize, halfSize, r);
    float dIn = -dOut; // positive inside
    float mask = step(dOut, 0.0); // zero outside the rounded rectangle
    return (1.0 - smoothstep(0.0, width, dIn)) * mask;
}

void main() {
    vec2 size = ubuf.rectSize;
    vec2 halfSize = size * 0.5;
    vec2 p = qt_TexCoord0 * size;
    float r = min(ubuf.cornerRadius, min(halfSize.x, halfSize.y));
    vec2 q = p - halfSize;

    float sdf = sdRoundBox(q, halfSize, r);
    vec2 e = vec2(1.0, 0.0);
    vec2 normal = normalize(vec2(
        sdRoundBox(q + e.xy, halfSize, r) - sdRoundBox(q - e.xy, halfSize, r),
        sdRoundBox(q + e.yx, halfSize, r) - sdRoundBox(q - e.yx, halfSize, r)
    ) + vec2(1e-5));

    // Thin glass lip: a crisp hairline rim, not a wide halo.
    float rimWidth = clamp(min(size.x, size.y) * 0.010, 1.0, 2.25);
    float dispersion = ubuf.dispersionPx;

    // Chromatic dispersion: sample the lens profile slightly offset along the
    // surface normal for red and blue, like a thin refracting glass lip.
    float edgeR = lensEdge(p + normal * dispersion, size, r, rimWidth);
    float edgeG = lensEdge(p, size, r, rimWidth);
    float edgeB = lensEdge(p - normal * dispersion, size, r, rimWidth);

    float inside = step(sdf, 0.0);
    float fresnel = exp(sdf / 4.0) * inside; // narrow inner bevel glow

    vec3 col = ubuf.rimColor.rgb * edgeG;
    // Additive chromatic fringe: warm on the red spill side, cool on blue.
    // Additive keeps the neutral white rim from turning yellow/gold.
    col += vec3(0.95, 0.25, 0.30) * max(edgeR - edgeG, 0.0) * 0.45 * ubuf.strength;
    col += vec3(0.20, 0.45, 0.95) * max(edgeB - edgeG, 0.0) * 0.45 * ubuf.strength;
    col += ubuf.rimColor.rgb * fresnel * 0.10;
    float alpha = max(max(edgeR, edgeG), edgeB) * ubuf.rimColor.a;
    alpha += fresnel * 0.08;
    alpha *= ubuf.strength;

    // Specular highlight: a soft arc from the top-left light source.
    vec2 lightDir = normalize(vec2(-0.45, -0.85));
    float spec = pow(max(dot(normal, lightDir), 0.0), 2.2) * edgeG;
    col += ubuf.specColor.rgb * spec * ubuf.specColor.a;
    alpha = max(alpha, spec * ubuf.specColor.a * ubuf.strength * 0.85);

    // Gentle top sheen to lift the upper lip of the glass.
    float sheen = (1.0 - smoothstep(0.0, size.y * 0.38, p.y)) * 0.045 * ubuf.strength * inside;
    col += vec3(1.0) * sheen;
    alpha += sheen;

    col = clamp(col, 0.0, 1.0);
    alpha = clamp(alpha, 0.0, 1.0) * ubuf.qt_Opacity;
    // Qt Quick expects premultiplied alpha from ShaderEffect fragments.
    fragColor = vec4(col * alpha, alpha);
}
