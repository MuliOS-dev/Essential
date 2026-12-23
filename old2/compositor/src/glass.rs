use std::{collections::BTreeMap, fs, path::Path};

use essential_appearance::{Appearance, DEFAULT_BLUR_RADIUS, GlassComponent, QualityPreset};
use serde::Deserialize;
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            Bind, Color32F, Frame, Offscreen, Renderer,
            element::surface::WaylandSurfaceRenderElement,
            gles::{GlesRenderer, GlesTexture, Uniform, UniformName, UniformType, UniformValue},
            utils::draw_render_elements,
        },
    },
    utils::{Buffer, Physical, Rectangle, Size, Transform},
};

const WALLPAPER_SHADER: &str = r#"
precision mediump float;
varying vec2 v_coords;
uniform float alpha;
uniform vec2 size;
void main() {
    vec2 uv = v_coords;
    float color_field = 0.5 + 0.5 * sin((uv.x * 1.15 - uv.y * 0.8) * 6.28318);
    vec3 base = mix(vec3(0.015, 0.19, 0.24), vec3(0.34, 0.07, 0.20), uv.x);
    base = mix(base, vec3(0.48, 0.18, 0.05), smoothstep(0.58, 0.96, uv.y + 0.18 * color_field));
    base += vec3(0.10, 0.08, 0.20) * color_field;

    vec2 grid = uv * vec2(18.0, 12.0);
    vec2 grid_edge = min(fract(grid), 1.0 - fract(grid));
    float grid_line = 1.0 - smoothstep(0.0, 0.018, min(grid_edge.x, grid_edge.y));
    vec2 fine_grid = uv * vec2(36.0, 24.0);
    vec2 fine_edge = min(fract(fine_grid), 1.0 - fract(fine_grid));
    float fine_line = 1.0 - smoothstep(0.0, 0.012, min(fine_edge.x, fine_edge.y));
    base += vec3(0.32, 0.42, 0.48) * grid_line * 0.36;
    base += vec3(0.70, 0.52, 0.34) * fine_line * 0.08;

    vec2 glow_delta = uv - vec2(0.76, 0.22);
    float glow = exp(-dot(glow_delta, glow_delta) * 13.0);
    base += vec3(0.24, 0.30, 0.42) * glow;
    gl_FragColor = vec4(base, 1.0) * alpha;
}
"#;

const GLASS_SHADER: &str = r#"
//_DEFINES_
precision mediump float;
uniform sampler2D tex;
uniform float alpha;
uniform vec2 texel;
uniform vec2 shape_size;
uniform vec4 uv_rect;
uniform vec4 tint_color;
uniform float distortion_depth;
uniform float distortion_strength;
uniform float chromatic_shift;
uniform float corner_radius;
uniform float edge_light;
varying vec2 v_coords;

vec3 backdrop(vec2 uv) {
    return texture2D(tex, clamp(uv, vec2(0.0), vec2(1.0))).rgb;
}

float rounded_rect_sdf(vec2 point, vec2 half_size, float radius) {
    vec2 q = abs(point) - (half_size - vec2(radius));
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
}

vec2 rounded_rect_normal(vec2 point, vec2 half_size, float radius) {
    vec2 q = abs(point) - (half_size - vec2(radius));
    vec2 outside = max(q, 0.0);
    vec2 normal = outside;
    if (dot(normal, normal) < 0.00001) {
        normal = q.x > q.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
    } else {
        normal = normalize(normal);
    }
    return normal * sign(point);
}

void main() {
    vec2 local = (v_coords - uv_rect.xy) / max(uv_rect.zw, vec2(0.00001));
    vec2 point = (local - 0.5) * shape_size;
    float radius = min(corner_radius, min(shape_size.x, shape_size.y) * 0.5);
    float sdf = rounded_rect_sdf(point, shape_size * 0.5, radius);
    vec2 normal = rounded_rect_normal(point, shape_size * 0.5, radius);

    // Model a broad edge lens: the SDF sets the band, while the ray bends
    // radially from the pane center. Depth is a fraction of the short side.
    float inside_depth = max(-sdf, 0.0);
    float lens_band = max(min(shape_size.x, shape_size.y) * distortion_depth, 1.0);
    float lens_profile = 1.0 - clamp(inside_depth / lens_band, 0.0, 1.0);
    lens_profile = 1.0 - sqrt(max(1.0 - lens_profile * lens_profile, 0.0));
    vec2 radial = point / max(length(point), 0.001);
    vec2 bend_px = radial * lens_profile * shape_size * 0.5
        * clamp(distortion_strength, 0.0, 1.0);
    vec2 uv = clamp(v_coords - bend_px * texel, vec2(0.0), vec2(1.0));
    vec3 blurred = backdrop(uv);
    float chromatic_band = max(min(shape_size.x, shape_size.y) * 0.02, 1.0);
    float chromatic_profile = smoothstep(0.0, chromatic_band, inside_depth);
    vec2 chroma = radial * max(chromatic_shift, 0.0) * chromatic_profile * texel;
    vec3 optical = vec3(
        backdrop(clamp(uv - chroma, vec2(0.0), vec2(1.0))).r,
        blurred.g,
        backdrop(clamp(uv + chroma, vec2(0.0), vec2(1.0))).b
    );

    float mask = 1.0 - smoothstep(-1.0, 1.0, sdf);
    float edge = 1.0 - smoothstep(0.0, 4.0, abs(sdf));
    vec2 corner_q = abs(point) - (shape_size * 0.5 - vec2(radius));
    float corner_mask = step(0.0, corner_q.x) * step(0.0, corner_q.y);

    vec3 tinted = mix(optical, tint_color.rgb, tint_color.a);
    float rim = edge * (0.45 + 0.55 * max(dot(normal, normalize(vec2(-0.45, 0.7))), 0.0));
    tinted += vec3(0.72, 0.84, 1.0) * rim * (1.0 - corner_mask) * edge_light;
    gl_FragColor = vec4(tinted * mask * alpha, mask * alpha);
}
"#;

const KAWASE_BLUR_SHADER: &str = r#"
precision mediump float;
uniform sampler2D tex;
uniform float alpha;
uniform vec2 texel;
uniform float radius;
varying vec2 v_coords;
void main() {
    vec2 d = texel * radius;
    vec3 color = texture2D(tex, v_coords + vec2(-d.x, -d.y)).rgb;
    color += texture2D(tex, v_coords + vec2(d.x, -d.y)).rgb;
    color += texture2D(tex, v_coords + vec2(-d.x, d.y)).rgb;
    color += texture2D(tex, v_coords + vec2(d.x, d.y)).rgb;
    gl_FragColor = vec4(color * 0.25, 1.0) * alpha;
}
"#;

const UI_DETAIL_SHADER: &str = r#"
precision mediump float;
uniform float alpha;
uniform vec2 shape_size;
uniform vec4 rect_uv;
uniform vec4 color;
uniform float corner_radius;
varying vec2 v_coords;
void main() {
    vec2 local = (v_coords - rect_uv.xy) / max(rect_uv.zw, vec2(0.00001));
    float radius = min(corner_radius, min(shape_size.x, shape_size.y) * 0.5);
    vec2 p = abs((local - 0.5) * shape_size) - (shape_size * 0.5 - vec2(radius));
    float sdf = length(max(p, 0.0)) + min(max(p.x, p.y), 0.0) - radius;
    float mask = 1.0 - smoothstep(-0.75, 0.75, sdf);
    gl_FragColor = vec4(color.rgb, color.a * mask) * alpha;
}
"#;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
struct Material {
    blur_radius: f32,
    distortion_depth: f32,
    distortion_strength: f32,
    chromatic_shift: f32,
    corner_radius: f32,
    tint: [f32; 4],
    edge_light: f32,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            blur_radius: 4.0,
            distortion_depth: 0.30,
            distortion_strength: 0.80,
            chromatic_shift: 5.0,
            corner_radius: 16.0,
            tint: [0.72, 0.82, 0.94, 0.06],
            edge_light: 0.55,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MaterialDocument {
    materials: BTreeMap<String, Material>,
}

#[derive(Debug)]
pub struct GlassSurface {
    pub rect: Rectangle<i32, Physical>,
    pub material: String,
    pub detail_group: Option<&'static str>,
    pub corner_radius: Option<f32>,
    pub content: Vec<WaylandSurfaceRenderElement<GlesRenderer>>,
}

#[derive(Debug, Clone, Copy)]
pub struct UiPrimitive {
    pub rect: Rectangle<i32, Physical>,
    pub surface: &'static str,
    pub color: [f32; 4],
    pub corner_radius: f32,
}

pub struct GlassEngine {
    wallpaper: smithay::backend::renderer::gles::GlesPixelProgram,
    glass: smithay::backend::renderer::gles::GlesTexProgram,
    kawase_blur: smithay::backend::renderer::gles::GlesTexProgram,
    ui_detail: smithay::backend::renderer::gles::GlesPixelProgram,
    materials: BTreeMap<String, Material>,
    base_materials: BTreeMap<String, Material>,
    size: Option<Size<i32, Physical>>,
    front: Option<GlesTexture>,
    back: Option<GlesTexture>,
    blur_half: Option<GlesTexture>,
    blur_full: Option<GlesTexture>,
}

impl GlassEngine {
    pub fn new(
        renderer: &mut GlesRenderer,
        material_path: &Path,
        appearance: &Appearance,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let document: MaterialDocument = toml::from_str(&fs::read_to_string(material_path)?)?;
        validate_materials(&document.materials)?;

        let wallpaper = renderer.compile_custom_pixel_shader(WALLPAPER_SHADER, &[])?;
        let glass = renderer.compile_custom_texture_shader(
            GLASS_SHADER,
            &[
                UniformName::new("texel", UniformType::_2f),
                UniformName::new("shape_size", UniformType::_2f),
                UniformName::new("uv_rect", UniformType::_4f),
                UniformName::new("tint_color", UniformType::_4f),
                UniformName::new("distortion_depth", UniformType::_1f),
                UniformName::new("distortion_strength", UniformType::_1f),
                UniformName::new("chromatic_shift", UniformType::_1f),
                UniformName::new("corner_radius", UniformType::_1f),
                UniformName::new("edge_light", UniformType::_1f),
            ],
        )?;
        let kawase_blur = renderer.compile_custom_texture_shader(
            KAWASE_BLUR_SHADER,
            &[
                UniformName::new("texel", UniformType::_2f),
                UniformName::new("radius", UniformType::_1f),
            ],
        )?;
        let ui_detail = renderer.compile_custom_pixel_shader(
            UI_DETAIL_SHADER,
            &[
                UniformName::new("shape_size", UniformType::_2f),
                UniformName::new("rect_uv", UniformType::_4f),
                UniformName::new("color", UniformType::_4f),
                UniformName::new("corner_radius", UniformType::_1f),
            ],
        )?;

        let mut engine = Self {
            wallpaper,
            glass,
            kawase_blur,
            ui_detail,
            materials: document.materials.clone(),
            base_materials: document.materials,
            size: None,
            front: None,
            back: None,
            blur_half: None,
            blur_full: None,
        };
        engine.apply_appearance(appearance);
        Ok(engine)
    }

    pub fn apply_appearance(&mut self, appearance: &Appearance) {
        let quality_blur_scale = match appearance.quality {
            QualityPreset::Quality => 1.15,
            QualityPreset::Balanced => 1.0,
            QualityPreset::Performance => 0.72,
            QualityPreset::Battery => 0.45,
        };
        let system_dark = std::env::var("ESSENTIAL_THEME")
            .map(|value| value.eq_ignore_ascii_case("dark"))
            .or_else(|_| {
                std::env::var("GTK_THEME").map(|value| value.to_ascii_lowercase().contains("dark"))
            })
            .unwrap_or(false);
        let tint = appearance.tint_rgb(appearance.mode.is_dark(system_dark));
        let dispersion = appearance.effective_dispersion();
        let shine = appearance.effective_shine();
        let base_radius = self
            .base_materials
            .get("window-chrome")
            .map(|material| material.corner_radius.max(1.0))
            .unwrap_or(22.0);

        for (name, material) in &mut self.materials {
            let Some(base) = self.base_materials.get(name) else {
                continue;
            };
            let component_preset = GlassComponent::from_material_name(name)
                .and_then(|component| appearance.component_materials.get(&component).copied())
                .unwrap_or(appearance.material);
            let tint_alpha = appearance.tint_alpha_for(component_preset);
            let refraction = appearance.effective_refraction_for(component_preset);
            let blur_radius =
                appearance.effective_blur_radius_for(component_preset) / DEFAULT_BLUR_RADIUS * 4.0;
            let blur_scale = base.blur_radius / 4.0;
            material.blur_radius = (blur_radius * blur_scale * quality_blur_scale).clamp(0.0, 64.0);
            material.distortion_strength = refraction;
            material.chromatic_shift = base.chromatic_shift * dispersion;
            material.corner_radius =
                appearance.effective_corner_radius() * (base.corner_radius / base_radius);
            material.tint = [tint[0], tint[1], tint[2], tint_alpha];
            material.edge_light = (shine * base.edge_light).clamp(0.0, 1.0);
        }
    }

    pub fn render_scene(
        &mut self,
        renderer: &mut GlesRenderer,
        size: Size<i32, Physical>,
        desktop: &[WaylandSurfaceRenderElement<GlesRenderer>],
        windows: &[WaylandSurfaceRenderElement<GlesRenderer>],
        glass_surfaces: &[GlassSurface],
        details: &[UiPrimitive],
    ) -> Result<GlesTexture, Box<dyn std::error::Error>> {
        self.ensure_size(renderer, size)?;
        let buffer_size: Size<i32, Buffer> = (size.w, size.h).into();
        let full = Rectangle::from_size(size);
        let full_src = Rectangle::<f64, Buffer>::from_size((size.w as f64, size.h as f64).into());

        {
            let front = self.front.as_mut().expect("front texture was created");
            let mut framebuffer = renderer.bind(front)?;
            let mut frame = renderer.render(&mut framebuffer, size, Transform::Normal)?;
            frame.clear(Color32F::new(0.035, 0.055, 0.105, 1.0), &[full])?;
            frame.render_pixel_shader_to(
                &self.wallpaper,
                full_src,
                full,
                buffer_size,
                Some(&[full]),
                1.0,
                &[],
            )?;
            draw_render_elements(&mut frame, 1.0, desktop, &[full])?;
            draw_render_elements(&mut frame, 1.0, windows, &[full])?;
            let _ = frame.finish()?;
        }

        for surface in glass_surfaces {
            let Some(material) = self.materials.get(&surface.material).cloned() else {
                tracing::warn!(
                    material = surface.material,
                    "unknown glass material; surface skipped"
                );
                continue;
            };

            let dest = surface.rect;
            let source = Rectangle::new(
                (dest.loc.x as f64, dest.loc.y as f64).into(),
                (dest.size.w as f64, dest.size.h as f64).into(),
            );
            let uv = [
                dest.loc.x as f32 / size.w.max(1) as f32,
                dest.loc.y as f32 / size.h.max(1) as f32,
                dest.size.w as f32 / size.w.max(1) as f32,
                dest.size.h as f32 / size.h.max(1) as f32,
            ];
            let uniforms = [
                Uniform::new(
                    "texel",
                    UniformValue::_2f(1.0 / size.w.max(1) as f32, 1.0 / size.h.max(1) as f32),
                ),
                Uniform::new(
                    "shape_size",
                    UniformValue::_2f(dest.size.w as f32, dest.size.h as f32),
                ),
                Uniform::new("uv_rect", UniformValue::_4f(uv[0], uv[1], uv[2], uv[3])),
                Uniform::new(
                    "tint_color",
                    UniformValue::_4f(
                        material.tint[0],
                        material.tint[1],
                        material.tint[2],
                        material.tint[3],
                    ),
                ),
                Uniform::new(
                    "distortion_depth",
                    UniformValue::_1f(material.distortion_depth),
                ),
                Uniform::new(
                    "distortion_strength",
                    UniformValue::_1f(material.distortion_strength),
                ),
                Uniform::new(
                    "chromatic_shift",
                    UniformValue::_1f(material.chromatic_shift),
                ),
                Uniform::new(
                    "corner_radius",
                    UniformValue::_1f(surface.corner_radius.unwrap_or(material.corner_radius)),
                ),
                Uniform::new("edge_light", UniformValue::_1f(material.edge_light)),
            ];

            let Some(capture_region) = glass_capture_region(dest, size, &material) else {
                continue;
            };
            self.blur_backdrop(renderer, size, material.blur_radius, capture_region)?;

            {
                let front = self.front.as_ref().expect("front texture was created");
                let back = self.back.as_mut().expect("back texture was created");
                let blurred = self.blur_full.as_ref().expect("blur texture was created");
                let mut framebuffer = renderer.bind(back)?;
                let mut frame = renderer.render(&mut framebuffer, size, Transform::Normal)?;

                // Preserve the accumulated scene in `back`; the glass shader reads the
                // separately blurred backdrop texture so it never samples its write target.
                let local_damage = Rectangle::from_size(dest.size);
                frame.render_texture_from_to(
                    front,
                    source,
                    dest,
                    &[local_damage],
                    &[],
                    Transform::Normal,
                    1.0,
                    None,
                    &[],
                )?;
                frame.render_texture_from_to(
                    blurred,
                    source,
                    dest,
                    &[local_damage],
                    &[],
                    Transform::Normal,
                    1.0,
                    Some(&self.glass),
                    &uniforms,
                )?;
                let _ = frame.finish()?;
            }

            // Merge just the affected region back into the accumulated scene. Later glass
            // surfaces sample this updated texture, including this surface's own content.
            {
                let back = self.back.as_ref().expect("back texture was created");
                let front = self.front.as_mut().expect("front texture was created");
                let mut framebuffer = renderer.bind(front)?;
                let mut frame = renderer.render(&mut framebuffer, size, Transform::Normal)?;
                frame.render_texture_from_to(
                    back,
                    source,
                    dest,
                    &[Rectangle::from_size(dest.size)],
                    &[],
                    Transform::Normal,
                    1.0,
                    None,
                    &[],
                )?;
                let _ = frame.finish()?;
            }

            let surface_details = details
                .iter()
                .copied()
                .filter(|primitive| surface.detail_group == Some(primitive.surface))
                .collect::<Vec<_>>();
            if !surface_details.is_empty() {
                draw_details(
                    renderer,
                    self.front.as_mut().expect("front texture was created"),
                    size,
                    &self.ui_detail,
                    &surface_details,
                )?;
            }
            if !surface.content.is_empty() {
                draw_surface_content(
                    renderer,
                    self.front.as_mut().expect("front texture was created"),
                    size,
                    &surface.content,
                )?;
            }
        }

        let chrome_details = details
            .iter()
            .copied()
            .filter(|primitive| primitive.surface == "window-chrome")
            .collect::<Vec<_>>();
        if !chrome_details.is_empty() {
            draw_details(
                renderer,
                self.front.as_mut().expect("front texture was created"),
                size,
                &self.ui_detail,
                &chrome_details,
            )?;
        }

        Ok(self
            .front
            .as_ref()
            .expect("front texture was created")
            .clone())
    }

    pub fn material_names(&self) -> impl Iterator<Item = &str> {
        self.materials.keys().map(String::as_str)
    }

    fn ensure_size(
        &mut self,
        renderer: &mut GlesRenderer,
        size: Size<i32, Physical>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if self.size == Some(size) {
            return Ok(());
        }

        let buffer_size: Size<i32, Buffer> = (size.w, size.h).into();
        self.front = Some(renderer.create_buffer(Fourcc::Abgr8888, buffer_size)?);
        self.back = Some(renderer.create_buffer(Fourcc::Abgr8888, buffer_size)?);
        let half_size: Size<i32, Physical> = ((size.w + 1) / 2, (size.h + 1) / 2).into();
        let half_buffer_size: Size<i32, Buffer> = (half_size.w, half_size.h).into();
        self.blur_half = Some(renderer.create_buffer(Fourcc::Abgr8888, half_buffer_size)?);
        self.blur_full = Some(renderer.create_buffer(Fourcc::Abgr8888, buffer_size)?);
        self.size = Some(size);
        Ok(())
    }

    fn blur_backdrop(
        &mut self,
        renderer: &mut GlesRenderer,
        size: Size<i32, Physical>,
        radius: f32,
        region: Rectangle<i32, Physical>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let half_size: Size<i32, Physical> = ((size.w + 1) / 2, (size.h + 1) / 2).into();
        let half_region = scale_region_to_half(region);
        let full_source = Rectangle::new(
            (region.loc.x as f64, region.loc.y as f64).into(),
            (region.size.w as f64, region.size.h as f64).into(),
        );
        let half_source = Rectangle::new(
            (half_region.loc.x as f64, half_region.loc.y as f64).into(),
            (half_region.size.w as f64, half_region.size.h as f64).into(),
        );
        let half_destination = half_region;
        let full_destination = region;

        let downsample_uniforms = [
            Uniform::new(
                "texel",
                UniformValue::_2f(1.0 / size.w.max(1) as f32, 1.0 / size.h.max(1) as f32),
            ),
            Uniform::new("radius", UniformValue::_1f(radius.max(0.0))),
        ];
        {
            let source = self.front.as_ref().expect("front texture was created");
            let target = self
                .blur_half
                .as_mut()
                .expect("half-resolution blur texture was created");
            let mut framebuffer = renderer.bind(target)?;
            let mut frame = renderer.render(&mut framebuffer, half_size, Transform::Normal)?;
            frame.render_texture_from_to(
                source,
                full_source,
                half_destination,
                &[Rectangle::from_size(half_destination.size)],
                &[],
                Transform::Normal,
                1.0,
                Some(&self.kawase_blur),
                &downsample_uniforms,
            )?;
            let _ = frame.finish()?;
        }

        let upsample_uniforms = [
            Uniform::new(
                "texel",
                UniformValue::_2f(
                    1.0 / half_size.w.max(1) as f32,
                    1.0 / half_size.h.max(1) as f32,
                ),
            ),
            Uniform::new("radius", UniformValue::_1f(1.5)),
        ];
        {
            let source = self
                .blur_half
                .as_ref()
                .expect("half-resolution blur texture was created");
            let target = self.blur_full.as_mut().expect("blur texture was created");
            let mut framebuffer = renderer.bind(target)?;
            let mut frame = renderer.render(&mut framebuffer, size, Transform::Normal)?;
            frame.render_texture_from_to(
                source,
                half_source,
                full_destination,
                &[Rectangle::from_size(full_destination.size)],
                &[],
                Transform::Normal,
                1.0,
                Some(&self.kawase_blur),
                &upsample_uniforms,
            )?;
            let _ = frame.finish()?;
        }

        Ok(())
    }
}

fn glass_capture_region(
    surface: Rectangle<i32, Physical>,
    output: Size<i32, Physical>,
    material: &Material,
) -> Option<Rectangle<i32, Physical>> {
    let refraction_x = (surface.size.w as f32 * 0.5 * material.distortion_strength).ceil() as i32;
    let refraction_y = (surface.size.h as f32 * 0.5 * material.distortion_strength).ceil() as i32;
    let blur_padding = (material.blur_radius.max(0.0) * 2.0).ceil() as i32 + 5;
    let chromatic_padding = material.chromatic_shift.max(0.0).ceil() as i32;
    let pad_x = refraction_x + blur_padding + chromatic_padding;
    let pad_y = refraction_y + blur_padding + chromatic_padding;
    let left = (surface.loc.x - pad_x).clamp(0, output.w.max(1));
    let top = (surface.loc.y - pad_y).clamp(0, output.h.max(1));
    let right = (surface.loc.x + surface.size.w + pad_x).clamp(left, output.w.max(1));
    let bottom = (surface.loc.y + surface.size.h + pad_y).clamp(top, output.h.max(1));
    (right > left && bottom > top)
        .then(|| Rectangle::new((left, top).into(), (right - left, bottom - top).into()))
}

fn scale_region_to_half(region: Rectangle<i32, Physical>) -> Rectangle<i32, Physical> {
    let left = region.loc.x / 2;
    let top = region.loc.y / 2;
    let right = (region.loc.x + region.size.w + 1) / 2;
    let bottom = (region.loc.y + region.size.h + 1) / 2;
    Rectangle::new(
        (left, top).into(),
        ((right - left).max(1), (bottom - top).max(1)).into(),
    )
}

fn draw_surface_content(
    renderer: &mut GlesRenderer,
    target: &mut GlesTexture,
    size: Size<i32, Physical>,
    content: &[WaylandSurfaceRenderElement<GlesRenderer>],
) -> Result<(), Box<dyn std::error::Error>> {
    let damage = Rectangle::from_size(size);
    let mut framebuffer = renderer.bind(target)?;
    let mut frame = renderer.render(&mut framebuffer, size, Transform::Normal)?;
    draw_render_elements(&mut frame, 1.0, content, &[damage])?;
    let _ = frame.finish()?;
    Ok(())
}

fn draw_details(
    renderer: &mut GlesRenderer,
    target: &mut GlesTexture,
    size: Size<i32, Physical>,
    shader: &smithay::backend::renderer::gles::GlesPixelProgram,
    details: &[UiPrimitive],
) -> Result<(), Box<dyn std::error::Error>> {
    let buffer_size: Size<i32, Buffer> = (size.w, size.h).into();
    let mut framebuffer = renderer.bind(target)?;
    let mut frame = renderer.render(&mut framebuffer, size, Transform::Normal)?;
    for primitive in details {
        let rect = primitive.rect;
        let source = Rectangle::new(
            (rect.loc.x as f64, rect.loc.y as f64).into(),
            (rect.size.w as f64, rect.size.h as f64).into(),
        );
        let rect_uv = [
            rect.loc.x as f32 / size.w.max(1) as f32,
            rect.loc.y as f32 / size.h.max(1) as f32,
            rect.size.w as f32 / size.w.max(1) as f32,
            rect.size.h as f32 / size.h.max(1) as f32,
        ];
        let uniforms = [
            Uniform::new(
                "shape_size",
                UniformValue::_2f(rect.size.w as f32, rect.size.h as f32),
            ),
            Uniform::new(
                "rect_uv",
                UniformValue::_4f(rect_uv[0], rect_uv[1], rect_uv[2], rect_uv[3]),
            ),
            Uniform::new(
                "color",
                UniformValue::_4f(
                    primitive.color[0],
                    primitive.color[1],
                    primitive.color[2],
                    primitive.color[3],
                ),
            ),
            Uniform::new("corner_radius", UniformValue::_1f(primitive.corner_radius)),
        ];
        frame.render_pixel_shader_to(
            shader,
            source,
            rect,
            buffer_size,
            Some(&[Rectangle::from_size(rect.size)]),
            1.0,
            &uniforms,
        )?;
    }
    let _ = frame.finish()?;
    Ok(())
}

fn validate_materials(
    materials: &BTreeMap<String, Material>,
) -> Result<(), Box<dyn std::error::Error>> {
    if materials.is_empty() {
        return Err("material catalogue must contain at least one material".into());
    }
    for (name, material) in materials {
        let finite = [
            material.blur_radius,
            material.distortion_depth,
            material.distortion_strength,
            material.chromatic_shift,
            material.corner_radius,
            material.edge_light,
            material.tint[0],
            material.tint[1],
            material.tint[2],
            material.tint[3],
        ]
        .into_iter()
        .all(f32::is_finite);
        if !finite
            || material.blur_radius < 0.0
            || material.blur_radius > 32.0
            || material.distortion_depth < 0.0
            || material.distortion_depth > 0.5
            || !(0.0..=1.0).contains(&material.distortion_strength)
            || material.chromatic_shift < 0.0
            || material.chromatic_shift > 8.0
            || material.corner_radius < 0.0
            || !(0.0..=1.0).contains(&material.tint[3])
        {
            return Err(format!("material {name:?} contains an invalid value").into());
        }
    }
    Ok(())
}
