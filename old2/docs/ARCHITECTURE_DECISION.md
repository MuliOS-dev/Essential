# Architecture decision: compositor-owned glass desktop

Status: selected architecture for the research phase. Date: 2026-12-22.

## Decision

Build a new, freeform Wayland desktop around a custom Smithay compositor and one compositor-owned OpenGL ES/EGL rendering pipeline. The compositor will capture and composite the actual scene behind every managed glass surface. It will own the material library, SDF/alpha geometry evaluation, blur passes, optical shaders, damage tracking and output synchronization.

Use Qt Quick/QML as the shell UI toolkit and Quickshell as the shell runtime base, extended through a small Wayland/QML bridge for our desktop-surface and glass protocols. Use split, validated TOML configuration. Keep Settings and Vitrine as existing applications and integrate them as clients through documented APIs.

## Selected subsystem choices

| Area | Decision | Reason |
|---|---|---|
| Compositor foundation | New compositor on Smithay | Smithay supplies Wayland, DRM/GBM/EGL, input and renderer abstractions without choosing our window policy. It allows a freeform scene model and custom material pass. Niri, KWin and Hyprland contain useful working rendering but would bind the desktop to an existing policy, effect API or plugin ABI. [Smithay manifest](https://raw.githubusercontent.com/Smithay/smithay/master/Cargo.toml), [minimal example](https://github.com/Smithay/smithay/blob/master/examples/minimal.rs). |
| Rendering API and GPU owner | Compositor-owned OpenGL ES through EGL; one context per active renderer/output GPU using Smithay GLES and DMA-BUF import | This keeps client surfaces, scene capture, blur and glass composition in one render domain. No shell-side WGPU engine or CPU readback is placed in the glass path. GLES is chosen because Smithay exposes it as a compositor renderer and the inspected compositor glass implementations use OpenGL/GLES. |
| Glass engine | Build an internal material and scene-rendering engine around compositor-owned scene textures. Use one render graph and a versioned material catalogue. | ext-background-effect-v1 requests blur only. Client WGPU tools and most shell libraries cannot read a shared live compositor scene. A material pipeline inside the compositor is the only consistent point for windows, decorations, popups and shell layers. [Protocol](https://wayland.app/protocols/ext-background-effect-v1). |
| Cross-client material API | Add essential-glass-v1 as a declarative, compositor-controlled protocol. Also implement ext-background-effect-v1 blur semantics. | Applications can opt into bounded named presets and regions without submitting shader code or receiving another surface’s GPU handles. Standard clients keep normal alpha composition; standards-based blur remains an interoperable fallback. |
| UI toolkit | Qt Quick/QML | Offers arbitrary geometry, retained scene graph, declarative components and animation primitives. It lets shell design evolve without locking the project into a fixed bar/widget model. |
| Shell architecture | Quickshell runtime with our QML shell modules and a small native Wayland bridge | Quickshell already has shell-oriented layer, session-lock, popup, output and service integrations. It offers a faster shell foundation than building those roles on Iced’s general native runtime and the currently incomplete iced_exwlshell popup path. The custom bridge supplies our protocol and unconstrained shell surface role. |
| Configuration | Versioned TOML files, typed Rust schema, validation, generated reference docs and live reload where safe | Familiar human-readable format, explicit split by concern and no compile-time appearance changes. The Settings application edits the same schema/API rather than owning a competing preference database. |
| Settings | Preserve the existing Settings application. It edits typed user configuration and calls versioned compositor/session APIs for runtime-only changes. | Keeps the requested settings entry point. The application’s source was not present in the visible workspace listing, so the exact adapter must be mapped before implementation. |
| Vitrine | Preserve Vitrine as a normal Wayland application. | xdg-shell, activation, app metadata and compositor decoration support avoid a rewrite. A glass request can be added only if Vitrine’s toolkit and surface model need it. Its source was not available for a source-level integration audit. |

## Language trade-offs

Rust is selected for the compositor because Smithay is the most suitable maintained library foundation for this new server, and protocol/state boundaries benefit from typed ownership. It is not selected as a blanket rule for the desktop. OpenGL ES/GLSL is selected for the compositor render path because that is the renderer Smithay exposes and can share with output composition. C++/QML is selected for the shell because Qt Quick offers a mature retained scene graph and declarative geometry/animation model, while Quickshell supplies shell-oriented Wayland plumbing. Protocols and D-Bus keep the two processes independent. Settings and Vitrine stay in their existing languages and toolkits.

## How the major parts fit

~~~mermaid
flowchart LR
  Settings[Existing Settings app] -->|D-Bus settings API and TOML| Session[Session configuration service]
  Session -->|validated snapshots and reload events| Comp[Smithay compositor]
  Session -->|QML config and state| Shell[Quickshell runtime plus QML shell]
  Vitrine[Existing Vitrine app] -->|xdg-shell and optional glass protocol| Comp
  Apps[Wayland applications] -->|xdg-shell, popups, dma-buf/shm| Comp
  Shell -->|layer-shell, xdg-popup, desktop role, glass protocol| Comp
  Comp -->|surface trees and scene order| Render[Compositor-owned GLES render graph]
  Render -->|actual backdrop capture, blur and optical composition| Output[DRM/KMS outputs]
~~~

The compositor imports client content into its scene. At each glass element it samples only the accumulated scene behind that element, evaluates one material profile and composites the surface. The shell supplies normal content and interaction state. It does not own another blur/refraction engine. The compositor publishes effective capabilities and reasons for any downgrade so the shell can adapt.

## Material and protocol design

The material engine models a screen-space glass surface from a bounded shape mask and an accumulated backdrop. A material names its blur profile, tint, luminance behavior, refraction strength, virtual thickness/curvature, optional dispersion, edge response, shadow and animation state. Refraction follows a refractive-index model and a shape normal but is kept within a screen-space displacement limit; it is a disciplined visual approximation rather than a full 3D ray tracer.

The native protocol selects named profiles and bounded regions. It does not expose GLSL/WGSL source, unrestricted parameters, GPU file descriptors or arbitrary compositor commands. Geometry starts with wl_region plus rounded-rectangle/capsule parameters and client alpha. High-complexity paths are considered only after the simple path is stable. The compositor clamps quality and optical parameters and can deny a material for power, accessibility or policy reasons.

## Reusable components

* **Smithay**, MIT: use upstream protocol, DRM/session, GLES and DMA-BUF abstractions. Keep the license notice in redistributed packages.
* **wayland-protocols specifications and bindings**, MIT-licensed: implement xdg-shell, xdg-decoration, ext-session-lock-v1, presentation feedback, fractional scale, color management and ext-background-effect-v1 from upstream specifications. Keep upstream semantics intact.
* **wlr-layer-shell XML**, with a separate embedded permissive grant and disclaimer: retain that exact notice when redistributing source/generated artifacts. The custom freeform role remains our own separately named protocol.
* **Qt Quick/QML**, LGPL-3.0 for the selected open-source modules: use supported public APIs and include module-specific notices. Do not select GPL-only Qt modules unless the shell license plan explicitly allows it.
* **Quickshell**, repository LGPL-3 plus separate GPL-licensed components: use as the shell host and audit each source module loaded or modified. If an essential integration module is GPL-only, license the shell executable compatibly; the compositor remains a separate binary with its own license.
* **Freedesktop D-Bus contracts**, including Desktop Notifications, StatusNotifierItem and MPRIS: implement the interfaces or reuse a service only after checking its source license. Their contracts leave the visual design to the shell.
* **bea4dev/liquid-glass-config-shojiwm**, requested during implementation: use its edge-lens, chromatic shift and tint behavior as a visual reference only. The repository has no license file and its package is private and coupled to ShojiWM's installed APIs, so it is not a dependency or source-code reuse candidate. The compositor material pass uses our own Smithay GLES implementation and shared TOML catalogue. [Repository](https://github.com/bea4dev/liquid-glass-config-shojiwm), [license audit](research/LICENSE_AUDIT.md).

Use HyprGlass, KWin glass, Lniri, Niri-glass and ziuus/liquid-glass as source-level research references. No shader from those projects is selected for immediate copying. This avoids tying the engine to another renderer and records GPL obligations before any future code reuse. Details are in the [license audit](research/LICENSE_AUDIT.md).

## Components to build

1. Compositor window policy for freeform windows, focus, workspaces, stacking, output assignment and custom desktop roles.
2. One output render graph with scene accumulation, damage-aware backdrop capture, multi-quality blur, geometry masks and optical material passes.
3. Server-side decoration renderer and consistent material IDs/state across xdg toplevel, popup, subsurface and shell roles.
4. essential-glass-v1 protocol, client bindings and a QML-facing Quickshell bridge.
5. Freeform shell configuration, design system, component library, dock, panels, launcher, overview, notifications, tray and widgets.
6. Versioned TOML schema, validator, reload service, Settings adapter and effective-state reporting.
7. Secure lock/greeter path, accessibility semantics, performance instrumentation and visual regression fixtures.

## Alternatives considered

| Architecture | Advantages | Why it was not selected |
|---|---|---|
| Patch Niri with Lniri/Niri-glass | Fastest route to a live compositor scene and working Wayland behavior. Niri already has protocol, DRM, damage and render infrastructure. | Existing scroll-tiling and workspace policies remain the base; glass source is tied to Niri internals, GPL-3.0-or-later and revision-sensitive. A long-lived patch set would own both desktop behavior and effect integration. |
| Use Hyprland plus HyprGlass | Existing floating window model, OpenGL scene capture, a BSD-3 glass plugin and useful protocol/shader work. | Plugin hooks and private renderer interfaces do not provide a stable cross-surface product API; popup, layer and subsurface support depends on hook coverage. A plugin cannot define all window lifecycle and shell roles the desktop requires. |
| Use KWin and its glass effect | Mature compositor, decoration integration and real scene sampling. | KWin effect and shell architecture are KDE-specific; adapting its render and configuration APIs into a distinct desktop would be a deep product fork with GPL requirements. |
| Smithay custom compositor | Full ownership of scene order, window shape, decorations, surface policy and material integration; MIT core library. | Highest development cost. Selected because the actual differentiator is the complete compositor/rendering model, not an available theme. |
| Iced plus iced_exwlshell for shell | Rust UI and renderer, MIT licenses, layer-shell/session-lock adapter. | Popup and tooltip design is openly incomplete in the adapter’s own README. It is not the best foundation for a desktop where floating menus and popovers are core surfaces. |

## Risks and mitigation

| Risk | Mitigation |
|---|---|
| New compositor scope is too large | Prove actual scene capture in the first vertical slice. Keep upstream Wayland semantics and use Smithay for protocol/backend infrastructure. Add shell breadth only after the glass window/menu/popup/dock milestone. |
| GPU cost or damage bugs | Start with bounded capture regions, no readback and blur-only Balanced defaults. Instrument frame times and capture area. Test move/resize, overlapping surfaces and multi-output transforms before adding expensive dispersion. |
| Third-party app inconsistency | Support standard blur, alpha composition and conservative compositor decoration defaults. Ship a toolkit binding and documentation. Do not promise custom internal widget geometry for apps that do not opt in. |
| Quickshell licensing or upstream API changes | Pin a reviewed release, keep the bridge narrow, audit source files separately, preserve notices, and isolate the compositor behind protocol boundaries. |
| Secure lock or greeter leakage | Implement ext-session-lock semantics first; clear unlocked capture caches and verify no unlocked frame is presented after lock. Treat the pre-session greeter/PAM handoff as its own reviewed milestone. |
| Settings/Vitrine integration assumptions are wrong | Map their real source, licenses and APIs before building adapters. Keep their executables and app behavior as clients; do not rewrite either from this blueprint. |
| Missing foundation information | The prompt did not include the referenced foundation report. The visible root manifest names app and desktop members whose folders were not visible. Reconcile this state before implementation without deriving decisions from unavailable files. |

## Decision consequences

The desktop accepts a custom compositor and the cost of maintaining its policy and output path. It gains control over every managed surface, one source of truth for glass, and freedom from theme-only styling. Settings and Vitrine remain independent applications. The shell can be reconfigured without rebuilding the compositor, and third-party applications gain glass by adopting an open, declarative protocol rather than implementing a private optical renderer.
