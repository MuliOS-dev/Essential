import QtQuick
import qs.common

// Reusable Liquid Glass rim/bevel/specular overlay.
// Place inside an existing translucent surface; it does not draw a fill, so
// the surface keeps its own tint and Niri's background blur shows through.
// Fragment shader: liquid-glass.frag.qsb, generated from liquid-glass.frag.
Item {
    id: root

    property real radius: Theme.radiusLarge
    property color rimColor: Theme.glassRim
    property color specColor: Theme.glassSpecular
    property real dispersionPx: Theme.glassDispersion
    property real strength: 1.0

    ShaderEffect {
        anchors.fill: parent
        blending: true
        property size rectSize: Qt.size(width, height)
        property real cornerRadius: root.radius
        property color rimColor: root.rimColor
        property color specColor: root.specColor
        property real dispersionPx: root.dispersionPx
        property real strength: root.strength
        fragmentShader: "liquid-glass.frag.qsb"
    }
}
