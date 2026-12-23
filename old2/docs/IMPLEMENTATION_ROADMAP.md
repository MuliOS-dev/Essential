# Implementation roadmap

This roadmap starts with scene capture and the shared glass path. It does not begin by building a broad generic shell. Each phase has a review gate; later shell breadth depends on the compositor’s material milestone.

## Phase 0.2 — Architecture and research sign-off

**Objective:** agree on the system boundaries before implementation.

**Deliverables:** source-reviewed candidate comparison, glass engine report, toolkit comparison, license audit, architecture proposal, project structure, implementation roadmap and decisive architecture record.

**Dependencies:** this research phase only.

**Modules affected:** documentation only.

**Tests and evidence:** no runtime tests in this phase. Verify every architecture-critical statement against a source file, official protocol text or current project manifest. Reconcile the missing foundation report and the workspace manifest/source-tree discrepancy before Phase 1.

**Visual acceptance:** not applicable.

**Performance acceptance:** not applicable.

**Completion gate:** the coordinator can explain GPU ownership, surface/material flow, protocol roles, config ownership, licensing and the first vertical slice. No implementation starts before this gate.

## Phase 1 — Compositor and glass vertical slice

**Objective:** prove actual backdrop sampling and shared material semantics on a real application surface before broad shell work.

**Deliverables:**

* Minimal Smithay compositor output path using one GLES/EGL renderer.
* One xdg-shell application window with compositor-rendered glass decoration.
* One floating glass xdg_popup menu.
* One independently configured glass popup or utility surface.
* One dock surface with a third material profile.
* An initial essential-glass-v1 protocol and client binding for material ID, safe region/shape and quality ceiling.
* Bounded scene capture, blur path, basic SDF/alpha geometry, damage invalidation and frame-time instrumentation.
* A tiny declarative configuration set for the three material instances.

**Dependencies:** Phase 0.2 gate; pinned Smithay and protocol revisions. A nested Winit output is acceptable for rapid visual development, but the compositor must own and compose the client scene itself.

**Files or modules affected:** crates/compositor state, xdg surfaces, popup and output path; crates/glass-render scene/capture/blur/geometry/material; crates/desktop-protocols; protocols/essential-glass-v1.xml; a small test client under tests/clients; first visual scenes and references.

**Planned tests:** protocol lifecycle and invalid-input tests; unit tests for surface-local to output coordinate transforms and damage bounds; deterministic scene capture for opaque/translucent windows; screenshot comparisons for menu, popup and dock; movement/resize tests with changing backdrops; GPU readback diagnostics proving no routine CPU capture.

**Visual acceptance:** the real app window, decoration, floating menu, popup and dock all render from the same material catalogue. Each samples the actual scene behind it. Moving and resizing the window updates blur and refraction without stale frames, square corners, self-sampling or visible copy seams. Overlapping glass surfaces composite in z-order.

**Performance acceptance:** identify tested GPU/output/scale; record the non-glass baseline and glass p50/p95/p99 frame times. At the selected default workload, steady-state presentation must fit the output interval at the target refresh rate. Use bounded capture regions and no normal CPU readback. Do not declare a GPU cost target until the baseline hardware matrix is defined.

**Completion gate:** all five first-milestone surfaces use the same compositor-owned renderer and named material system, with real backdrop sampling and correct movement/resize behavior.

## Phase 2 — Renderer, output and protocol hardening

**Objective:** make the vertical slice safe and correct across surface trees, outputs, color state and client fallback.

**Deliverables:** complete damage/cache lifecycle; blur quality tiers; color-aware material state; fractional scale and transform handling; DMA-BUF import path; xdg-popup/subsurface integration; ext-background-effect-v1 blur support; protocol capability reporting; compositor-side decorations and fallback behavior.

**Dependencies:** Phase 1 gate.

**Files or modules affected:** crates/glass-render cache/damage/profiling and shaders; compositor outputs/surfaces/decoration; protocol bindings; client test fixtures; packaging license manifest.

**Planned tests:** concurrent surface commits; popup dismissal and reposition; nested subsurfaces; output unplug/replug; mixed scale/transform and color descriptions; dma-buf import failures; format/modifier fallback; blur-region clipping; lock-style cache purge; invalid protocol versions and oversized geometry requests.

**Visual acceptance:** rounded and irregular alpha masks remain clean at fractional scale; blur remains inside shape bounds; a glass object moving between outputs uses correct scale/color and backdrop; wallpaper and windows do not show seams at output boundaries.

**Performance acceptance:** measure capture-area ratio, effect-pass count, cache reuse, damage-to-frame latency and missed frames across each output tier. Small surfaces must not force a full-output capture. Economy tier must reduce GPU work under the same test scenes and preserve readable text.

**Completion gate:** protocol and render behavior are deterministic under invalidation, resize, overlap, output changes and fallback. A no-glass client path retains normal Wayland behavior.

## Phase 3 — Freeform shell foundation and design system

**Objective:** provide a cohesive but unconstrained shell using the compositor’s stable surface and material APIs.

**Deliverables:** Quickshell/QML bridge; shared QML design tokens; glass container/button/toggle/slider/menu/popover/tooltip/dialog/card/navigation primitives; essential-desktop-surface-v1 shell role; first dock, panel, launcher and overview; app catalog and activation; session notification and StatusNotifier hosting.

**Dependencies:** Phase 2 gate and reviewed Quickshell/Qt source/license pin.

**Files or modules affected:** shell/essential-shell, shell QML components/surfaces, protocol XML and bindings, session-service app catalog and D-Bus service modules, config schema for shell layouts/materials.

**Planned tests:** protocol permission tests for the shell role; QML component tests; accessible keyboard flow; launcher discovery/activation; notification replacement/action/timeout; tray watcher registration; multi-output panel/dock lifecycle; live config validation and reload.

**Visual acceptance:** dock, panels, launcher, overview, menus and notifications look like one system while allowing different shapes and materials. A panel can float, resize, dock, hide, detach and return to a window without changing the material API. Independent glass surfaces can overlap and animate.

**Performance acceptance:** shell input remains responsive while compositor effects are active. QML frame pacing follows output presentation; no shell-side backdrop screenshot loop is introduced. Record shell and compositor frame costs separately.

**Completion gate:** every shell surface uses shared tokens/material IDs and documented protocols. Shell layout remains data-driven; adding a panel does not add a new compositor renderer.

## Phase 4 — Settings, Vitrine and application integration

**Objective:** connect the new desktop to the required existing applications and make appearance fully editable without recompiling.

**Deliverables:** validated split TOML schema, generated config reference, schema migration path, reload service, Settings adapter, Vitrine launch/activation integration, optional glass SDK binding, desktop-entry/app metadata integration and theme packaging.

**Dependencies:** Phase 3 gate; actual Settings and Vitrine source, build and license audit. Reconcile their paths and current APIs before changes.

**Files or modules affected:** crates/desktop-config; crates/session-service settings API; config schema/defaults/migrations; apps/settings adapter only; apps/vitrine desktop integration only; protocol/client bindings and documentation.

**Planned tests:** invalid/unknown-key handling; config migration; atomic reload and rollback on invalid snapshot; Settings preview/apply/effective-state flow; Vitrine launch, activation, resize, decoration and multi-monitor behavior; optional glass opt-in and clean fallback.

**Visual acceptance:** users can change materials, colors, blur, refraction, geometry, animation, dock/panel positions, typography, icons and component themes in Settings; changes preview and reload live where supported. Vitrine appears and behaves as an ordinary app.

**Performance acceptance:** config reload does not trigger a full scene rebuild when only appearance data changes. Theme switch frame-time impact and shader compilation/stutter are measured; compile/cache shader variants outside interactive critical frames where practical.

**Completion gate:** Settings remains the one settings app, Vitrine remains the existing application, and all visual settings use the shared schema/runtime API.

## Phase 5 — Accessibility, lock/greeter and multi-monitor completeness

**Objective:** finish secure and inclusive desktop-wide behavior.

**Deliverables:** ext-session-lock-v1 support; compositor cache purge and opaque transition; lock UI; restricted greeter mode and documented PAM/seat handoff; reduced-motion and high-contrast modes; AT-SPI/QML semantics; touch/tablet/gesture support; per-output wallpaper and material overrides.

**Dependencies:** Phase 4 gate; explicit review of the authentication/session boundary.

**Files or modules affected:** compositor session_lock/input/outputs, shell lock/greeter/accessibility modules, session-service authentication integration, config accessibility/output schema, protocol tests and test fixtures.

**Planned tests:** lock-frame presentation ordering; unlocked scene not visible after lock; lock-client disconnect remains locked; authentication success/failure; greeter-to-session handoff; screen reader names/roles/actions; keyboard-only navigation; reduced motion; high contrast; output add/remove and mixed-scale gestures.

**Visual acceptance:** lock and greeter use the same material catalogue and type/color system. Lock content samples only lock-owned scene content. Motion, focus, contrast and keyboard paths remain clear when effects are reduced or disabled.

**Performance acceptance:** lock transition presents an opaque locked frame on every output within the compositor’s secure presentation flow. Per-output glass stays within refresh interval under the tested hardware matrix; accessibility modes add no unnecessary effect passes.

**Completion gate:** the security transition and accessibility paths pass the dedicated acceptance review. No capture cache or client input from the unlocked session leaks into lock/greeter state.

## Phase 6 — Reliability and distribution

**Objective:** stabilize daily use and deliver maintainable packages.

**Deliverables:** crash recovery, diagnostics, user-facing capability reporting, packaging for supported distributions, service/session definitions, license notices, upgrade/migration docs and visual/performance regression CI.

**Dependencies:** previous gates and supported hardware definition.

**Files or modules affected:** packaging, tests, docs, licenses, release configuration and compositor/shell error reporting.

**Planned tests:** protocol compatibility matrix; session restart/recovery; suspend/resume; GPU reset/fallback; package install/remove/upgrade; license notice checks; visual scenes on reference hardware; repeated lock/output transitions.

**Visual acceptance:** reference screenshots show stable geometry, color and material behavior across supported GPUs, scale factors, output refresh rates and themes. No feature silently falls back to a rectangular blur if its shape contract fails.

**Performance acceptance:** publish target hardware and measured frame-time distributions. Regressions are reported against saved baselines, with budget tied to each output refresh interval. No unsupported performance claim is made for untested hardware.

**Completion gate:** users can install, launch, configure, update and recover the desktop; package contents include all required protocol, Qt, Quickshell and third-party notices.

## Roadmap guardrails

* Phase 1 is the central risk test. Do not build weeks of generic shell surface area before it passes.
* Never accept visual mockups as evidence that a component samples the actual compositor scene.
* Every material feature must have a fallback, measured cost and accessibility behavior.
* Do not copy external shaders until the exact file license and source revision are in the provenance record.
* Keep any test/probe code out of the production surface path.
* Do not build an ISO or kernel as part of this roadmap.

## Phase 1 implementation status

The current vertical slice is in active development and has not passed the completion gate.

Implemented in the clean workspace:

* A Smithay nested Winit compositor and GLES scene renderer own the Wayland scene.
* The compositor still supports top-level, xdg_popup and layer-surface material requests through one `essential-glass-v1` binding and one material catalogue.
* `shell/essential-shell` creates a transparent Background desktop layer with installed `.desktop` launchers, a Top dock surface using the `dock` material, and a Top Start-menu surface using the `floating-menu` material. Surface content and material are separate, so the compositor renders the material from the accumulated scene and then composites the shell content.
* The desktop shows PNG and SVG icons resolved from installed desktop entries and draws a letter badge when an entry has no resolvable icon. No decorative placeholder icons are drawn.
* Desktop launchers open on a double-click. Dock and Start-menu launchers open on a single click. The dock opens its own Start menu, which follows the old sidebar and two-column launcher design, lists the installed launchers, searches with keyboard input, is positioned relative to the dock and closes on outside desktop clicks.
* The dock follows the old design with the Essential logo, app icons that grow on hover, a hover name pill, Wi-Fi and sound controls and a clock. It can be dragged freely and stays free when dropped away from edges; it snaps to a side near an edge and turns into the Dot near a corner. Edge, orientation, Dot mode and position are persisted in `$XDG_CONFIG_HOME/essential/shell.toml`. Right-clicking the logo toggles the Dot and left-clicking the Dot expands it. The Start menu can be dragged freely while open. On output resize the compositor reconfigures the desktop and dock layers, clamps the dock and shell buffers.
* The compositor renders the desktop icon layer below all windows. Desktop icons stay in the scene behind windows, so clear or glass windows can show them while opaque windows cover them. Each window can move independently by its top strip, resize from its bottom-right corner and raise on click. The displayed materials use lower `distortion-depth` on the dock and floating menu; the appearance Shine setting drives the catalogue `edge-light` base, the shader masks rim light over rounded corners, and masked colour is premultiplied so corners stay clean.
* The scene currently uses a two-stage downsample/upsample blur over a per-surface padded effect region, an SDF rounded-rectangle lens pass, adjustable RGB separation and configured tint/edge light. The accumulated scene and ping-pong textures remain compositor-owned. Popup and layer-surface hit testing is wired into the nested compositor pointer focus path.

The latest nested Niri → Essential Winit frames confirm wallpaper sampling, blur and edge distortion on the dock and Start menu, the old-style Start menu with sidebar and search filtering, clean rounded glass corners without light patches, letter-badge fallbacks for missing icons, and two real Wayland application windows above the desktop icon layer with desktop icons still visible through their clear areas. Synthetic pointer events fed through the compositor's own pointer handlers confirmed free dock dragging, snapping to the left side, free Start menu dragging, and moving one window while the other stays in place. Earlier checks covered desktop single-click rejection, double-click launch, top/bottom/right dock layouts and Dot mode; window resize and corner Dot dragging were not re-exercised in the latest check. A live appearance reload test started from the legacy `appearance.toml`, then rewrote it with a dark warm tint, lower transparency, zero blur and dispersion, small corner radius, global smoked preset and a dock clear override: the compositor logged the reload without warnings and the dock changed live while its rounded corners stayed clean.

The phase gate remains open. This visual check used the nested Winit output and is not a hardware performance benchmark. Scene and ping-pong textures are still full-output allocations, and large glass surfaces can expand the processed region to most of an output; reusable capture caching and frame-time instrumentation remain open. The protocol is still an initial material/radius interface; shape-region and quality-capability negotiation remain open.

## Settings groundwork

The modular Settings app and its shared appearance model are now workspace members. The app keeps its existing pages and saves appearance changes atomically. The compositor watches the same user appearance file and maps material, radius, blur, refraction, dispersion, tint, shine and quality presets into its named profiles. Settings can override the material preset independently for the current window, menu, popup and dock profiles; clearing an override returns that surface to the global preset. The Settings compositor page detects the live `essential-glass-v1` Wayland global. The live inotify reload path was rechecked with a temporary current-schema file while leaving the glass material unchanged. The workspace's existing `/root/.config/essential-de/appearance.toml` uses the older schema (`mode = "auto"`, RGB accent array and `reduced_*` keys); the shared loader now accepts those aliases and maps them into the current fields, and Settings writes the current schema on the next save. Per-component numeric effect overrides, preview/apply state and the full split configuration service remain Phase 4 work.
