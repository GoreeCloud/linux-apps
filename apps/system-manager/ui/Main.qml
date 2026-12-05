import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ApplicationWindow {
    id: window
    width: 1050
    height: 700
    minimumWidth: 720
    minimumHeight: 480
    visible: true
    title: "GoreeCloud System Manager"
    // Candidate GC UI semantic + Lagoon values from reviewed gc.tokens.json.
    property bool darkMode: false
    readonly property color canvas: darkMode ? "#121212" : "#F7F7F7"
    readonly property color surface: darkMode ? "#1C1C1C" : "#FFFFFF"
    readonly property color tonal: darkMode ? "#292929" : "#EEEEEE"
    readonly property color ink: darkMode ? "#F4F4F4" : "#202020"
    readonly property color soft: darkMode ? "#D5D5D5" : "#525252"
    readonly property color line: darkMode ? "#595959" : "#D2D2D2"
    readonly property color accent: darkMode ? "#8BE7F1" : "#00697A"
    readonly property color selection: darkMode ? "#19525B" : "#C4F2F4"
    readonly property color selectedInk: darkMode ? "#D7FAFF" : "#064D58"
    property string destination: "Overview"
    readonly property var sample: telemetry.page === destination ? telemetry.data : ({})
    color: canvas
    palette.window: canvas
    palette.windowText: ink
    palette.text: ink
    palette.base: surface
    palette.button: surface
    palette.buttonText: ink
    palette.highlight: accent
    function available(value) { return value !== undefined && value !== null && typeof value === "number" && isFinite(value) }
    function pct(value) { return available(value) ? value.toFixed(1) + "%" : "Unavailable" }
    function bytes(value) { return available(value) ? (value / 1073741824).toFixed(2) + " GiB" : "Unavailable" }
    function navigate(name) { destination = name; telemetry.refresh(name) }
    Component.onCompleted: telemetry.refresh(destination)
    Timer { interval: 2200; repeat: true; running: window.visible; onTriggered: if (!telemetry.busy) telemetry.refresh(window.destination) }

    RowLayout {
        anchors.fill: parent
        spacing: 0
        Rectangle {
            Layout.preferredWidth: 188
            Layout.fillHeight: true
            color: window.surface
            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 16
                spacing: 4
                Label { text: "System Manager"; font.pixelSize: 18; font.weight: Font.DemiBold; color: window.ink; Layout.fillWidth: true }
                Label { text: "LOCAL DEVICE"; font.pixelSize: 11; color: window.soft; Layout.bottomMargin: 20 }
                Repeater {
                    model: ["Overview", "Processes", "CPU", "Memory", "Storage"]
                    Button {
                        required property string modelData
                        text: modelData
                        Layout.fillWidth: true
                        Layout.preferredHeight: 44
                        enabled: !telemetry.busy
                        checkable: true
                        checked: window.destination === modelData
                        Accessible.name: modelData
                        onClicked: window.navigate(modelData)
                        background: Rectangle { radius: 12; color: parent.checked ? window.selection : parent.hovered ? window.tonal : "transparent"; border.width: parent.activeFocus ? 2 : 0; border.color: window.accent }
                        contentItem: Text { text: parent.text; color: parent.checked ? window.selectedInk : window.ink; font.pixelSize: 14; verticalAlignment: Text.AlignVCenter; leftPadding: 12; textFormat: Text.PlainText }
                    }
                }
                Item { Layout.fillHeight: true }
                Switch { text: "Dark appearance"; checked: window.darkMode; onToggled: window.darkMode=checked }
                Label { text: "Development preview"; font.pixelSize: 11; color: window.soft }
            }
        }
        Rectangle { Layout.preferredWidth: 1; Layout.fillHeight: true; color: window.line }
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 24
            spacing: 12
            RowLayout {
                Layout.fillWidth: true
                ColumnLayout {
                    Layout.fillWidth: true
                    Label { text: window.destination; font.pixelSize: 30; font.weight: Font.DemiBold; color: window.ink }
                    Label { text: "Live, local-only observations"; color: window.soft }
                }
                Label { text: telemetry.busy ? "Sampling…" : "Read-only"; color: window.soft }
                Button { text: "Refresh"; enabled: !telemetry.busy; onClicked: telemetry.refresh(window.destination); Accessible.name: "Refresh observations" }
            }
            Label { visible: telemetry.error.length > 0; text: telemetry.error; color: window.ink; wrapMode: Text.WordWrap; Layout.fillWidth: true }
            Label { visible: window.sample.partial === true; text: "Partial result — enumeration limit or unavailable entries"; color: window.soft; Layout.fillWidth: true }
            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
            Loader {
                Layout.fillWidth: true
                Layout.fillHeight: true
                sourceComponent: window.destination === "Overview" ? overview : window.destination === "Memory" ? memory : tablePage
            }
        }
    }
    component Metric: ColumnLayout {
        required property string label
        required property string value
        property real fraction: -1
        spacing: 5
        Label { text: parent.label; font.pixelSize: 14; color: window.soft }
        Label { text: parent.value; font.pixelSize: 27; color: window.ink; font.weight: Font.DemiBold }
        Rectangle {
            visible: parent.fraction >= 0
            Layout.fillWidth: true
            Layout.preferredHeight: 8
            radius: 4
            color: window.tonal
            Rectangle { width: parent.width * Math.min(1,Math.max(0,parent.parent.fraction)); height: parent.height; radius: 4; color: window.accent }
        }
    }
    Component {
        id: overview
        ColumnLayout {
            spacing: 24
            Metric { Layout.fillWidth: true; label: "CPU utilization"; value: window.pct(window.sample.cpu_percent); fraction: window.available(window.sample.cpu_percent) ? window.sample.cpu_percent/100 : -1 }
            Metric { Layout.fillWidth: true; label: "Physical memory"; value: window.sample.memory ? window.bytes(window.sample.memory.used_bytes) + " / " + window.bytes(window.sample.memory.total_bytes) : "Unavailable"; fraction: window.sample.memory && window.sample.memory.total_bytes>0 ? window.sample.memory.used_bytes/window.sample.memory.total_bytes : -1 }
            Metric { Layout.fillWidth: true; label: "Swap"; value: window.sample.memory ? window.bytes(window.sample.memory.swap_total_bytes-window.sample.memory.swap_free_bytes) + " / " + window.bytes(window.sample.memory.swap_total_bytes) : "Unavailable"; fraction: window.sample.memory && window.sample.memory.swap_total_bytes>0 ? 1-window.sample.memory.swap_free_bytes/window.sample.memory.swap_total_bytes : -1 }
            Metric { Layout.fillWidth: true; label: "Uptime"; value: window.available(window.sample.uptime_seconds) ? Math.floor(window.sample.uptime_seconds/3600)+" h "+Math.floor(window.sample.uptime_seconds%3600/60)+" min" : "Unavailable" }
            Item { Layout.fillHeight: true }
        }
    }
    Component {
        id: memory
        ScrollView {
            contentWidth: availableWidth
            ColumnLayout {
                width: parent.width
                spacing: 12
                Repeater {
                    model: [{k:"MemFree",label:"Free memory"},{k:"Buffers",label:"Buffers"},{k:"Cached",label:"Page cache"},{k:"SReclaimable",label:"Reclaimable slab"},{k:"Shmem",label:"Shared memory"},{k:"AnonPages",label:"Anonymous pages"},{k:"psi_some_avg10",label:"Some memory pressure (10 s)"},{k:"psi_full_avg10",label:"Full memory pressure (10 s)"}]
                    RowLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        Label { text: modelData.label; color: window.ink; Layout.fillWidth: true }
                        Label { text: modelData.k.startsWith("psi") ? window.pct(window.sample[modelData.k]) : window.bytes(window.sample[modelData.k]); color: window.soft }
                    }
                }
                Label { text: "Memory fields overlap; do not sum them."; color: window.soft }
            }
        }
    }
    Component {
        id: tablePage
        ColumnLayout {
            spacing: 8
            RowLayout {
                Layout.fillWidth: true
                Label { Layout.fillWidth: true; text: window.destination==="Processes" ? "Process / PID" : window.destination==="CPU" ? "Logical CPU" : "Block device"; color: window.soft }
                Label { Layout.preferredWidth: 120; text: window.destination==="Processes" ? "Resident RAM" : window.destination==="CPU" ? "Utilization" : "Capacity"; color: window.soft }
                Label { visible: window.destination==="Processes"; Layout.preferredWidth: 90; text: "CPU share"; color: window.soft }
            }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: window.sample.rows || []
                ScrollBar.vertical: ScrollBar {}
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: 40
                    color: "transparent"
                    RowLayout {
                        anchors.fill: parent
                        anchors.rightMargin: 8
                        spacing: 8
                        Text { Layout.fillWidth: true; text: window.destination==="Processes" ? modelData.name+"  ·  "+modelData.pid : window.destination==="CPU" ? "CPU "+modelData.cpu : modelData.name+"  ·  "+modelData.kind; color: window.ink; elide: Text.ElideRight; textFormat: Text.PlainText }
                        Text { Layout.preferredWidth: 120; text: window.destination==="Processes" ? window.bytes(modelData.rss_bytes) : window.destination==="CPU" ? window.pct(modelData.percent) : window.bytes(modelData.capacity_bytes); color: window.ink; textFormat: Text.PlainText }
                        Text { visible: window.destination==="Processes"; Layout.preferredWidth: 90; text: window.pct(modelData.cpu_percent); color: window.ink; textFormat: Text.PlainText }
                    }
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: window.line }
                }
            }
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: window.destination==="Processes" ? "Same-user samples · CPU share across all logical CPUs · RSS is not additive" : window.destination==="Storage" ? "Raw block capacities · partitions may overlap · not filesystem free space" : "Utilization from kernel counter deltas"; color: window.soft }
        }
    }
}
