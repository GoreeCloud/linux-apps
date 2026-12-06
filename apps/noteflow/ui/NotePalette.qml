import QtQuick

// Neutral and accent container roles from GC UI token blob bb9a80f0bcf3c0718befdf12de72ab2702ecd045.
// Colors identify user-selected note organization, not application status.
QtObject {
    readonly property var names: ["neutral", "iris", "lagoon", "ember", "moss"]
    readonly property var labels: ["Neutral", "Iris", "Lagoon", "Ember", "Moss"]
    readonly property var surfaces: ["#FFFFFF", "#E8E5FF", "#C4F2F4", "#FFE1D4", "#D5F3D9"]
    readonly property var inks: ["#202020", "#30266F", "#064D58", "#76270F", "#1B502C"]
    function index(name) { return Math.max(0,names.indexOf(name)) }
    function surface(name) { return surfaces[index(name)] }
    function ink(name) { return inks[index(name)] }
}
