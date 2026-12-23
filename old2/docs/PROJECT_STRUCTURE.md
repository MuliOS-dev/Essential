# Project structure and target layout

The tree below remains the target layout for the full desktop. The current implementation snapshot is listed first so the proposal does not imply that planned shell and service directories already exist.

## Current implementation snapshot

The active Cargo workspace contains `compositor`, `glass/glass-client`, `shell/essential-shell`, `appearance/essential-appearance` and `apps/settings`. `apps/settings` uses the modular Settings and shared appearance model from the user-authorized base.

`shell/essential-shell` is a Rust Wayland client. It creates a transparent Background desktop layer with installed `.desktop` launchers, a Top dock layer using the `dock` material, and a Top Start-menu layer using the `floating-menu` material. It resolves installed PNG and SVG icons and draws a letter badge for entries without a resolvable icon. The Start menu follows the old design: a left sidebar with Settings, Wi-Fi, sound and power, a search field with keyboard input, and a two-column launcher grid. The dock follows the old design with the Essential logo, real app icons that grow on hover, a hover name pill, Wi-Fi and sound controls, and a clock. The dock can be dragged freely and stays where it is dropped; it snaps to the left, right, top or bottom side only when dropped near that edge, and near a corner it collapses into the Dot. Right-clicking the logo also toggles the Dot and left-clicking the Dot expands it. Edge, orientation, Dot mode and dock position are saved in `$XDG_CONFIG_HOME/essential/shell.toml` (normally `~/.config/essential/shell.toml`). The Start menu opens relative to the dock, closes on outside desktop clicks and can be dragged freely while open. The compositor renders the desktop layer below all windows, so desktop icons stay in the scene behind windows: opaque windows cover them, while clear or glass windows can show them through their backdrop. Each window moves independently by its top strip, resizes from its bottom-right corner, raises on click, and the compositor reconfigures the desktop and dock when the output size changes.

Settings writes the shared appearance TOML atomically. The compositor watches that same file with inotify and updates named material parameters on its render thread; the glass material is linked live to transparency, blur, blur radius, shine, refraction, dispersion, surface tint, theme mode, corner radius, quality, reduce switches, the global material preset and per-role preset overrides. Shine drives a straight-edge rim highlight while the shader masks the rounded corner regions, so corners stay unlit. Older `essential-de` appearance files with `mode = "auto"`, an RGB accent array and `reduced_*` keys load through compatibility aliases and convert to the current fields on the next save. Settings detects the compositor by binding `essential-glass-v1`. Layout, per-component effect values, preview/apply state and the future versioned split config service remain planned work.

## Target repository tree

## Repository tree

~~~text
essential-desktop/
├── Cargo.toml
├── Cargo.lock
├── CMakeLists.txt
├── LICENSES/
│   ├── project-license.txt
│   ├── third-party-notices.md
│   └── qt-and-quickshell.md
├── protocols/
│   ├── essential-glass-v1.xml
│   ├── essential-desktop-surface-v1.xml
│   ├── essential-settings-v1.xml
│   └── README.md
├── crates/
│   ├── compositor/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── main.rs
│   │       ├── state.rs
│   │       ├── wayland/
│   │       ├── surfaces/
│   │       ├── windows/
│   │       ├── workspaces/
│   │       ├── input/
│   │       ├── outputs/
│   │       ├── session_lock/
│   │       ├── shell_roles/
│   │       ├── damage.rs
│   │       └── ipc.rs
│   ├── glass-render/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── renderer.rs
│   │       ├── scene.rs
│   │       ├── capture.rs
│   │       ├── blur.rs
│   │       ├── geometry.rs
│   │       ├── material.rs
│   │       ├── shaders/
│   │       ├── cache.rs
│   │       └── profiling.rs
│   ├── desktop-config/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── schema/
│   │       ├── loader.rs
│   │       ├── validation.rs
│   │       ├── migration.rs
│   │       └── effective.rs
│   ├── desktop-protocols/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── server.rs
│   │       └── client.rs
│   └── session-service/
│       ├── Cargo.toml
│       └── src/
│           ├── settings_api.rs
│           ├── app_catalog.rs
│           ├── notifications.rs
│           └── session.rs
├── shell/
│   ├── CMakeLists.txt
│   ├── essential-shell/
│   │   ├── src/
│   │   │   ├── glass_surface.cpp
│   │   │   ├── desktop_surface.cpp
│   │   │   ├── config_bridge.cpp
│   │   │   └── accessible_models.cpp
│   │   └── qml/
│   │       ├── Main.qml
│   │       ├── components/
│   │       │   ├── GlassSurface.qml
│   │       │   ├── GlassButton.qml
│   │       │   ├── GlassToggle.qml
│   │       │   ├── GlassSlider.qml
│   │       │   ├── GlassMenu.qml
│   │       │   ├── GlassPopover.qml
│   │       │   ├── GlassTooltip.qml
│   │       │   └── GlassDialog.qml
│   │       ├── surfaces/
│   │       │   ├── Dock.qml
│   │       │   ├── Panel.qml
│   │       │   ├── Launcher.qml
│   │       │   ├── Overview.qml
│   │       │   ├── Notifications.qml
│   │       │   ├── QuickSettings.qml
│   │       │   └── Widgets.qml
│   │       ├── lock/
│   │       └── greeter/
│   └── themes/
├── config/
│   ├── schema/
│   ├── defaults/
│   ├── examples/
│   └── migrations/
├── themes/
│   ├── essential-default/
│   │   ├── theme.toml
│   │   ├── appearance/
│   │   ├── materials/
│   │   ├── components/
│   │   ├── typography/
│   │   ├── icons/
│   │   └── wallpapers/
│   └── README.md
├── apps/
│   ├── settings/                 # Preserve the existing application
│   └── vitrine/                  # Preserve Vitrine as an application client
├── tests/
│   ├── protocol/
│   ├── compositor/
│   ├── clients/
│   ├── materials/
│   ├── visual/
│   │   ├── scenes/
│   │   ├── references/
│   │   └── capture-tools/
│   ├── performance/
│   └── accessibility/
├── packaging/
│   ├── sessions/
│   ├── systemd/
│   ├── dbus/
│   ├── desktop-files/
│   ├── arch/
│   ├── debian/
│   └── rpm/
└── docs/
    ├── ARCHITECTURE.md
    ├── ARCHITECTURE_DECISION.md
    ├── PROJECT_STRUCTURE.md
    ├── IMPLEMENTATION_ROADMAP.md
    └── research/
        ├── COMPOSITOR_COMPARISON.md
        ├── GLASS_ENGINE_RESEARCH.md
        ├── UI_TOOLKIT_COMPARISON.md
        └── LICENSE_AUDIT.md
~~~

## Major packages and responsibilities

| Package or module | Responsibility | Depends on | Public interface |
|---|---|---|---|
| crates/compositor | Smithay server, window lifecycle, scene order, decorations, input, outputs, lock state and shell roles. | Smithay, desktop-config, desktop-protocols, glass-render. | Wayland globals and surfaces; stable shell IPC; internal compositor state only. |
| crates/glass-render | One compositor-side scene renderer and material engine: backdrop capture, blur levels, SDF/alpha geometry, optical shading, damage invalidation, cache and profiling. | Smithay renderer API and material/config types. | Internal render-elements/material interface consumed by compositor. Do not expose renderer internals to the shell. |
| crates/desktop-config | Typed versioned TOML schema, defaults, migrations, validation, file watching and effective-state calculation. | Serde/TOML and schema generation. | Immutable validated snapshots and structured path/key errors. |
| crates/desktop-protocols | Generated server/client bindings for our versioned XML protocol definitions. | wayland-scanner/wayland-server/wayland-client. | Rust bindings; XML remains the language-neutral source of truth. |
| crates/session-service | Session-scoped D-Bus service for Settings requests, app catalog, notification integration and config-to-shell events. | desktop-config and D-Bus libraries. | Versioned D-Bus interfaces. It must not reach into GPU or private compositor state. |
| shell/essential-shell | Quickshell-hosted QML shell and its small C++ bridge for our protocol/client capabilities. | Qt Quick, selected Quickshell APIs, standard Wayland client protocols and session D-Bus. | QML component library and shell session process. Glass intent is protocol data. |
| shell/essential-shell/qml/components | Shared visual primitives for containers, buttons, toggles, sliders, menus, popovers, tooltips, dialogs and navigation. | QML theme tokens and GlassSurface bridge. | QML types with documented properties, states, accessibility and reduced-motion behavior. |
| shell/essential-shell/qml/surfaces | Dock, panels, launcher, overview, notification cards, quick settings and widgets. | Shared components, config models and shell protocols. | Shell surfaces and actions; no direct access to compositor renderer. |
| apps/settings | Existing Settings application, unchanged as the single settings UI. Add an adapter to the settings D-Bus API only after mapping the real app. | session-service and config schema/client API. | User-facing config editing and effective-state display. |
| apps/vitrine | Existing Vitrine application, kept as a normal client. | Standard xdg-shell/app services; optional material client binding if required. | Existing app API and Wayland surfaces; no shell implementation. |
| protocols | XML definitions for new glass and freeform shell behavior, plus documentation and compatibility policy. | Wayland protocol XML conventions. | Versioned protocol ABI and capability negotiation. |
| config and themes | Defaults, schemas, theme tokens, material instances, layouts, icons, typography and assets. | Published config schema. | Data files only; no executable shaders. |
| tests/visual | Deterministic Wayland scenes, image comparisons, fixture generation and hardware performance reports. | Test clients, compositor instrumentation and capture tooling. | CI artifacts and acceptance reports; never become production runtime dependencies. |
| packaging | Session entries, systemd user services, D-Bus policy, desktop files, licenses and distro packages. | Built binaries and protocol/service definitions. | Reproducible distro packages. ISO creation is outside this phase. |

## Dependency direction

~~~mermaid
flowchart TD
  Protocols[Protocol XML] --> Bindings[Generated protocol bindings]
  ConfigSchema[Config schema] --> Config[Typed config crate]
  Bindings --> Compositor
  Config --> Compositor[Compositor]
  Config --> Session[Session service]
  Bindings --> Shell[Qt Quick / Quickshell]
  Session --> Settings[Settings app]
  Session --> Shell
  Compositor --> Render[Glass render crate]
  Render --> Smithay[Smithay renderer]
  Shell --> Compositor
  Vitrine[Vitrine app] --> Compositor
~~~

The glass-render crate is private to the compositor binary. The shell asks for a material through Wayland and receives capabilities through the protocol. It does not import compositor buffers or depend on Smithay Rust types.

## Interface rules

* **Protocols are the cross-process contract.** Use standard protocol types when they fit. New protocol requests are versioned, bounded, and capability-negotiated.
* **Shared config is data.** Rust and QML consume the same schema; neither owns a second source of truth.
* **Materials are named and safe.** Themes select or override allowed profile values. Clients cannot provide code or GPU resource handles.
* **Settings calls public interfaces.** It does not write private renderer state or issue ad hoc shell-specific commands.
* **Vitrine remains independent.** A desktop entry, app ID and xdg-shell surface are sufficient for normal integration.
* **Accessibility is part of component contracts.** Every QML component defines semantic role, label, focus path, keyboard behavior and reduced-motion response.
* **Testing tools do not leak into runtime.** Visual fixtures and benchmark scripts are under tests and do not become shell dependencies.

## Scope note

The target tree includes future session-service, Quickshell, packaging and Vitrine integration modules. Its Quickshell/QML shell rows describe the future target, not the current Rust `shell/essential-shell` implementation. The current workspace has the compositor, client protocol, Rust shell, shared appearance model and Settings app listed above. Vitrine has not been moved or rewritten.
