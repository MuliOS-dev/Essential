pragma Singleton

import QtQuick
import Quickshell
import qs.services

// Design tokens. Everything visual reads from here so dark/light and the
// accent colour switch instantly and consistently.
// Liquid Glass pass: translucent surfaces over Niri's background blur, Apple
// system palette, larger continuous radii and reusable rim/specular tokens.
Singleton {
    readonly property bool dark: Settings.darkMode

    // where the bar lives: bottom | top | left | right
    readonly property string edge: ["bottom", "top", "left", "right"].indexOf(Settings.barPosition) >= 0 ? Settings.barPosition : "bottom"
    readonly property bool vertical: edge === "left" || edge === "right"
    readonly property int barThickness: Math.max(56, Settings.dockIconSize + 26)
    readonly property int barZone: barThickness + 12
    readonly property color accent: Settings.accentColor
    // Keep an expression binding here: QML parses a literal value on a name
    // starting with "on" as a signal handler (same pattern as upstream).
    readonly property color onAccent: dark ? "#FFFFFF" : "#FFFFFF"

    readonly property color text: dark ? "#F5F7FB" : "#111318"
    readonly property color textDim: dark ? "#C4CBD8" : "#444C5C"
    readonly property color textFaint: dark ? "#8F99AB" : "#737D8F"

    // Translucent glass fills. Niri's ext-background-effect blur shows through
    // these alphas; the LiquidGlass overlay adds the rim and specular layer.
    readonly property color bar: dark ? Qt.rgba(0.075, 0.09, 0.135, Settings.barOpacity) : Qt.rgba(0.965, 0.972, 0.99, Math.min(1, Settings.barOpacity + 0.05))
    readonly property color flyout: dark ? Qt.rgba(0.085, 0.10, 0.15, 0.68) : Qt.rgba(0.97, 0.975, 0.992, 0.72)
    readonly property color card: dark ? Qt.rgba(1, 1, 1, 0.075) : Qt.rgba(0, 0, 0, 0.055)
    readonly property color cardHover: dark ? Qt.rgba(1, 1, 1, 0.14) : Qt.rgba(0, 0, 0, 0.10)
    readonly property color hover: dark ? Qt.rgba(1, 1, 1, 0.14) : Qt.rgba(0, 0, 0, 0.10)
    readonly property color stroke: dark ? Qt.rgba(1, 1, 1, 0.22) : Qt.rgba(0, 0, 0, 0.12)
    readonly property color divider: dark ? Qt.rgba(1, 1, 1, 0.10) : Qt.rgba(0, 0, 0, 0.09)
    readonly property color sheen: dark ? Qt.rgba(1, 1, 1, 0.18) : Qt.rgba(1, 1, 1, 0.65)
    readonly property color shadow: dark ? "#A6000000" : "#42000000"

    // Liquid Glass rim, specular arc and chromatic dispersion strength.
    readonly property color glassRim: dark ? Qt.rgba(1, 1, 1, 0.60) : Qt.rgba(1, 1, 1, 0.86)
    readonly property color glassSpecular: dark ? Qt.rgba(1, 1, 1, 0.95) : Qt.rgba(1, 1, 1, 1.0)
    readonly property real glassDispersion: 1.2

    readonly property color danger: "#FF453A"
    readonly property color success: "#30D158"
    readonly property color warning: "#FFD60A"

    readonly property int radiusLarge: 26
    readonly property int radius: 16
    readonly property int radiusSmall: 10

    function dur(ms) { return Settings.reduceMotion ? 0 : ms }
    function alpha(c, a) { return Qt.rgba(c.r, c.g, c.b, a) }
    function pad2(n) { return n < 10 ? "0" + n : String(n) }

    function formatBytes(n) {
        const u = ["B", "KB", "MB", "GB", "TB"]
        let i = 0
        while (n >= 1024 && i < u.length - 1) { n /= 1024; i++ }
        return (i === 0 ? Math.round(n) : n.toFixed(n < 10 ? 1 : 0)) + " " + u[i]
    }
    function formatRate(n) { return formatBytes(n) + "/s" }
    function formatUptime(sec) {
        const d = Math.floor(sec / 86400), h = Math.floor(sec % 86400 / 3600), m = Math.floor(sec % 3600 / 60)
        return d > 0 ? d + "d " + h + "h" : (h > 0 ? h + "h " + m + "m" : m + "m")
    }
}
