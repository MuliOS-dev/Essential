# Shared desktop glass engine research

Research snapshot: 2026-12-22. The protocol and renderer conclusions below distinguish source-verified capabilities from architecture proposals. No rendering benchmarks were run for this research.

## Executive finding

The shared glass engine must live in the compositor. It is the only subsystem that sees the actual scene behind application windows, decorations, popups and shell surfaces at the moment it composes an output. A client-side widget engine can draw its own controls and can request a compositor effect, but it cannot obtain a live, same-frame texture of arbitrary windows behind it through ordinary Wayland.

Use one compositor-owned OpenGL ES render path for scene capture, blur and optical composition. Define material profiles and geometry as data, and expose them to compositor-managed surfaces through a small native Wayland protocol. Use ext-background-effect-v1 as an interoperable blur request where available. It does not provide Liquid Glass.

## What the inspected implementations actually provide

| Candidate | Renderer and backdrop | Optical behavior and geometry | Integration and reuse assessment |
|---|---|---|---|
| ziuus/liquid-glass | Rust workspace using wgpu 0.19 and WGSL. GlassRenderer::new creates a wgpu instance, surface, adapter, device and queue. update_background accepts RGBA bytes and uploads them to a texture. The API also has SharedGpu for sharing one WGPU device across that project's own surfaces; this is not sharing with Smithay's GLES compositor renderer. It samples a supplied backdrop; source does not establish a compositor-owned, live scene tap. | Shader includes SDF-derived normals, displaced RGB taps, dispersion, edge/specular/Fresnel-like styling and material parameters. Main panel bending is a stylized screen-space normal offset scaled by a lens profile, rather than a full ray trace. UI widgets provide useful shapes and controls, but the inspected API does not establish a general desktop toolkit with comprehensive layout, accessibility and shell integration. | MIT. Useful as a material/geometry vocabulary and algorithm reference. Not a drop-in shared compositor engine: its GPU ownership and input contract are separate. The platform layer currently relies on environment-string detection for some capabilities rather than binding/probing the actual Wayland global. Verify a pinned revision builds before any reuse. [Workspace](https://github.com/ziuus/liquid-glass/blob/master/Cargo.toml), [renderer](https://raw.githubusercontent.com/ziuus/liquid-glass/master/glass-core/src/renderer/mod.rs), [platform adapter](https://raw.githubusercontent.com/ziuus/liquid-glass/master/glass-platform/src/lib.rs), [shader](https://raw.githubusercontent.com/ziuus/liquid-glass/master/glass-core/src/renderer/glass.wgsl), [license](https://github.com/ziuus/liquid-glass/blob/master/LICENSE). |
| kwin-effects-glass | KWin effect using KWin’s compositor render pipeline, OpenGL framebuffers and GLSL. It can access actual compositor scene textures because it executes inside KWin. Blur uses downsample/upsample passes. | Rounded-rectangle SDF shading, tint, highlight and a refraction shader using GLSL refract. The shader combines that direction with a stylized bevel/thickness profile; it is a visual approximation, not a complete optical simulation of a volumetric object. | GPL-3.0 repository. The copied blur.cpp has a GPL-2.0-or-later source header and KDE copyright notices. Strong source reference but coupled to KWin’s effect, scene, output and decoration APIs. [Blur source](https://github.com/4v3ngR/kwin-effects-glass/blob/main/src/blur.cpp), [glass shader](https://github.com/4v3ngR/kwin-effects-glass/blob/main/src/shaders/glass.glsl), [refraction shader](https://github.com/4v3ngR/kwin-effects-glass/blob/main/src/shaders/snells-glass.glsl), [license](https://github.com/4v3ngR/kwin-effects-glass/blob/main/LICENSE). |
| Niri-glass | Patched Niri renderer sampling framebuffer textures. Source adds helper modules in Niri’s render path. | Implements rounded-rectangle SDF and inward/edge variants with refraction and other controls. | GPL-3.0. It is a pinned Niri patch experiment, not a compositor-neutral module; upstream compatibility is revision-sensitive. [Shader](https://github.com/zaroutt/Niri-glass/blob/main/src/render_helpers/shaders/clipped_surface.frag), [repository and tested revision](https://github.com/zaroutt/Niri-glass), [license](https://github.com/zaroutt/Niri-glass/blob/main/LICENSE). |
| Lniri | Niri overlay with GLES framebuffer and effect buffers for real compositor backdrop capture. | Per-surface settings and uniforms include blur, xray, noise, saturation, refraction, dispersion and edge controls. | GPL-3.0-or-later. Demonstrates integration depth, but its source follows Niri render types, helper structures and configuration. It is not a reusable engine boundary. [Capture](https://raw.githubusercontent.com/TattvaOrg/Lniri/main/src/render_helpers/framebuffer_effect.rs), [backdrop sampling](https://raw.githubusercontent.com/TattvaOrg/Lniri/main/src/render_helpers/xray.rs), [parameters](https://raw.githubusercontent.com/TattvaOrg/Lniri/main/src/render_helpers/liquid_glass.rs), [license](https://github.com/TattvaOrg/Lniri/blob/main/LICENSE). |
| HyprGlass | C++/OpenGL Hyprland plugin. It copies bounded framebuffer regions to sample FBOs, tracks damage and uses ping-pong passes for blur. It renders separate surface masks for layers. | Shader contains a GLSL refract-based lens helper, alternate edge offsets, chromatic indices, frost/tint and highlights. Protocol hints describe preset and rounded-rectangle geometry. | Renderer/shader source is covered by the repository BSD-3-Clause license. The separate surface-hint XML embeds its own MIT-style grant, so do not treat it as BSD-3-Clause when reusing that file. Still bound to Hyprland private renderer types, FBOs and plugin hooks. Project diagnostics exist, but no comparable public performance benchmark was found. [Renderer](https://github.com/hyprnux/hyprglass/blob/main/src/GlassRenderer.cpp), [shaders](https://github.com/hyprnux/hyprglass/blob/main/src/Shaders.hpp), [surface hints](https://raw.githubusercontent.com/hyprnux/hyprglass/main/protocols/hyprglass-item-v1.xml), [license](https://github.com/hyprnux/hyprglass/blob/main/LICENSE). |

### Can ziuus/liquid-glass be our material/UI engine?

Not as-is. Its material schema and math are relevant, and its MIT license is permissive, but the normal renderer path creates an independent WGPU device and consumes pixel data supplied by the caller. SharedGpu shares that WGPU device among surfaces in the library; it does not bridge to Smithay’s GLES context or provide a live compositor scene tap. A compositor adapter that copies its scene to RGBA would add a transfer boundary and stale-frame risk. Rebuilding the engine on compositor-owned textures and Smithay’s GLES render target would remove that mismatch, but is a new compositor renderer integration, not a drop-in crate dependency. Use it as a source of ideas and only consider copying isolated MIT code after build, numerical and license review.

## Protocol boundary: what ext-background-effect-v1 does and does not do

The staging protocol describes background effects for a wl_surface. Its manager advertises a bitfield with the blur capability. The per-surface object accepts set_blur_region with a wl_region in surface-local coordinates. The protocol does not carry a material name, blur radius, color, SDF, arbitrary shape/path, refraction, dispersion, highlights, animation or quality tier. The compositor chooses the actual blur algorithm. [Protocol specification](https://wayland.app/protocols/ext-background-effect-v1).

Use this protocol for the portable semantic request “blur this part of my background.” It can preserve a useful blur fallback for clients that do not know our full material API. Do not assign unsupported optical semantics to its blur bit.

## Proposed ownership and render flow

~~~mermaid
flowchart TD
  A[Wayland client buffers] --> B[Smithay import and surface tree]
  C[Window policy, decorations, popups, shell roles] --> D[Per-output scene order]
  B --> D
  D --> E[Accumulated scene texture]
  E --> F[Backdrop tile and blur pyramid]
  G[Material profile and SDF/alpha geometry] --> H[Glass pass]
  F --> H
  H --> I[Composite effect and surface content]
  I --> J[Output damage and presentation]
  K[Glass protocol and config] --> G
~~~

The compositor is the sole owner of the output renderer and effect resources. Normal client content continues to arrive through wl_shm or dma-buf. The compositor imports those buffers and samples its own accumulated scene texture for effects. No shell process receives a privileged pointer to another client’s GPU resources.

For each output frame:

1. Import ready client buffers and resolve surface trees, popups, layer surfaces, decorations and scene order.
2. Maintain an accumulated scene texture. Opaque content can use normal composition. At a glass element, capture or copy only the covered backdrop bounds plus blur/refraction padding into an effect input.
3. Generate or reuse downsampled blur levels from that input. Never sample the render target that is being written in the same pass.
4. Evaluate the element geometry and material against the backdrop. Composite the material, then client-provided text/icons/content and any foreground edge highlights.
5. Continue scene composition. A glass item above another glass item may sample the already-composited lower item, giving intentional stacked depth without feedback.
6. Submit output damage and presentation feedback. Cache only resources whose source region and parameters remain valid.

Movement or resizing invalidates both prior and new bounds, expanded by the blur kernel radius and maximum refraction offset. Output scale, transform, color profile, fractional scale, visibility and occlusion changes also invalidate related tiles. Each surface’s state changes atomically with its wl_surface commit.

## Physical material model

The engine should describe a 2D screen-space optical surface with a bounded set of parameters, not claim to simulate a complete 3D glass object. The compositor has a 2D scene texture and a 2D boundary; it does not know a hidden physical slab thickness or environment geometry. A “physical” lens profile is therefore a controlled approximation driven by an SDF or alpha boundary and an authored thickness/curvature value.

Use the usual refraction relationship n₁ sin(θ₁) = n₂ sin(θ₂) to set the direction of a refracted ray at the modeled interface. A bounded Cauchy approximation, n(λ) = A + B/λ², may derive small RGB index differences for dispersion. The ray is projected through a virtual thickness to a screen-space sample offset, then clamped to a small material-specific maximum. This gives a physically informed screen-space approximation, not volumetric ray tracing. For edge reflectance, use Schlick’s approximation F(θ) = F₀ + (1 − F₀)(1 − cos θ)⁵ with F₀ = ((n₁ − n₂)/(n₁ + n₂))², then blend it with authored, low-intensity virtual highlights. All terms must be evaluated in a consistent color space before output transform.

### Material inputs

| Group | Parameters and behavior |
|---|---|
| Shape | Rounded rectangle with independent corner radii, capsule, circle/ellipse and bounded path or client alpha-mask geometry. The signed distance field supplies a stable edge distance and approximate normal. |
| Background | Blur radius and sample quality tier. Blur is computed from the actual scene behind the element. Higher tiers may retain more frequencies; lower tiers use fewer pyramid levels or cached tiles. |
| Refraction | Index of refraction and virtual optical thickness, clamped to a small screen-space displacement. The normal and Snell equation determine the bend direction; the authored slab approximation converts that direction into a screen-space offset. Border paths without a plausible thickness profile use edge-only bend. |
| Dispersion | Optional wavelength-specific index from a bounded Cauchy coefficient. RGB taps remain close together at default strength to protect text and icon legibility. |
| Fresnel and specular | Edge reflectance derived from view angle and base reflectance, with soft, authored virtual highlights. Highlights are stylized lighting terms, not claims about a physically rendered environment map. |
| Diffusion and color | Base tint, opacity, saturation, contrast and luminance adaptation. The compositor clamps ranges and preserves readable foreground contrast. |
| Edge treatment | Inner shadow, bevel, edge light and subtle surface noise. Edge widths are tied to output scale and shape distance to avoid resolution-dependent thickness. |
| Interaction | Named hover, pressed, focused, dragged and inactive states. Animation duration, easing or spring stiffness/damping are data, not per-widget shader implementations. |

### Sensible defaults

Start with a clear, lightly tinted material; moderate multi-scale blur; no or barely visible chromatic dispersion; low refraction; restrained edge lighting; a soft directional shadow; and a luminance-aware text contrast policy. Avoid applying maximum blur, dispersion, bevel and noise at once. Materials should have intent-specific names such as quiet-panel, clear-popover, notification and focused-control, with explicit overrides for exceptional elements.

### Quality tiers

| Tier | Intended use | Rendering behavior |
|---|---|---|
| Economy | Integrated GPUs, battery saver, low-power or software rendering. | Cached downsampled blur, no dispersion, low refraction limit, small number of effect regions, reduced animation work. |
| Balanced | Default desktop. | Multi-level separable/downsample blur, SDF edge terms, optional weak refraction, no extra pass when a material feature is disabled. |
| High | Capable GPU and high refresh display. | Higher resolution backdrop levels, optional RGB dispersion and refined edge lighting. Enable only when measured frame budget allows. |

Quality tier is a policy cap. A client cannot request arbitrarily large work or upload shaders. Per-output settings may downshift quality when frame time or power policy requires it.

## Surface coverage model

| Visual component | Renderer owner | How it gets coherent glass |
|---|---|---|
| Server-side borders and decorations | Compositor | Draw material-backed geometry around the client buffer; window content remains a separate surface above it. |
| Transparent application content | Compositor plus opt-in client metadata | Apply a named material under selected transparent regions. Opaque pixels remain app content. |
| Application menus and context menus | Client toolkit plus compositor | Render as xdg_popup surfaces and attach material metadata. Shell menus can use the same path. |
| Tooltips and dropdowns | Client toolkit plus compositor | Small popup surfaces with compact regions and the same material catalogue. |
| Popovers and dialogs | Client toolkit plus compositor | Independent xdg_popup or toplevel surfaces. Material choice belongs to the surface, geometry to surface alpha or protocol hints. |
| Floating panels and dock | Desktop shell plus compositor | Use layer-shell for anchored panels and a privileged desktop-surface role for arbitrary position/resize/detach. |
| Notifications and quick settings | Desktop shell plus compositor | Shell-owned surfaces request their own profiles and share the same render graph. |
| Launcher and overview/workspaces | Desktop shell plus compositor | Large shell surfaces use the same protocol; compositor supplies background capture and workspace transitions. |
| Widgets | Shell or future application toolkit | Each independent surface has its own material request and animation state. |
| Lock screen | Privileged lock client plus compositor | Use ext-session-lock-v1. After lock, only lock surfaces and explicitly permitted system surfaces render. Capture caches from the unlocked scene are discarded. |
| Greeter | Pre-session compositor/greeter mode | Run a restricted greeter surface through the same compositor renderer. The session-authentication handoff is a separate security project and must be validated before this can be claimed complete. |
| Third-party applications | Application toolkit when available; compositor defaults otherwise | Standard blur fallback plus opt-in native material metadata. Unmodified opaque apps cannot be made transparent or optically reshaped by the compositor without changing their content. |

This model provides a shared engine without requiring every application toolkit to own a renderer. Third-party adoption requires an SDK binding and application/toolkit update; there is no way to guarantee arbitrary widgets in opaque applications from compositor policy alone.

## Native glass protocol proposal

Add a small versioned protocol, tentatively essential-glass-v1. The protocol communicates declarative intent; the compositor owns the shader and material implementation.

* A global manager advertises protocol version, available named material IDs, supported shape types and quality capabilities.
* A client creates at most one glass object per wl_surface. Its pending state is applied at the surface’s next commit.
* A surface selects a named, administrator-controlled material profile, an optional safe intensity range and a quality ceiling.
* Geometry can initially use a surface-local wl_region plus rounded-rectangle/capsule parameters. The client buffer alpha supplies the antialiased edge mask. Future arbitrary-path support should be bounded by point count and validated against surface size.
* The protocol does not accept shader source, GPU handles or arbitrary compute instructions. The compositor clamps optical values and may ignore requests that exceed policy or capabilities.
* A compositor can reject or downgrade material requests for privacy, power, accessibility or compatibility reasons. The surface must remain usable with normal alpha composition.
* Shell-owned surfaces may use privileged roles for desktop stacking, output assignment and freeform panel behavior. Ordinary applications receive the material interface only.

Do not fork ext-background-effect-v1 semantics. Where a client knows both protocols, it may request the standard blur region and our optional material. Our compositor treats those as compatible hints to one scene renderer, not as two renderers.

## Performance and validation plan

No candidate benchmark was treated as project performance evidence. Measure on named hardware and record output resolution, refresh rate, GPU, scale, surface count, area of glass, number of active materials and frame-time percentiles.

The renderer must avoid full-output capture for small popovers, avoid CPU readback for normal glass, cache blur only when scene damage permits reuse, and skip all glass work when materials are disabled. Direct scanout remains available only when no visible effect or compositor feature requires a composed output.

Visual acceptance cases include a high-contrast checkerboard and text behind each effect; rounded, capsule and irregular alpha masks; two overlapping glass surfaces; moving and resizing windows; a popup crossing an output boundary; mixed scale/transform outputs; animation at several refresh rates; and locking while glass surfaces are active. Compare live capture against a reference image of the same composed scene and verify that no effect samples its own current pixels.

Performance gates are tied to the display budget: report GPU and CPU cost against the output interval (16.7 ms at 60 Hz and 8.3 ms at 120 Hz), confirm no steady-state full-screen readback, and record p50/p95/p99 frame times. Set numeric GPU budget targets only after the baseline hardware matrix exists.

## Requested ShojiWM glass configuration

The requested [liquid-glass-config-shojiwm repository](https://github.com/bea4dev/liquid-glass-config-shojiwm) is a ShojiWM user configuration, not a standalone rendering library. Its manifest is private and imports `shoji_wm` from the installed `/usr/lib/shojiwm/packages/shoji_wm` path. Its TSX composes ShojiWM backdrop capture, dual-Kawase blur and shader stages for a window border; it also defines separate layer and popup blur effects. Those hooks are tied to ShojiWM's compositor and cannot be loaded by this Smithay compositor. [Manifest](https://github.com/bea4dev/liquid-glass-config-shojiwm/blob/main/package.json), [configuration source](https://github.com/bea4dev/liquid-glass-config-shojiwm/blob/main/src/index.tsx).

The configuration's `liquid-glass.frag` uses an SDF rounded rectangle, a controllable radial bend around the boundary, RGB channel offsets and tint. Its window effect supplies a depth of 0.3, strength of 0.8, a 5 px channel shift and a dual-Kawase blur stage. The repository has no LICENSE file, so its source is not reusable under an established open-source grant. Our Smithay GLES pass now uses the same parameter scale and effect behavior over the accumulated scene: an SDF edge band at 30% of the pane's short side, a radial lens offset capped at 80% of its half-size, 5 px RGB separation, low tint and a two-stage downsample/upsample blur. This is a material behavior implementation, not a copied shader or ShojiWM dependency. [Shader](https://github.com/bea4dev/liquid-glass-config-shojiwm/blob/main/src/liquid-glass.frag), [configuration](https://github.com/bea4dev/liquid-glass-config-shojiwm/blob/main/src/index.tsx), [repository](https://github.com/bea4dev/liquid-glass-config-shojiwm).

The Phase 1 compositor now limits those blur passes to a per-surface region expanded by the maximum radial bend, blur support and channel offset. The accumulated scene and ping-pong buffers remain output-sized, so this is bounded effect work rather than a region-sized capture cache. The nested visual check confirmed the desktop layer, dock and Start menu each sample the same backdrop. The current `shell/essential-shell` layers keep transparent pixels premultiplied so the glass stays visible under dock and Start-menu content.

## Reuse recommendation

Use Smithay as a dependency. Build the material state, compositor render graph, capture cache, SDF geometry and native protocol in the new compositor. Study HyprGlass for bounded damage-aware FBO capture, KWin glass for blur/refraction composition, and the MIT liquid-glass project for material vocabulary and spring/geometry ideas. Do not adopt any of these as the single engine without adapting them to compositor-owned resources and verifying their exact license notices.
