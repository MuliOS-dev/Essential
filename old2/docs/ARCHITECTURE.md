# Desktop architecture proposal

## Purpose and constraints

This architecture gives the desktop complete freedom over surface geometry and placement while preserving a small number of stable subsystem boundaries. The compositor owns the actual output scene and glass rendering. The shell owns visual composition and interaction. Settings owns user-facing preferences. Vitrine remains an application client.

The target shell is Qt Quick/QML with a Quickshell runtime and a declarative material protocol. Phase 1 currently implements the Smithay compositor and shared GLES glass path; the existing Settings app has been brought into the workspace and connected to its appearance file. Source facts and alternatives are recorded in the [decision](ARCHITECTURE_DECISION.md), [compositor research](research/COMPOSITOR_COMPARISON.md), [glass research](research/GLASS_ENGINE_RESEARCH.md) and [UI comparison](research/UI_TOOLKIT_COMPARISON.md).

## System topology

~~~mermaid
flowchart TB
  Settings[Existing Settings application] -->|typed config API| Config[Session configuration service]
  Config -->|validated snapshots and runtime requests| Compositor
  Config -->|appearance tokens and QML state| Shell[Quickshell host and QML shell]
  Vitrine[Existing Vitrine app] -->|xdg-shell client| Compositor
  Apps[Third-party Wayland clients] -->|buffers, popup and app metadata| Compositor
  Shell -->|layer, popup, shell and glass protocols| Compositor
  Shell -->|D-Bus notification, tray and media services| Services[Session services]
  Compositor -->|output scene and input events| Hardware[DRM/KMS, libinput, logind]
  Compositor -->|capability and state events| Shell
  Services -->|events and actions| Shell
~~~

Across each boundary, use documented versioned APIs. Rust and C++/QML can evolve independently because the public contracts are Wayland, D-Bus and config schema rather than shared language-specific internal crates.

## A. Compositor

### Responsibilities

The compositor is a new Smithay-based Wayland server responsible for:

* Client and surface lifecycle, xdg-shell, xdg-popup, subsurfaces and surface commits.
* Window focus, stacking, workspace and output policy, positioning, resizing and animation of surface trees.
* Server-side window decorations, hit testing, popup grabs, input routing and cursor state.
* DRM/KMS outputs, modes, transforms, scale, presentation and frame scheduling.
* Layer-shell surfaces, lock surfaces and the privileged desktop-surface role for freeform panels/docks.
* Importing client wl_shm and dma-buf buffers, tracking damage and routing output-scoped render work.
* Backdrop capture and glass composition in its scene renderer.

### Surface roles and freedom

Support standard roles first: xdg toplevels for application windows, xdg popups for transient menus/dialogs, layer-shell for edge-bound panels and background/overlay surfaces, and ext-session-lock for locking. Layer-shell intentionally models output anchors and exclusive zones. It is not the full freeform panel API.

Add an essential-desktop-surface-v1 role for shell-owned surfaces that can float, detach, move, resize, dock, hide, attach to another panel or become a normal window. It can express output/workspace affinity, stacking class, input policy and reserved geometry. Shell menus and popovers can use a transient parent and dismissal/grab semantics while choosing a free position and animating independently. Ordinary application xdg_popup behavior remains standards-compliant. The role must not be a generic application privilege. Grant it only on an explicitly authenticated shell session channel or compositor-approved security context; do not identify a trusted shell by process name alone.

All roles enter one internal surface-tree and render-element model. A popup, subsurface and decoration do not take a separate glass path. Input regions, opaque regions, damage and material geometry use the same output transform and scale rules.

## B. Unified rendering and glass engine

### GPU ownership

Each active compositor renderer owns the EGL context and the GL texture/renderbuffer resources for its output GPU. Smithay’s GLES renderer imports supported dma-bufs, and wl_shm remains a compatibility path. The compositor does not request pixel readback for ordinary glass. The Qt shell renders normal client buffers with its own client-side graphics context; it shares intent through protocols, not compositor textures.

Multi-GPU output uses Smithay’s renderer/back-end support where formats permit. If a buffer cannot be imported on an output GPU, the compositor uses a documented fallback path and reports the limitation. No app or shell widget depends on a vendor-private GPU handle.

### Render graph

~~~mermaid
flowchart LR
  Surface[Imported client surfaces] --> Order[Per-output scene order]
  Decoration[Compositor decoration elements] --> Order
  Wallpaper[Wallpaper/background layer] --> Order
  Order --> Scene[Accumulated scene texture]
  Scene --> Capture[Bounded backdrop region]
  Capture --> Blur[Cached blur pyramid]
  Profile[Material profile and shape mask] --> Effect[Glass shader pass]
  Blur --> Effect
  Capture --> Effect
  Effect --> Composite[Composite glass and foreground surface]
  Composite --> Scene
  Scene --> Damage[Output damage and presentation]
~~~

The accumulated scene texture represents the actual pixels already drawn behind the current glass surface. Copy or resolve only the relevant region plus effect padding. An effect samples a source texture different from its current output target, preventing framebuffer feedback. When multiple glass objects overlap, the upper object can sample lower glass after the lower pass has completed.

### Render components

1. **Scene accumulation:** establish deterministic order for wallpaper, normal windows, decorations, layer surfaces, popups, widgets and cursor planes.
2. **Capture service:** calculate output-local bounds, clip to output and visible scene, expand by blur/refraction support, and maintain per-output cached regions.
3. **Blur pipeline:** downsample and filter scene regions at a small set of radii; reuse lower-frequency levels for material profiles.
4. **Shape stage:** evaluate rounded-rectangle/capsule SDFs or client alpha masks. Keep physical pixels and logical coordinates explicit.
5. **Optical stage:** use the backdrop texture and bounded shape normals to calculate subtle refraction, optional wavelength shifts, Fresnel edge response, highlights and tint.
6. **Composite stage:** blend client content over the glass. The shape mask clips glass and edge terms so arbitrary alpha geometry does not create rectangular corners.
7. **Damage and scheduling:** invalidate old/new bounds plus filter/displacement margins. Schedule effect frames only when surface, source damage or animation state changes.

### Resource and synchronization rules

* Render the compositor scene with no CPU staging copy unless a format or GPU fallback requires one.
* Import application dma-bufs through supported formats/modifiers; retain buffers until the renderer’s texture lifetime permits release.
* Avoid a full output copy for a small card or tooltip.
* Damage in any source region invalidates overlapping capture tiles and their expanded blur neighborhoods.
* Moving a surface invalidates both previous and current effect bounds.
* A popup changing output, scale, transform or occlusion invalidates its capture cache.
* Keep per-output transforms and color state available to the material shader; profile caches by output and color description.
* Do not rely on direct scanout while a visible effect requires scene composition. Resume direct scanout when effect surfaces are hidden and no other composition feature blocks it.

### Material system

Material files define parameters, not shader code. A material profile contains shape behavior, blur radius, tint, luminance behavior, refraction strength, virtual thickness/curvature, optional dispersion, edge response, inner shadow, animation states, default quality tier and accessibility fallback. The compositor validates and clamps values.

Base material profiles are named by intent: clear-surface, frosted-panel, compact-popover, notification-card and focused-control. Component themes refer to these names and can override a limited safe set of parameters. Applications can request supported profile identifiers; the compositor remains free to downgrade them.

Default visual balance is mostly clear glass, restrained blur and tint, weak or disabled dispersion, low refraction, soft highlight, readable text and shadows that match the light direction. Avoid applying maximum blur, dispersion, bevel and noise at once. Reduced-motion, high-contrast and battery-saver modes must be first-class states rather than last-minute shader toggles.

### Performance tiers

The economy tier uses lower blur resolution, cached tiles, no chromatic dispersion and a tight refraction bound. Balanced is the default, with a modest blur pyramid and basic edge treatment. High may enable finer blur, weak dispersion and refined specular highlights when output frame time supports it. The material profile cannot exceed the active tier.

Measure by output resolution, refresh, scale, number/area of glass regions, overlap count and GPU. Record CPU/GPU p50, p95 and p99 frame time; capture area; cache hit ratio; shader pass count; and missed presentations. No performance number is assumed from a demo repository.

## C. Desktop shell

The Quickshell/QML shell runs as a regular Wayland client. The compositor grants the desktop-surface role through a trusted session channel; normal application clients can still request bounded glass materials without gaining shell privileges. It owns visual layout and shell interaction:

* Dock, movable panels, app launcher, workspace overview, desktop surfaces and widgets.
* Notification service and visual cards.
* Quick settings, system tray host, media/audio/network/brightness controls.
* Menus, context menus, popovers, dropdowns and tooltips.
* Lock screen and greeter presentation.
* Wallpaper selection, per-output crop and transitions.
* Session startup, application discovery, activation and focus requests.

The shell arranges components in QML and uses the compositor material catalogue. Shell content remains normal Qt Quick foreground content; glass is produced by the compositor underneath/around the surface.

### Standard service contracts

Implement session-level contracts through D-Bus where they are designed for services: org.freedesktop.Notifications for passive notifications, StatusNotifierItem/Watcher/Host for tray entries, and MPRIS for media controls. Do not invent Wayland roles for these service APIs. The shell is free to present the data in any visual arrangement.

## D. UI toolkit and cross-application glass

Qt Quick supplies the shell’s retained scene graph and QML components. Quickshell supplies shell surface and service plumbing. A small extension exposes:

* GlassSurface with a named preset, region, shape and quality ceiling.
* DesktopPanel with output and workspace affinity, docking/float/hide transitions and interactivity.
* Accessible material controls that preserve semantic role and focus.
* Capability responses indicating whether blur, refraction, alpha masks, output profiles and quality tiers are supported.

Each independently-materialized surface uses a separate wl_surface/subsurface or a bounded surface-local material region. A third-party Qt, GTK or other toolkit can use standard background blur where available and add our protocol later. Opaque legacy client pixels remain the application’s content; the compositor cannot arbitrarily reshape an opaque app interior without changing what the app draws.

## E. Configuration and appearance

Use schema-versioned TOML files split by concern. A typed config service validates files, reports path-aware errors, publishes an effective configuration snapshot and sends reload events. Material changes, color changes, layouts and animation durations can reload live. Hardware output modes, secure lock policy and protocol version changes may require session restart.

Proposed user configuration:

The user root is $XDG_CONFIG_HOME/essential (normally ~/.config/essential). Packaged defaults and theme bundles live under the system data directory, with optional administrator policy kept separate from user files. Users can select a packaged theme and override its tokens without copying or editing the system theme.

* appearance/base.toml: color roles, typography, icon/theme names and contrast policy.
* appearance/materials/*.toml: individual named materials with validated numeric ranges.
* appearance/components/*.toml: component-to-material mappings and component behavior.
* layout/dock.toml, layout/panels.toml, layout/workspaces.toml: geometry and output affinity.
* window-rules/*.toml: app matching, decoration choice and safe glass opt-in.
* motion/animations.toml: durations, easing, spring stiffness/damping and reduced-motion behavior.
* accessibility/accessibility.toml: focus, scale, contrast, keyboard and animation preferences.
* outputs/*.toml: per-output scale, wallpaper crop, quality cap and overrides.

Resolution order is schema defaults, packaged theme, user base configuration, per-component override, then per-output override. User overrides cannot silently replace a material’s identifier or bypass compositor clamping. The Settings app edits and previews this structure through the config service and receives validation errors before writing.

Version migrations are explicit and preserve unknown optional keys where safe. Publish a machine-readable schema and generated human reference. Watch files atomically, validate a complete snapshot before swap, and keep the previous valid snapshot if reload fails.

## F. Settings integration

Keep the existing Settings application as the one settings UI. The current implementation uses the modular Iced Settings base and writes the shared appearance model atomically. Global appearance values and optional `component_materials` overrides live in `~/.config/essential-de/appearance.toml`; an absent component key inherits the global material preset. Active overrides address the compositor's window, menu, popup and dock profiles. The compositor watches that same file and applies valid changes live through its one GLES glass engine. The future typed D-Bus settings service will handle broader user-level changes and runtime state the config file alone cannot represent. The target service exposes:

For example, the user can keep a global liquid material, then make the menu frosted and the dock clearer:

```toml
material = "liquid"

[component_materials]
menu = "frosted"
dock = "clear"
```

* GetEffectiveState, including capability/quality downgrades.
* ValidateCandidate, returning file/key-level errors.
* ApplyAppearance, ApplyLayout, ApplyAccessibility and ApplyMotion operations.
* SubscribeState, for display changes, compositor capabilities and live config updates.

Settings does not communicate with a shader, write compositor internals or directly manipulate Wayland output state. The adapter translates UI values to shared schema enums and bounded values.

The typed D-Bus API above remains a proposed adapter contract. Current Settings appearance changes use the shared file watcher; layout, output and capability-adjustment APIs remain future work.

## G. Vitrine integration

Keep Vitrine as a normal application client. It launches through the app/session service and uses standard xdg-shell for windows, popups, decorations, activation and multi-monitor placement. The shell’s launcher and overview may discover Vitrine through its desktop entry and application ID; this does not change Vitrine into part of the shell.

If Vitrine needs custom glass inside its own content, expose the client binding in its existing toolkit and use a named profile. It may also use the standard blur request. No Vitrine rewrite is part of this architecture. Its source and toolkit were not available for a direct integration audit.

## Protocol set

Use established protocol roles and services where they match the job:

* xdg-shell for application toplevels, xdg-popup menus and dialogs.
* xdg-decoration for server/client decoration negotiation.
* wlr-layer-shell for anchored desktop layers and exclusive zones.
* ext-session-lock-v1 for secure session lock.
* ext-background-effect-v1 for portable blur regions only.
* presentation-time, fractional scale, viewporter, explicit synchronization and color management as supported by pinned wayland-protocols versions and target clients.
* pointer constraints, relative pointer, tablet and pointer gesture protocols for input features.
* D-Bus Desktop Notifications, StatusNotifierItem and MPRIS for session services.
* essential-glass-v1 for named materials and bounded regions.
* essential-desktop-surface-v1 for installed shell-owned freeform panels and widgets.

The new protocols need versioning, capability negotiation, safe defaults, bounded requests and clear no-support behavior. Standard clients continue to function as ordinary Wayland clients.

## Lock screen, greeter and privacy

Lock through ext-session-lock-v1. The compositor stops normal client rendering and input, presents an opaque locked frame or lock surface on every output, and only then reports the session locked. On lock transition, discard scene captures and backdrop caches created from the unlocked desktop. Lock content may show glass only against lock-screen-owned content.

The greeter should run in a restricted mode of the same compositor renderer so its UI can use the same design system and material system. This is a proposed system-session integration, not an already verified greetd feature. Its PAM authentication and seat/session handoff must be designed and security-tested independently; never share unlocked scene capture caches into the greeter or lock state.

## Input, accessibility and multi-monitor

Smithay/libinput routes pointer, keyboard, touch and tablet input. The compositor controls hit testing and surface grabs. The shell manages QML focus, keyboard navigation, shortcuts and gestural controls. Use output presentation feedback for animation pacing. Maintain independent per-output capture and color state, account for transform/scale changes, and sample only inside the output’s valid scene bounds.

Shell widgets expose semantic names, roles, values and actions to Qt accessibility APIs/AT-SPI. Compositor-managed windows expose focus, activation and role state. Reduced motion disables springing and long transitions. High contrast can reduce or disable glass when it harms legibility.

## Dependency direction

1. Wayland standard and Essential protocol definitions are the external boundary.
2. Compositor policy and render engine depend on Smithay and shared config/material schema.
3. Shell consumes protocol bindings, config schema and D-Bus services. It does not depend on compositor Rust internals.
4. Settings consumes the config service and public runtime API; it does not depend on shell implementation.
5. Vitrine and other applications use standard Wayland, optional glass bindings and ordinary desktop services.
6. Themes supply data and assets only; they do not supply executable shaders.

The detailed crate/module map is in [the project structure proposal](PROJECT_STRUCTURE.md).
