import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs

ApplicationWindow {
    id: window
    width: 1050
    height: 700
    minimumWidth: 720
    minimumHeight: 480
    visible: true
    title: "GoreeCloud System Manager"
    // Candidate GC UI semantic + neutral values from reviewed gc.tokens.json.
    property bool darkMode: false
    readonly property color canvas: darkMode ? "#121212" : "#F7F7F7"
    readonly property color surface: darkMode ? "#1C1C1C" : "#FFFFFF"
    readonly property color tonal: darkMode ? "#292929" : "#EEEEEE"
    readonly property color ink: darkMode ? "#F4F4F4" : "#202020"
    readonly property color soft: darkMode ? "#D5D5D5" : "#525252"
    readonly property color line: darkMode ? "#595959" : "#D2D2D2"
    readonly property color accent: darkMode ? "#E0E0E0" : "#303030"
    readonly property color selection: darkMode ? "#404040" : "#E1E1E1"
    readonly property color selectedInk: darkMode ? "#F4F4F4" : "#202020"
    readonly property color accentInk: darkMode ? "#202020" : "#FFFFFF"
    readonly property color focusRing: darkMode ? "#D0D0D0" : "#404040"
    readonly property color outline: darkMode ? "#A8A8A8" : "#707070"
    readonly property color warning: darkMode ? "#FFCE83" : "#955000"
    readonly property var glyphs: ({"home":"<path d=\"m3 11 9-8 9 8v9a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z\"/>","list":"<path d=\"M9 6h12M9 12h12M9 18h12M3 6h2M3 12h2M3 18h2\"/>","users":"<circle cx=\"9\" cy=\"8\" r=\"3\"/><path d=\"M2 20c0-4 2.5-6 7-6s7 2 7 6M17 5a3 3 0 0 1 0 6M18 14c2.5.3 4 2.3 4 5\"/>","search":"<circle cx=\"10.8\" cy=\"10.8\" r=\"6.8\"/><path d=\"m16 16 5 5\"/>","grid":"<rect x=\"3\" y=\"3\" width=\"7\" height=\"7\" rx=\"1\"/><rect x=\"14\" y=\"3\" width=\"7\" height=\"7\" rx=\"1\"/><rect x=\"3\" y=\"14\" width=\"7\" height=\"7\" rx=\"1\"/><rect x=\"14\" y=\"14\" width=\"7\" height=\"7\" rx=\"1\"/>","info":"<circle cx=\"12\" cy=\"12\" r=\"9\"/><path d=\"M12 11v6M12 7.5h.01\"/>","folder":"<path d=\"M3 6a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z\"/>","file":"<path d=\"M6 2h8l5 5v15H6zM14 2v5h5M9 12h7M9 16h7\"/>","trash":"<path d=\"M4 7h16M9 7V4h6v3m3 0-1 14H7L6 7M10 11v6M14 11v6\"/>","settings":"<path d=\"M10 3h4l1 2.5 2.5.9L20 5l2 3.5-2 1.9v3.2l2 1.9-2 3.5-2.5-1.4-2.5.9L14 21h-4l-1-2.5-2.5-.9L4 19l-2-3.5 2-1.9v-3.2L2 8.5 4 5l2.5 1.4 2.5-.9z\"/><circle cx=\"12\" cy=\"12\" r=\"3\"/>","share":"<circle cx=\"18\" cy=\"5\" r=\"2\"/><circle cx=\"6\" cy=\"12\" r=\"2\"/><circle cx=\"18\" cy=\"19\" r=\"2\"/><path d=\"m8 11 8-5M8 13l8 5\"/>","clock":"<circle cx=\"12\" cy=\"12\" r=\"9\"/><path d=\"M12 7v5l4 2\"/>","alert":"<path d=\"M12 3 2 21h20L12 3zM12 9v5M12 18h.01\"/>","sun":"<circle cx=\"12\" cy=\"12\" r=\"4\"/><path d=\"M12 2v2M12 20v2M2 12h2M20 12h2M4.9 4.9l1.4 1.4m11.4 11.4 1.4 1.4M19.1 4.9l-1.4 1.4M6.3 17.7l-1.4 1.4\"/>","moon":"<path d=\"M20.5 14.1A8.7 8.7 0 0 1 9.9 3.5 8.7 8.7 0 1 0 20.5 14.1z\"/>"})
    function glyphUrl(name, tone) {
        return "data:image/svg+xml,"+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="'+tone+'" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">'+(glyphs[name] || "")+'</svg>')
    }
    property string destination: "Overview"
    property bool paused: false
    property int mapLevel: -1
    property int mapSelected: -1
    property bool mapLogical: false
    readonly property var mapRoot: sample.kind==="directory_scan" ? sample.map_groups || [] : []
    readonly property var mapRows: mapLevel>=0 && mapLevel<mapRoot.length ? mapRoot[mapLevel].children || [] : mapRoot
    readonly property string mapKey: mapLogical ? "logical_bytes" : "allocated_bytes"
    readonly property var mapRects: {
        let items=mapRows.map((r,i)=>({index:i,weight:Number(r[mapKey])})).filter(r=>r.weight>0)
        items.sort((a,b)=>b.weight-a.weight || a.index-b.index)
        let rects=[]
        function split(rows,x,y,w,h) {
            if (!rows.length) return
            if (rows.length===1) { rects.push({index:rows[0].index,x:x,y:y,w:w,h:h}); return }
            const total=rows.reduce((s,r)=>s+r.weight,0)
            let n=1, a=rows[0].weight
            while(n<rows.length-1 && Math.abs(total/2-(a+rows[n].weight))<Math.abs(total/2-a)) {a+=rows[n].weight;n++}
            const ratio=a/total
            if(w>=h) {split(rows.slice(0,n),x,y,w*ratio,h);split(rows.slice(n),x+w*ratio,y,w*(1-ratio),h)}
            else {split(rows.slice(0,n),x,y,w,h*ratio);split(rows.slice(n),x,y+h*ratio,w,h*(1-ratio))}
        }
        split(items,0,0,1,1)
        return rects
    }
    function chooseMapGroup(index) {
        if(index<0 || index>=mapRows.length) return
        const group=mapRows[index]
        if(mapLevel<0 && group.kind==="folder" && group.children!==null && group.children!==undefined && group.children.length>0) {
            mapLevel=index
            mapSelected=-1
        } else mapSelected=index
    }
    function mapBack() {mapLevel=-1;mapSelected=-1}
    property string autostartQuery: ""
    property int autostartFilter: 0
    property string serviceQuery: ""
    property string serviceScope: "all"
    property bool failedOnly: false
    property bool groupTreeByName: false
    property string inspectPid: ""
    property var pendingControl: null
    property string processQuery: ""
    property int processSort: 0
    property var cpuHistory: []
    property int storageMode: 0
    readonly property var filesystemRows: sample.kind==="block_devices" && sample.filesystems ? sample.filesystems.rows || [] : []
    function filesystemFraction(c) {
        if(!c || !available(c.total_bytes) || !available(c.used_bytes) || c.total_bytes<=0 || c.used_bytes<0 || c.used_bytes>c.total_bytes) return -1
        return c.used_bytes/c.total_bytes
    }
    property string storageQuery: ""
    property int storageFilter: 0
    property string storageSelected: ""
    readonly property var storageRows: sample.kind==="block_devices" ? sample.rows || [] : []
    function storageKind(row) {
        if(row.kind==="partition") return "partition"
        if(/^loop[0-9]+$/.test(row.name)) return "loop"
        return "device"
    }
    function storageMatches(rows, filter, query) {
        const needle=query.trim().toLowerCase()
        return rows.filter(r=>(filter===0 || storageKind(r)===["","device","partition","loop"][filter]) &&
            String(r.name).toLowerCase().includes(needle)).slice().sort((a,b)=>{
                const av=available(a.capacity_bytes) && a.capacity_bytes>=0 ? a.capacity_bytes : -1
                const bv=available(b.capacity_bytes) && b.capacity_bytes>=0 ? b.capacity_bytes : -1
                return bv-av || String(a.name).localeCompare(String(b.name))
            })
    }
    function storageMaximum(rows) {
        return rows.reduce((max,r)=>available(r.capacity_bytes) && r.capacity_bytes>=0 ? Math.max(max,r.capacity_bytes) : max,0)
    }
    readonly property var storageVisible: storageMatches(storageRows,storageFilter,storageQuery)
    readonly property real storageMax: storageMaximum(storageRows)
    readonly property var storageDetail: storageVisible.find(r=>r.name===storageSelected) || null
    function storageFixtureOk() {
        const rows=[{name:"disk",kind:"block_device",capacity_bytes:100},
            {name:"disk1",kind:"partition",capacity_bytes:80},
            {name:"loop0",kind:"block_device",capacity_bytes:5},
            {name:"unknown",kind:"block_device",capacity_bytes:null},
            {name:"loop1",kind:"block_device",capacity_bytes:0}]
        const all=storageMatches(rows,0,"")
        return all.length===5 && all[0].name==="disk" && all[4].name==="unknown" &&
            storageMatches(rows,1,"").length===2 && storageMatches(rows,2,"").length===1 &&
            storageMatches(rows,3,"").length===2 && storageMatches(rows,0,"DISK1").length===1 &&
            storageMatches(rows,0,"missing").length===0 && storageMaximum(rows)===100 &&
            storageMaximum([{capacity_bytes:null}])===0
    }
    onStorageVisibleChanged: {
        if(storageSelected.length && !storageVisible.some(r=>r.name===storageSelected)) storageSelected=""
    }
    property string queuedPage: ""
    property double lastCpuSample: 0
    readonly property bool protectedObservation: telemetry.busy && ["Analysis","Duplicates","Cleaner","Inspector","Desktop Startup","Packages"].includes(telemetry.page)
    function flushNavigation() {
        if (telemetry.busy || !queuedPage.length) return
        const target=queuedPage
        queuedPage=""
        if (target===destination && !manualPage) telemetry.refresh(target)
    }
    readonly property var filteredRows: {
        let rows = (sample.rows || []).slice()
        if (destination !== "Processes") return rows
        const needle = processQuery.trim().toLowerCase()
        if (needle.length) rows = rows.filter(r => (String(r.name).toLowerCase().includes(needle) || String(r.pid).includes(needle)))
        const key = processSort === 1 ? "cpu_percent" : processSort === 2 ? "pid" : "rss_bytes"
        rows.sort((a,b) => {
            if (key === "pid") return a.pid-b.pid
            const av = available(a[key]) ? a[key] : -1
            const bv = available(b[key]) ? b[key] : -1
            return bv-av || a.pid-b.pid
        })
        return rows
    }
    readonly property int visibleProcessCount: destination === "Processes" ? filteredRows.length : 0
    readonly property var sample: telemetry.page === destination ? telemetry.data : ({})
    readonly property var packageRows: sample.kind==="package_summary" ? sample.sources || [] : []
    color: canvas
    palette.window: canvas
    palette.windowText: ink
    palette.text: ink
    palette.base: surface
    palette.button: surface
    palette.buttonText: ink
    palette.highlight: accent
    palette.highlightedText: accentInk
    palette.mid: outline
    font.pixelSize: 14
    function available(value) { return value !== undefined && value !== null && typeof value === "number" && isFinite(value) }
    function pct(value) { return available(value) ? value.toFixed(1) + "%" : "Unavailable" }
    function bytes(value) {
        if (!available(value) || value < 0) return "Unavailable"
        if (value < 1024) return value.toFixed(0)+" B"
        if (value < 1048576) return (value/1024).toFixed(1)+" KiB"
        if (value < 1073741824) return (value/1048576).toFixed(1)+" MiB"
        return (value/1073741824).toFixed(2)+" GiB"
    }
    readonly property bool manualPage: destination === "Analysis" || destination === "Cleaner" || destination === "Inspector" || destination === "Desktop Startup" || destination === "Duplicates" || destination === "Packages"
    function navigate(name) {
        if (protectedObservation) return
        pendingControl = null
        destination = name
        queuedPage = ""
        if (!manualPage) {
            if (telemetry.busy) queuedPage=name
            else telemetry.refresh(name)
        }
    }
    Component.onCompleted: telemetry.refresh(destination)
    Timer {
        interval: 2200
        repeat: true
        running: window.visible && !window.paused && !window.manualPage
        onTriggered: if (!telemetry.busy && !window.queuedPage.length) telemetry.refresh(window.destination)
    }
    Connections {
        target: telemetry
        function onChanged() {
            if (!telemetry.busy && telemetry.page === "Overview" && window.destination === "Overview") {
                const now=Date.now()
                const points = window.cpuHistory.slice(-59)
                if (window.lastCpuSample>0 && now-window.lastCpuSample>5000) points.push(null)
                const value=window.sample.cpu_percent
                points.push(window.available(value) && value>=0 && value<=100 ? value : null)
                window.cpuHistory = points.slice(-60)
                window.lastCpuSample=now
            }
            if (!telemetry.busy && window.queuedPage.length) Qt.callLater(window.flushNavigation)
        }
    }
    FolderDialog {
        id: duplicatePicker
        title: "Select an owned folder for content hashing"
        onAccepted: telemetry.findDuplicates(selectedFolder)
    }
    FolderDialog {
        id: folderPicker
        title: "Choose an owned folder to analyze"
        property bool mapMode: false
        onAccepted: {
            window.mapBack()
            telemetry.scanFolder(selectedFolder,mapMode)
        }
    }

    component ActionButton: Button {
        id: action
        property bool primary: false
        implicitHeight: 44
        implicitWidth: Math.max(72, contentItem.implicitWidth+24)
        leftPadding: 12; rightPadding: 12
        font.pixelSize: 14
        font.weight: Font.Medium
        opacity: enabled ? 1 : 0.48
        background: Rectangle {
            radius: 12
            color: action.primary ? window.accent : action.checked ? window.selection : action.down || action.hovered ? window.tonal : window.surface
            border.width: action.activeFocus ? 2 : action.primary ? 0 : 1
            border.color: action.activeFocus ? window.focusRing : window.line
        }
        contentItem: Text {
            text: action.text; textFormat: Text.PlainText
            font: action.font
            color: action.primary ? (window.darkMode ? "#202020" : "#FFFFFF") : window.ink
            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
        }
    }
    component SearchField: TextField {
        id: field
        implicitHeight: 44
        leftPadding: 12; rightPadding: 12
        color: window.ink; placeholderTextColor: window.soft
        selectionColor: window.accent; selectedTextColor: window.accentInk
        background: Rectangle {
            radius: 12; color: window.surface
            border.width: field.activeFocus ? 2 : 1
            border.color: field.activeFocus ? window.focusRing : window.line
        }
    }
    component ChoiceBox: ComboBox {
        id: choice
        implicitHeight: 44
        implicitWidth: Math.max(132, contentItem.implicitWidth + leftPadding + rightPadding)
        Layout.minimumWidth: 112
        leftPadding: 12
        rightPadding: 36
        contentItem: Text {
            text: choice.displayText
            font: choice.font
            color: window.ink
            textFormat: Text.PlainText
            elide: Text.ElideRight
            verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle {
            radius: 12; color: window.surface
            border.width: choice.activeFocus ? 2 : 1
            border.color: choice.activeFocus ? window.focusRing : window.line
        }
    }
    component Glyph: Image {
        property string name
        property color tone: window.ink
        source: window.glyphUrl(name,tone)
        sourceSize.width: 20; sourceSize.height: 20
        fillMode: Image.PreserveAspectFit
        Accessible.ignored: true
    }
    readonly property var navigation: [
        {name:"Overview",icon:"home",section:"Monitor"},
        {name:"Processes",icon:"list"}, {name:"Hierarchy",icon:"users"}, {name:"Inspector",icon:"search"},
        {name:"CPU",icon:"grid"}, {name:"Memory",icon:"info"}, {name:"Hardware",icon:"settings"}, {name:"Network",icon:"share"},
        {name:"Storage",icon:"folder",section:"Storage & cleanup"},
        {name:"Analysis",icon:"search"}, {name:"Duplicates",icon:"file"}, {name:"Cleaner",icon:"trash"},
        {name:"Services",icon:"settings",section:"System"},
        {name:"Startup",icon:"clock"}, {name:"Desktop Startup",icon:"clock"}, {name:"Diagnostics",icon:"alert"}, {name:"Packages",icon:"grid"}
    ]
    readonly property int activeNavIndex: navigation.findIndex(r=>r.name===destination)
    function ensureNavigationVisible() {
        navList.positionViewAtIndex(activeNavIndex,ListView.Contain)
    }
    function navigationGeometryOk() {
        navList.forceLayout()
        ensureNavigationVisible()
        const row=navList.currentItem
        if (!row || !row.glyphReady || !row.selected) return false
        const y=row.mapToItem(navList,0,0).y
        const buttonY=y+row.height-44
        return navList.width>0 && navList.height>=44 && buttonY>=-1 &&
            buttonY+44<=navList.height+1 &&
            navHead.mapToItem(sidebar,0,0).y>=0 &&
            navFooter.mapToItem(sidebar,0,0).y+navFooter.height<=sidebar.height+1
    }
    onDestinationChanged: Qt.callLater(ensureNavigationVisible)
    RowLayout {
        anchors.fill: parent
        spacing: 0
        Rectangle {
            id: sidebar
            Layout.preferredWidth: window.width<900 ? 192 : 224
            Layout.fillHeight: true
            color: window.surface
            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 12
                spacing: 8
                ColumnLayout {
                    id: navHead
                    Layout.fillWidth: true
                    spacing: 4
                    Label { text: "System Manager"; font.pixelSize: 18; font.weight: Font.DemiBold; color: window.ink; Layout.fillWidth: true; elide: Text.ElideRight }
                    Label { text: "Local device · Read-only"; font.pixelSize: 12; color: window.soft }
                }
                Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                ListView {
                    id: navList
                    objectName: "workspaceNavigation"
                    Layout.fillWidth: true; Layout.fillHeight: true
                    clip: true
                    currentIndex: window.activeNavIndex
                    model: window.navigation
                    ScrollBar.vertical: ScrollBar { policy: ScrollBar.AlwaysOn }
                    onHeightChanged: Qt.callLater(window.ensureNavigationVisible)
                    delegate: Item {
                        required property var modelData
                        width: Math.max(0,navList.width-12)
                        height: modelData.section ? 70 : 44
                        readonly property bool glyphReady: navGlyph.status===Image.Ready
                        readonly property bool selected: navAction.selected
                        ColumnLayout {
                            anchors.fill: parent; spacing: 0
                            Label {
                                visible: !!modelData.section
                                text: modelData.section || ""
                                Layout.fillWidth: true; Layout.preferredHeight: 26
                                font.pixelSize: 11; font.weight: Font.Medium; color: window.soft
                                verticalAlignment: Text.AlignVCenter; leftPadding: 8
                            }
                            ActionButton {
                                text: modelData.name
                                Layout.fillWidth: true; Layout.preferredHeight: 44
                                id: navAction
                                enabled: !window.protectedObservation
                                opacity: 1
                                readonly property bool selected: window.destination===modelData.name
                                Accessible.name: modelData.name
                                Accessible.description: navAction.selected ? "Current workspace" : ""
                                onClicked: window.navigate(modelData.name)
                                background: Rectangle {
                                    radius: 12
                                    color: navAction.selected ? window.selection : navAction.hovered ? window.tonal : "transparent"
                                    border.width: parent.activeFocus ? 2 : 0; border.color: window.focusRing
                                    Rectangle { visible: navAction.selected; x: 3; y: 12; width: 3; height: 20; radius: 1.5; color: window.accent }
                                }
                                contentItem: RowLayout {
                                    spacing: 8
                                    Glyph { id: navGlyph; name: modelData.icon; tone: window.ink; Layout.preferredWidth: 20; Layout.preferredHeight: 20 }
                                    Text { text: modelData.name; color: window.ink; font.pixelSize: 14; font.weight: window.destination===modelData.name ? Font.DemiBold : Font.Normal; verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight; Layout.fillWidth: true; textFormat: Text.PlainText }
                                }
                            }
                        }
                    }
                }
                Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                ColumnLayout {
                    id: navFooter
                    Layout.fillWidth: true; spacing: 4
                    ActionButton {
                        text: window.darkMode ? "Light appearance" : "Dark appearance"
                        Layout.fillWidth: true
                        onClicked: window.darkMode=!window.darkMode
                        Accessible.name: text
                        contentItem: RowLayout {
                            spacing: 8
                            Glyph { name: window.darkMode ? "sun" : "moon"; Layout.preferredWidth: 20; Layout.preferredHeight: 20 }
                            Label { text: window.darkMode ? "Light appearance" : "Dark appearance"; color: window.ink; Layout.fillWidth: true; elide: Text.ElideRight }
                        }
                    }
                    Label { text: "Development preview"; font.pixelSize: 11; color: window.soft }
                }
            }
        }
        Rectangle { Layout.preferredWidth: 1; Layout.fillHeight: true; color: window.line }
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: window.width<900 ? 16 : 24
            spacing: 12
            RowLayout {
                Layout.fillWidth: true
                ColumnLayout {
                    Layout.fillWidth: true
                    Label { text: window.destination; font.pixelSize: window.width<900 ? 26 : 32; font.weight: Font.DemiBold; color: window.ink }
                    Label { text: window.manualPage ? "On demand · Local only" : "Live · Local only"; color: window.soft; font.pixelSize: 13 }
                }
                Item { Layout.fillWidth: true }
                Label { text: window.queuedPage.length ? "Waiting…" : telemetry.busy ? "Sampling…" : window.manualPage ? "Read-only" : window.paused ? "Paused" : "Live"; color: window.soft; font.pixelSize: 12 }
                ActionButton {
                    visible: !window.manualPage
                    text: window.paused ? "Resume" : "Pause"
                    onClicked: window.paused = !window.paused
                    Accessible.name: window.paused ? "Resume automatic refresh" : "Pause automatic refresh"
                }
                ActionButton { primary: true; visible: !window.manualPage; text: "Refresh"; enabled: !telemetry.busy; onClicked: telemetry.refresh(window.destination); Accessible.name: "Refresh observations" }
            }
            Label { visible: telemetry.page===window.destination && telemetry.error.length > 0; text: telemetry.error; color: window.ink; wrapMode: Text.WordWrap; Layout.fillWidth: true }
            Label { visible: window.sample.partial === true; text: "Partial result — enumeration limit or unavailable entries"; color: window.soft; Layout.fillWidth: true }
            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
            Loader {
                Layout.fillWidth: true
                Layout.fillHeight: true
                sourceComponent: window.destination === "Overview" ? overview : window.destination === "Memory" ? memory : window.destination === "CPU" ? cpuPage : window.destination === "Storage" ? storagePage : window.destination === "Analysis" ? analysisPage : window.destination === "Duplicates" ? duplicatePage : window.destination === "Cleaner" ? cleanerPage : window.destination === "Hardware" ? hardwarePage : window.destination === "Network" ? networkPage : window.destination === "Diagnostics" ? diagnosticsPage : window.destination === "Inspector" ? inspectorPage : window.destination === "Hierarchy" ? hierarchyPage : window.destination === "Desktop Startup" ? autostartPage : window.destination === "Packages" ? packagePage : (window.destination === "Services" || window.destination === "Startup") ? servicePage : tablePage
            }
        }
    }
    component Metric: ColumnLayout {
        required property string label
        required property string value
        property real fraction: -1
        spacing: 5
        Label { text: parent.label; font.pixelSize: 14; color: window.soft }
        Label { text: parent.value; font.pixelSize: 30; color: window.ink; font.weight: Font.DemiBold }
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
        ScrollView {
            id: overviewScroll
            contentWidth: availableWidth
            clip: true
            ColumnLayout {
            width: overviewScroll.availableWidth
            spacing: 12
            Metric { Layout.fillWidth: true; label: "CPU utilization"; value: window.pct(window.sample.cpu_percent); fraction: window.available(window.sample.cpu_percent) ? window.sample.cpu_percent/100 : -1 }
            Canvas {
                id: historyGraph
                Layout.fillWidth: true
                Layout.preferredHeight: window.height>=700 ? 208 : 128
                Layout.minimumHeight: 100
                Accessible.role: Accessible.Chart
                Accessible.name: "Recent CPU utilization samples, up to 60"
                onWidthChanged: requestPaint()
                onHeightChanged: requestPaint()
                Connections {
                    target: window
                    function onCpuHistoryChanged() { historyGraph.requestPaint() }
                    function onDarkModeChanged() { historyGraph.requestPaint() }
                }
                onPaint: {
                    const ctx = getContext("2d")
                    ctx.clearRect(0,0,width,height)
                    const left=40, right=width-6, top=9, bottom=height-11
                    if(right<=left || bottom<=top) return
                    ctx.strokeStyle=window.line; ctx.fillStyle=window.soft
                    ctx.font="11px sans-serif"; ctx.lineWidth=1
                    for(let n=0;n<=4;n++){
                        const y=top+(bottom-top)*n/4
                        ctx.fillText(String(100-25*n)+"%",0,y+4)
                        ctx.beginPath(); ctx.moveTo(left,y); ctx.lineTo(right,y); ctx.stroke()
                    }
                    const points=window.cpuHistory
                    const xAt=i=>left+(right-left)*(60-points.length+i)/59
                    const yAt=p=>top+(bottom-top)*(1-p/100)
                    ctx.strokeStyle=window.accent; ctx.fillStyle=window.accent; ctx.lineWidth=2
                    let start=-1
                    for(let i=0;i<=points.length;i++){
                        if(i<points.length && window.available(points[i])){
                            if(start<0) start=i
                            continue
                        }
                        if(start<0) continue
                        if(i-start===1){
                            ctx.beginPath();ctx.arc(xAt(start),yAt(points[start]),3,0,2*Math.PI);ctx.fill()
                        }else{
                            ctx.save()
                            ctx.globalAlpha=0.10
                            ctx.beginPath();ctx.moveTo(xAt(start),bottom)
                            for(let j=start;j<i;j++) ctx.lineTo(xAt(j),yAt(points[j]))
                            ctx.lineTo(xAt(i-1),bottom);ctx.closePath();ctx.fill();ctx.restore()
                            ctx.beginPath();ctx.moveTo(xAt(start),yAt(points[start]))
                            for(let j=start+1;j<i;j++) ctx.lineTo(xAt(j),yAt(points[j]))
                            ctx.stroke()
                        }
                        start=-1
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Label { text: "Older samples"; color: window.soft; font.pixelSize: 11 }
                Item { Layout.fillWidth: true }
                Label { text: "Latest · "+window.cpuHistory.filter(p=>window.available(p)).length+" / 60 samples"; color: window.soft; font.pixelSize: 11 }
            }
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Session-only history · gaps indicate unavailable or interrupted sampling"; color: window.soft; font.pixelSize: 11 }
            Metric { Layout.fillWidth: true; label: "Physical memory"; value: window.sample.memory ? window.bytes(window.sample.memory.used_bytes) + " / " + window.bytes(window.sample.memory.total_bytes) : "Unavailable"; fraction: window.sample.memory && window.sample.memory.total_bytes>0 ? window.sample.memory.used_bytes/window.sample.memory.total_bytes : -1 }
            Metric { Layout.fillWidth: true; label: "Swap"; value: window.sample.memory ? window.bytes(window.sample.memory.swap_total_bytes-window.sample.memory.swap_free_bytes) + " / " + window.bytes(window.sample.memory.swap_total_bytes) : "Unavailable"; fraction: window.sample.memory && window.sample.memory.swap_total_bytes>0 ? 1-window.sample.memory.swap_free_bytes/window.sample.memory.swap_total_bytes : -1 }
            Metric { Layout.fillWidth: true; label: "Uptime"; value: window.available(window.sample.uptime_seconds) ? Math.floor(window.sample.uptime_seconds/3600)+" h "+Math.floor(window.sample.uptime_seconds%3600/60)+" min" : "Unavailable" }
            }
        }
    }
    Component {
        id: cpuPage
        ColumnLayout {
            spacing: 12
            RowLayout {
                Layout.fillWidth: true
                ColumnLayout {
                    spacing: 4
                    Label { text: "Logical processors"; color: window.soft }
                    Label { text: String((window.sample.rows || []).length); font.pixelSize: 36; font.weight: Font.DemiBold; color: window.ink }
                }
                Item { Layout.fillWidth: true }
                ColumnLayout {
                    spacing: 4
                    Label { text: "Mean sampled utilization"; color: window.soft }
                    Label {
                        text: {
                            const rows=(window.sample.rows || []).filter(r=>window.available(r.percent))
                            return rows.length ? window.pct(rows.reduce((sum,r)=>sum+r.percent,0)/rows.length) : "Unavailable"
                        }
                        font.pixelSize: 30; font.weight: Font.DemiBold; color: window.ink
                    }
                }
            }
            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
            Label { text: "Per logical CPU"; font.pixelSize: 18; font.weight: Font.DemiBold; color: window.ink }
            ListView {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true
                model: window.sample.kind==="cpu_cores" ? window.sample.rows || [] : []
                ScrollBar.vertical: ScrollBar {}
                delegate: Item {
                    required property var modelData
                    width: ListView.view.width; height: 58
                    ColumnLayout {
                        anchors.fill: parent; anchors.rightMargin: 12; anchors.bottomMargin: 8; spacing: 5
                        RowLayout {
                            Layout.fillWidth: true
                            Label { text: "CPU "+modelData.cpu; color: window.ink; font.weight: Font.Medium }
                            Item { Layout.fillWidth: true }
                            Label { text: window.pct(modelData.percent); color: window.ink }
                        }
                        Rectangle {
                            Layout.fillWidth: true; Layout.preferredHeight: 12; radius: 6; color: window.tonal
                            Rectangle { width: window.available(modelData.percent) ? parent.width*Math.min(1,Math.max(0,modelData.percent/100)) : 0; height: parent.height; radius: 6; color: window.accent }
                        }
                    }
                }
            }
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Kernel counter deltas · 250 ms nominal observation window · mean is unweighted across available logical CPUs"; color: window.soft }
        }
    }
    Component {
        id: memory
        ScrollView {
            contentWidth: availableWidth
            ColumnLayout {
                width: parent.width
                spacing: 12
                Metric {
                    Layout.fillWidth: true
                    label: "Memory used (total − available)"
                    value: window.available(window.sample.MemTotal) && window.available(window.sample.MemAvailable) && window.sample.MemAvailable<=window.sample.MemTotal ? window.bytes(window.sample.MemTotal-window.sample.MemAvailable)+" / "+window.bytes(window.sample.MemTotal) : "Unavailable"
                    fraction: window.available(window.sample.MemTotal) && window.sample.MemTotal>0 && window.available(window.sample.MemAvailable) && window.sample.MemAvailable<=window.sample.MemTotal ? 1-window.sample.MemAvailable/window.sample.MemTotal : -1
                }
                RowLayout {
                    Layout.fillWidth: true
                    Label { text: "Available"; color: window.soft }
                    Item { Layout.fillWidth: true }
                    Label { text: window.bytes(window.sample.MemAvailable); color: window.ink; font.weight: Font.Medium }
                }
                Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                Label { text: "Memory composition & pressure"; font.pixelSize: 18; font.weight: Font.DemiBold; color: window.ink }
                Repeater {
                    model: [{k:"MemFree",label:"Free memory"},{k:"Buffers",label:"Buffers"},{k:"Cached",label:"Page cache"},{k:"SReclaimable",label:"Reclaimable slab"},{k:"Shmem",label:"Shared memory"},{k:"AnonPages",label:"Anonymous pages"},{k:"psi_some_avg10",label:"Some memory pressure (10 s)"},{k:"psi_full_avg10",label:"Full memory pressure (10 s)"}]
                    ColumnLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: 4
                        readonly property bool pressure: modelData.k.startsWith("psi")
                        readonly property var value: window.sample[modelData.k]
                        RowLayout {
                            Layout.fillWidth: true
                            Label { text: modelData.label; color: window.ink; Layout.fillWidth: true }
                            Label { text: parent.parent.pressure ? window.pct(parent.parent.value) : window.bytes(parent.parent.value); color: window.soft }
                        }
                        Rectangle {
                            Layout.fillWidth: true; Layout.preferredHeight: 6; radius: 3; color: window.tonal
                            visible: window.available(parent.value) && (parent.pressure || (window.available(window.sample.MemTotal) && window.sample.MemTotal>0))
                            Rectangle {
                                height: parent.height; radius: 3; color: window.accent
                                width: parent.visible ? parent.width*Math.max(0,Math.min(1,parent.parent.value/(parent.parent.pressure ? 100 : window.sample.MemTotal))) : 0
                            }
                        }
                    }
                }
                Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Memory fields overlap; do not sum them. Available memory includes reclaimable memory."; color: window.soft }
            }
        }
    }
    Component {
        id: packagePage
        ColumnLayout {
            spacing: 12
            Label { text: "Package inventory summary"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
            Label {
                Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                text: "Inspect local package inventory on demand. Counts and availability stay local; no package identities, versions, or installation actions."
            }
            RowLayout {
                Layout.fillWidth: true
                ActionButton {
                    objectName: "packageObserveButton"
                    primary: true; text: "Inspect packages"; enabled: !telemetry.busy
                    onClicked: telemetry.observePackages()
                    Accessible.name: "Inspect local package counts"
                }
                Item { Layout.fillWidth: true }
                Label { text: telemetry.busy && telemetry.page==="Packages" ? "Observing…" : window.packageRows.length ? "Last completed observation" : "Not inspected"; color: window.soft; font.pixelSize: 12 }
            }
            Label {
                Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                text: "Six scopes, including installed dpkg records (not all APT states). Unavailable is not zero; counts may overlap across managers. No complete inventory claim."
            }
            RowLayout {
                Layout.fillWidth: true; spacing: 12
                Label { Layout.fillWidth: true; text: "Source / scope"; color: window.soft }
                Label { Layout.preferredWidth: 120; text: "Observation"; color: window.soft }
                Label { Layout.preferredWidth: 72; text: "Count"; horizontalAlignment: Text.AlignRight; color: window.soft }
            }
            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
            ListView {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true
                model: window.packageRows
                delegate: ColumnLayout {
                    required property var modelData
                    width: ListView.view.width; spacing: 0
                    RowLayout {
                        Layout.fillWidth: true; Layout.minimumHeight: 48; spacing: 12
                        Label {
                            Layout.fillWidth: true; elide: Text.ElideRight; color: window.ink
                            text: ({"dpkg":"dpkg","flatpak":"Flatpak","snap":"Snap","rpm":"RPM","pacman":"Pacman"})[modelData.source]+" · "+(modelData.scope==="user" ? "User" : "System")
                            textFormat: Text.PlainText
                        }
                        Label {
                            Layout.preferredWidth: 120; color: window.soft
                            text: modelData.state==="observed" ? "Observed" : modelData.state==="not_installed" ? "Not installed" : "Unavailable"
                        }
                        Label {
                            Layout.preferredWidth: 72; horizontalAlignment: Text.AlignRight; color: window.ink
                            text: modelData.state==="observed" ? String(modelData.count) : "—"
                        }
                    }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                }
            }
        }
    }
    Component {
        id: duplicatePage
        ColumnLayout {
            spacing: 10
            readonly property bool ready: window.sample.kind==="duplicate_inventory"
            Label { text: "Content duplicate analysis"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
            Label {
                Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                text: "Explicit folder selection reads eligible file contents locally. SHA-256 comparisons use equal-sized, owned regular files; no names, hashes or paths are retained in results. No deletion."
            }
            RowLayout {
                Layout.fillWidth: true
                ActionButton { primary: true; text: "Choose folder and hash"; enabled: !telemetry.busy; onClicked: duplicatePicker.open(); Accessible.name: "Choose owned folder and start bounded content hashing" }
                ActionButton { text: "Cancel"; enabled: telemetry.busy && telemetry.page==="Duplicates"; onClicked: telemetry.cancelScan() }
                Item { Layout.fillWidth: true }
            }
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Limits: 4,096 entries · 256 eligible files · 4 MiB per file · 64 MiB read budget · cooperative two seconds. Empty and larger files excluded."; color: window.soft }
            Label {
                visible: ready
                Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.ink; font.weight: Font.DemiBold
                text: (window.sample.groups || []).length+" groups · "+(window.sample.duplicate_files || 0)+" matching files · "+window.bytes(window.sample.redundant_logical_bytes)+" redundant logical size"
            }
            Label {
                visible: ready
                Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                text: (window.sample.eligible_files || 0)+" eligible · "+(window.sample.hashed_files || 0)+" hashed · "+window.bytes(window.sample.bytes_read)+" read · "+(window.sample.excluded_files_or_special || 0)+" policy exclusions · "+(window.sample.hardlinks_skipped || 0)+" hardlinks · "+(window.sample.symlinks_skipped || 0)+" symlinks"
            }
            Label {
                visible: ready && window.sample.partial
                Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.ink
                text: "Partial report: limits or unavailable/changed files prevented complete observation. No claim that all duplicates were found."
            }
            RowLayout {
                Layout.fillWidth: true
                Label { Layout.fillWidth: true; text: "Group / file size"; color: window.soft }
                Label { Layout.preferredWidth: 62; text: "Copies"; color: window.soft }
                Label { Layout.preferredWidth: 126; text: "Logical excess"; color: window.soft }
            }
            ListView {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true
                model: ready ? window.sample.groups || [] : []
                ScrollBar.vertical: ScrollBar {}
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width; height: 46; color: "transparent"
                    RowLayout {
                        anchors.fill: parent; anchors.rightMargin: 8
                        Label { Layout.fillWidth: true; text: "Group "+(modelData.group || 0)+" · "+window.bytes(modelData.file_bytes); color: window.ink; elide: Text.ElideRight }
                        Label { Layout.preferredWidth: 62; text: String(modelData.copies || 0); color: window.ink }
                        Label { Layout.preferredWidth: 126; text: window.bytes(modelData.redundant_logical_bytes); color: window.ink }
                    }
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: window.line }
                }
            }
            Label { visible: ready && (window.sample.groups || []).length===0; text: "No matching groups in the examined scope."; color: window.soft }
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft; text: "Matching SHA-256 digests are observational evidence, not deletion authorization. Logical excess is not reclaimable disk space. No individual file selection in this preview." }
        }
    }
    Component {
        id: analysisPage
        ScrollView {
            contentWidth: availableWidth
            ColumnLayout {
                width: parent.width
                spacing: 16
                Label { text: "Folder analysis"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
                Label {
                    text: "Choose an owned folder. A regular scan omits names; a folder map includes local directory labels only. No file contents or deletion plans."
                    Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                }
                RowLayout {
                    ActionButton { text: "Choose folder"; enabled: !telemetry.busy; onClicked: { folderPicker.mapMode=false; folderPicker.open() } Accessible.name: "Choose folder to analyze" }
                    ActionButton { primary: true; text: "Map folder"; enabled: !telemetry.busy; onClicked: { folderPicker.mapMode=true; folderPicker.open() } Accessible.name: "Choose folder to map with directory labels" }
                    ActionButton { text: "Cancel scan"; enabled: telemetry.busy && telemetry.page === "Analysis"; onClicked: telemetry.cancelScan() }
                }
                Label { visible: telemetry.busy && telemetry.page==="Analysis"; text: "Analyzing metadata…"; color: window.soft }
                Label { visible: window.sample.kind!=="directory_scan" && !telemetry.busy; text: "No scan result. Select a folder to begin."; color: window.soft }
                ColumnLayout {
                    visible: window.sample.kind==="directory_scan"
                    Layout.fillWidth: true
                    spacing: 12
                    Metric { Layout.fillWidth: true; label: "Logical file size"; value: window.bytes(window.sample.logical_bytes) }
                    Metric { Layout.fillWidth: true; label: "Allocated file space"; value: window.bytes(window.sample.allocated_bytes) }
                    Repeater {
                        model: [{k:"entries",name:"Entries inspected"},{k:"unique_files",name:"Unique files"},{k:"directories",name:"Directories"},{k:"duplicate_hardlinks",name:"Duplicate hardlinks skipped"},{k:"symlinks_skipped",name:"Symbolic links skipped"},{k:"special_skipped",name:"Special entries skipped"},{k:"mount_boundaries_skipped",name:"Mount boundaries skipped"},{k:"unavailable",name:"Unavailable entries"}]
                        RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            Label { text: modelData.name; color: window.ink; Layout.fillWidth: true }
                            Label { text: window.available(window.sample[modelData.k]) ? String(window.sample[modelData.k]) : "Unavailable"; color: window.soft }
                        }
                    }
                    Label { text: "Allocated bytes are not a guaranteed reclaimable-space estimate."; Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                    ColumnLayout {
                        visible: window.sample.map_version===1
                        Layout.fillWidth: true
                        spacing: 8
                        Label { text: "Folder map"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
                        Label {
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                            text: "Largest 12 folders by allocated bytes at each level, plus other folders and direct files. Shared hardlinks count at the first observed location."
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            ActionButton { text: "Back to root"; visible: window.mapLevel>=0; onClicked: window.mapBack() }
                            Label { Layout.fillWidth: true; elide: Text.ElideRight; textFormat: Text.PlainText; color: window.ink; text: window.mapLevel>=0 && window.mapLevel<window.mapRoot.length ? window.mapRoot[window.mapLevel].label || "" : "Selected folder" }
                            ChoiceBox {
                                objectName: "mapMetricSelector"
                                model: ["Allocated","Logical"]
                                currentIndex: window.mapLogical ? 1 : 0
                                Accessible.name: "Folder map size metric"
                                onActivated: window.mapLogical=currentIndex===1
                            }
                        }
                        Item {
                            id: mapCanvas
                            Layout.fillWidth: true
                            Layout.preferredHeight: 184
                            visible: window.mapRects.length>0
                            Repeater {
                                model: window.mapRects
                                ActionButton {
                                    required property var modelData
                                    readonly property var group: window.mapRows[modelData.index] || ({})
                                    x: modelData.x*mapCanvas.width
                                    y: modelData.y*mapCanvas.height
                                    width: Math.max(0,modelData.w*mapCanvas.width-2)
                                    height: Math.max(0,modelData.h*mapCanvas.height-2)
                                    text: group.label || ""
                                    Accessible.name: (group.label || "Group")+" "+window.bytes(group[window.mapKey])
                                    onClicked: window.chooseMapGroup(modelData.index)
                                    background: Rectangle {
                                        radius: 3
                                        color: parent.activeFocus || parent.hovered || window.mapSelected===parent.modelData.index ? window.selection : parent.modelData.index%2===0 ? window.accent : window.tonal
                                        border.width: parent.activeFocus ? 2 : 0
                                        border.color: window.ink
                                    }
                                    contentItem: Text {
                                        text: parent.width>=64 && parent.height>=40 ? parent.text+"\n"+window.bytes(parent.group[window.mapKey]) : ""
                                        color: parent.activeFocus || parent.hovered || window.mapSelected===parent.modelData.index ? window.selectedInk : parent.modelData.index%2===0 ? window.accentInk : window.ink
                                        elide: Text.ElideRight; textFormat: Text.PlainText
                                        font.pixelSize: 12
                                        verticalAlignment: Text.AlignVCenter; leftPadding: 4; rightPadding: 4
                                    }
                                }
                            }
                        }
                        Label { visible: window.mapRects.length===0; text: "No nonzero file sizes for this metric."; color: window.soft }
                        Repeater {
                            model: window.mapRows
                            RowLayout {
                                required property var modelData
                                required property int index
                                Layout.fillWidth: true
                                ActionButton {
                                    Layout.fillWidth: true
                                    text: (modelData.label || "")+(window.mapLevel<0 && modelData.children && modelData.children.length>0 ? "  ›" : "")
                                    Accessible.name: "Select "+(modelData.label || "group")
                                    onClicked: window.chooseMapGroup(index)
                                    contentItem: Text { text: parent.text; elide: Text.ElideRight; textFormat: Text.PlainText; color: window.ink; verticalAlignment: Text.AlignVCenter }
                                }
                                Label { text: window.bytes(modelData[window.mapKey]); color: window.ink }
                            }
                        }
                        Label {
                            visible: window.mapSelected>=0 && window.mapSelected<window.mapRows.length
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; textFormat: Text.PlainText; color: window.soft
                            text: {
                                const g=window.mapRows[window.mapSelected]
                                return g ? (g.label || "")+" · "+g.files+" unique files · "+window.bytes(g.logical_bytes)+" logical · "+window.bytes(g.allocated_bytes)+" allocated" : ""
                            }
                        }
                        Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft; text: "Drill-down shows the captured second level only. Labels cannot be used for file operations. Zero-size groups remain in the list." }
                        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                    }
                    Label { text: "File size distribution"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
                    Label { text: "Unique regular files grouped by logical size"; color: window.soft }
                    Repeater {
                        model: window.sample.size_buckets || []
                        ColumnLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            spacing: 5
                            RowLayout {
                                Layout.fillWidth: true
                                Label { text: ["Below 1 MiB","1–100 MiB","100 MiB–1 GiB","1 GiB and above"][modelData.index]; Layout.fillWidth: true; color: window.ink }
                                Label { text: String(modelData.files)+" files"; color: window.soft }
                            }
                            Rectangle {
                                Layout.fillWidth: true
                                Layout.preferredHeight: 7
                                color: window.tonal
                                radius: 3
                                Rectangle {
                                    height: parent.height
                                    width: parent.width * (window.sample.logical_bytes>0 ? Math.min(1,Math.max(0,modelData.logical_bytes/window.sample.logical_bytes)) : 0)
                                    radius: 3
                                    color: window.accent
                                }
                            }
                            Label { text: window.bytes(modelData.logical_bytes)+" logical · "+window.bytes(modelData.allocated_bytes)+" allocated"; color: window.soft; font.pixelSize: 12 }
                        }
                    }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                    Label { text: "Filesystem capacity"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
                    Metric {
                        Layout.fillWidth: true
                        label: "Used / total"
                        value: window.sample.filesystem ? window.bytes(window.sample.filesystem.used_bytes)+" / "+window.bytes(window.sample.filesystem.total_bytes) : "Unavailable"
                        fraction: window.sample.filesystem && window.sample.filesystem.total_bytes>0 ? window.sample.filesystem.used_bytes/window.sample.filesystem.total_bytes : -1
                    }
                    Repeater {
                        model: [{key:"available_bytes",title:"Available to ordinary users"},{key:"free_bytes",title:"Total free"},{key:"reserved_bytes",title:"Free but unavailable to ordinary users"}]
                        RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            Label { Layout.fillWidth: true; text: modelData.title; color: window.ink; wrapMode: Text.WordWrap }
                            Label { text: window.sample.filesystem ? window.bytes(window.sample.filesystem[modelData.key]) : "Unavailable"; color: window.soft }
                        }
                    }
                }
            }
        }
    }
    Component {
        id: cleanerPage
        ScrollView {
            contentWidth: availableWidth
            ColumnLayout {
                width: parent.width
                spacing: 12
                Label { text: "Thumbnail cache review"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
                Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Preview only · old same-user thumbnails · 30-day age threshold. No content reads or deletion."; color: window.soft }
                RowLayout {
                    ActionButton { primary: true; text: "Run preview"; enabled: !telemetry.busy; onClicked: telemetry.previewCleaner(); Accessible.name: "Run thumbnail cache preview" }
                    ActionButton { text: "Cancel"; enabled: telemetry.busy && telemetry.page==="Cleaner"; onClicked: telemetry.cancelScan() }
                }
                Label { visible: window.sample.kind!=="clean_preview" && !telemetry.busy; text: "Run a preview to inspect the supported cache categories."; color: window.soft; Layout.fillWidth: true; wrapMode: Text.WordWrap }
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: window.sample.kind==="clean_preview"
                    spacing: 12
                    Label { text: window.sample.cache_present ? "Thumbnail cache found" : "No thumbnail cache found"; color: window.ink }
                    Metric {
                        Layout.fillWidth: true
                        label: "Observed candidate allocation"
                        value: window.bytes((window.sample.rows || []).reduce((sum,r)=>sum+r.allocated_bytes,0))
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { text: "Thumbnail size"; Layout.fillWidth: true; color: window.soft }
                        Label { text: "Files"; Layout.preferredWidth: 60; color: window.soft }
                        Label { text: "Allocated"; Layout.preferredWidth: 100; color: window.soft }
                    }
                    Repeater {
                        model: window.sample.rows || []
                        ColumnLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            RowLayout {
                                Layout.fillWidth: true
                                Label { text: modelData.rule.replace("thumbnail_",""); textFormat: Text.PlainText; Layout.fillWidth: true; color: window.ink }
                                Label { text: String(modelData.candidate_files); Layout.preferredWidth: 60; color: window.ink }
                                Label { text: window.bytes(modelData.allocated_bytes); Layout.preferredWidth: 100; color: window.ink }
                            }
                            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                        }
                    }
                    Label { text: "Excluded: "+String(window.sample.excluded)+" · unavailable: "+String(window.sample.unavailable); color: window.soft; Layout.fillWidth: true; wrapMode: Text.WordWrap }
                    Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft; text: "Not proof of inactivity or reclaimable space. Cleanup execution is intentionally unavailable." }
                }
            }
        }
    }
    Component {
        id: hardwarePage
        ScrollView {
            id: hardwareScroll
            contentWidth: availableWidth
            clip: true
            ColumnLayout {
                width: hardwareScroll.availableWidth
                spacing: 12
                Label { text: "Power and battery"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
                Label { visible: !(window.sample.batteries || []).length; text: window.sample.power_available ? "No battery detected" : "Power supply data unavailable"; color: window.soft }
                Repeater {
                    model: window.sample.batteries || []
                    ColumnLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        Metric { Layout.fillWidth: true; label: "Battery "+modelData.index+" · "+modelData.status; value: window.pct(modelData.capacity_percent); fraction: window.available(modelData.capacity_percent) ? modelData.capacity_percent/100 : -1 }
                        Label { text: "Reported cycles: "+(window.available(modelData.cycle_count) ? String(modelData.cycle_count) : "Unavailable"); color: window.soft }
                        Label { text: "Stored energy: "+(window.available(modelData.energy_now_uwh) ? (modelData.energy_now_uwh/1000000).toFixed(2)+" Wh" : "Unavailable"); color: window.soft }
                        Label {
                            Layout.fillWidth: true; wrapMode: Text.WordWrap
                            text: "Reported full / design energy: "+(window.available(modelData.energy_full_uwh) ? (modelData.energy_full_uwh/1000000).toFixed(2)+" Wh" : "Unavailable")+" / "+(window.available(modelData.energy_design_uwh) ? (modelData.energy_design_uwh/1000000).toFixed(2)+" Wh" : "Unavailable")
                            color: window.soft
                        }
                        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                    }
                }
                Label { text: "Graphics"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
                Label { visible: !(window.sample.gpus || []).length; text: window.sample.gpu_available ? "No DRM graphics entries" : "Graphics inventory unavailable"; color: window.soft }
                Repeater {
                    model: window.sample.gpus || []
                    ColumnLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        Label { text: "Graphics "+modelData.index; font.weight: Font.DemiBold; color: window.ink }
                        Metric { visible: window.available(modelData.busy_percent); Layout.fillWidth: true; label: "GPU utilization"; value: window.pct(modelData.busy_percent); fraction: window.available(modelData.busy_percent) ? modelData.busy_percent/100 : -1 }
                        Label { visible: !window.available(modelData.busy_percent); Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Utilization not reported by this driver interface"; color: window.soft }
                        Label { text: "PCI vendor / device: "+(modelData.vendor_id || "Unavailable")+" / "+(modelData.device_id || "Unavailable"); color: window.soft; textFormat: Text.PlainText }
                        Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: window.available(modelData.vram_total_bytes) ? "VRAM used / total: "+window.bytes(modelData.vram_used_bytes)+" / "+window.bytes(modelData.vram_total_bytes) : "Dedicated VRAM capacity not reported"; color: window.soft }
                        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                    }
                }
                Label { text: "Thermal sensors"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
                Label { visible: !(window.sample.thermal_zones || []).length; text: window.sample.thermal_available ? "No thermal zones detected" : "Thermal source unavailable"; color: window.soft }
                Repeater {
                    model: window.sample.thermal_zones || []
                    RowLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        Label { text: modelData.type; textFormat: Text.PlainText; Layout.fillWidth: true; color: window.ink }
                        Label { text: window.available(modelData.celsius) ? modelData.celsius.toFixed(1)+" °C" : "Unavailable"; color: window.ink }
                    }
                }
                Label { text: "Driver-reported observations; absent or invalid readings are unavailable."; wrapMode: Text.WordWrap; Layout.fillWidth: true; color: window.soft }
            }
        }
    }
    Component {
        id: networkPage
        ColumnLayout {
            spacing: 8
            Label { text: "Network interface traffic"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Rates from counter deltas · interface names and addresses omitted · per-interface counters may overlap."; color: window.soft }
            RowLayout {
                Layout.fillWidth: true
                Label { Layout.fillWidth: true; text: "Interface"; color: window.soft }
                Label { Layout.preferredWidth: 106; text: "Receive"; color: window.soft }
                Label { Layout.preferredWidth: 106; text: "Transmit"; color: window.soft }
            }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                model: window.sample.rows || []
                clip: true
                ScrollBar.vertical: ScrollBar {}
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: 66
                    color: "transparent"
                    RowLayout {
                        anchors.fill: parent
                        anchors.rightMargin: 8
                        Label { Layout.fillWidth: true; text: "Interface "+modelData.index+(modelData.loopback ? " (loopback)" : ""); color: window.ink; elide: Text.ElideRight }
                        ColumnLayout {
                            Layout.preferredWidth: 106
                            Label { text: window.available(modelData.rx_bytes_per_second) ? window.bytes(modelData.rx_bytes_per_second)+"/s" : "Unavailable"; color: window.ink }
                            Label { text: window.bytes(modelData.rx_bytes)+" total"; color: window.soft; font.pixelSize: 11 }
                        }
                        ColumnLayout {
                            Layout.preferredWidth: 106
                            Label { text: window.available(modelData.tx_bytes_per_second) ? window.bytes(modelData.tx_bytes_per_second)+"/s" : "Unavailable"; color: window.ink }
                            Label { text: window.bytes(modelData.tx_bytes)+" total"; color: window.soft; font.pixelSize: 11 }
                        }
                    }
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: window.line }
                }
            }
            Label { visible: !(window.sample.rows || []).length && !telemetry.busy; text: "No interface readings available"; color: window.soft }
            Label { text: window.available(window.sample.sample_ms) ? "Sample window: "+window.sample.sample_ms+" ms" : "Sample unavailable"; color: window.soft }
        }
    }
    Component {
        id: diagnosticsPage
        ScrollView {
            contentWidth: availableWidth
            ColumnLayout {
                width: parent.width
                spacing: 12
                Label {
                    text: "Resource review"
                    font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink
                }
                Label {
                    Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                    text: "Preliminary thresholds · one brief CPU sample, memory snapshot and kernel 10-second PSI averages. No health score or persistent history."
                }
                Label {
                    visible: window.sample.kind==="diagnostics"
                    text: (window.sample.rows || []).filter(r=>r.state==="review").length+" review · "+(window.sample.rows || []).filter(r=>r.state==="unknown").length+" unknown"
                    color: window.ink; font.weight: Font.DemiBold
                }
                Repeater {
                    model: window.sample.rows || []
                    ColumnLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: 5
                        RowLayout {
                            Layout.fillWidth: true
                            Label {
                                Layout.fillWidth: true; wrapMode: Text.WordWrap
                                text: ({cpu_busy:"CPU utilization",memory_available:"Available RAM",swap_used:"Swap utilization",memory_stall_some:"Some memory stalls",memory_stall_full:"Full memory stalls"})[modelData.id] || "Unknown metric"
                                color: window.ink; font.weight: Font.DemiBold
                            }
                            Label { text: window.pct(modelData.value_percent); color: window.ink }
                        }
                        Label {
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                            text: (modelData.state==="review" ? "Review" : modelData.state==="unknown" ? "Unknown" : "Not triggered")+" · threshold "+(modelData.comparison==="lte" ? "≤ " : "≥ ")+modelData.threshold_percent+"%"
                        }
                        Label {
                            visible: modelData.state==="review"
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.ink
                            text: modelData.suggestion || ""; textFormat: Text.PlainText
                        }
                        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                    }
                }
            }
        }
    }
    Component {
        id: inspectorPage
        ScrollView {
            contentWidth: availableWidth
            ColumnLayout {
                width: parent.width
                spacing: 12
                Label { text: "Process details"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
                Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Inspect a current same-user process. Eligible application processes support reviewed pause, resume and graceful termination. No command arguments or paths are displayed."; color: window.soft }
                RowLayout {
                    Layout.fillWidth: true
                    SearchField {
                        Layout.fillWidth: true
                        placeholderText: "Process ID"
                        text: window.inspectPid
                        onTextEdited: { window.inspectPid=text; window.pendingControl=null }
                        maximumLength: 10
                        validator: RegularExpressionValidator { regularExpression: /[0-9]{1,10}/ }
                        Accessible.name: "Process ID to inspect"
                        onAccepted: if (acceptableInput && Number(text)>0 && Number(text)<=4294967295 && !telemetry.busy) { window.pendingControl=null; telemetry.inspectProcess(text) }
                    }
                    ActionButton {
                        text: "Inspect"
                        enabled: !telemetry.busy && /^[0-9]{1,10}$/.test(window.inspectPid) && Number(window.inspectPid)>0 && Number(window.inspectPid)<=4294967295
                        onClicked: { window.pendingControl=null; telemetry.inspectProcess(window.inspectPid) }
                    }
                }
                Label { visible: window.sample.kind!=="process_inspect" && window.sample.kind!=="process_control" && !telemetry.busy; text: "Enter a PID to begin."; color: window.soft }
                Label {
                    visible: window.sample.kind==="process_control"
                    Layout.fillWidth: true; wrapMode: Text.WordWrap; textFormat: Text.PlainText
                    text: window.sample.kind==="process_control" ? (window.sample.action==="terminate" ? (window.sample.state_observed ? "Process exit observed" : "Termination requested; exit not confirmed") : (window.sample.state_observed ? "Requested state observed" : "Signal accepted; resulting state not confirmed"))+" · PID "+window.sample.pid+(window.sample.audit_recorded ? " · Local receipt "+window.sample.receipt_id+" saved." : " · Receipt completion unavailable; local intent may be incomplete.")+". Re-inspect before another action." : ""
                    color: window.ink
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: window.sample.kind==="process_inspect"
                    Label { text: window.sample.name || ""; textFormat: Text.PlainText; font.pixelSize: 24; font.weight: Font.DemiBold; color: window.ink; Layout.fillWidth: true; elide: Text.ElideRight }
                    Repeater {
                        model: [{key:"pid",title:"PID"},{key:"ppid",title:"Parent PID"},{key:"state",title:"State"},{key:"threads",title:"Threads"},{key:"start_ticks",title:"Start ticks since boot"},{key:"rss_bytes",title:"Resident memory"},{key:"swap_bytes",title:"Process swap"}]
                        RowLayout {
                            required property var modelData
                            Layout.fillWidth: true
                            Label { text: modelData.title; color: window.soft; Layout.fillWidth: true }
                            Label { text: modelData.key.endsWith("_bytes") ? window.bytes(window.sample[modelData.key]) : window.sample[modelData.key] === undefined || window.sample[modelData.key] === null ? "Unavailable" : String(window.sample[modelData.key]); color: window.ink; textFormat: Text.PlainText }
                        }
                    }
                    Label { text: "Snapshot · shared memory is not additive."; color: window.soft }
                    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                    Label { text: "Process controls"; font.pixelSize: 18; font.weight: Font.DemiBold; color: window.ink }
                    Label {
                        Layout.fillWidth: true; wrapMode: Text.WordWrap
                        text: window.sample.operations_supported===true ?
                            "Same-user application scope only. Pausing can interrupt dependent work or freeze a window; resume may not restore lost connections. Select a target you recognize." :
                            "Unavailable for this target. Protected processes, services, unknown scopes and unsupported identities are refused."
                        color: window.soft
                    }
                    ActionButton {
                        objectName: "processControlPreview"
                        visible: window.sample.operations_supported===true && !window.pendingControl
                        enabled: !telemetry.busy && String(window.sample.pid)===window.inspectPid &&
                            ["pause","resume"].includes(window.sample.control_action)
                        text: window.sample.control_action==="resume" ? "Review resume" : "Review pause"
                        onClicked: window.pendingControl={pid:String(window.sample.pid),start:String(window.sample.start_ticks),name:window.sample.name,action:window.sample.control_action,token:window.sample.control_token}
                    }
                    ActionButton {
                        objectName: "processTerminatePreview"
                        visible: window.sample.operations_supported===true && typeof window.sample.terminate_token==="string" && !window.pendingControl
                        enabled: !telemetry.busy && String(window.sample.pid)===window.inspectPid
                        text: "Review termination"
                        Accessible.description: "Request process termination; unsaved work may be lost"
                        onClicked: window.pendingControl={pid:String(window.sample.pid),start:String(window.sample.start_ticks),name:window.sample.name,action:"terminate",token:window.sample.terminate_token}
                    }
                    ColumnLayout {
                        visible: !!window.pendingControl
                        Layout.fillWidth: true
                        Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; textFormat: Text.PlainText; color: window.warning
                            text: window.pendingControl ? "Confirm "+window.pendingControl.action+" for "+window.pendingControl.name+" (PID "+window.pendingControl.pid +"). "+(window.pendingControl.action==="terminate" ? "This sends a termination request that may close the application and lose unsaved work. There is no undo or automatic force termination. " : "")+"This affects one process, not its descendants. A minimal local action/time/outcome receipt is required; no target PID, name or token is stored. Only proceed if you recognize the workload." : "" }
                        CheckBox {
                            id: terminateAck
                            visible: !!window.pendingControl && window.pendingControl.action==="terminate"
                            text: "I understand unsaved work may be lost"
                            onVisibleChanged: checked=false
                        }
                        RowLayout {
                            ActionButton { text: "Cancel"; onClicked: window.pendingControl=null }
                            ActionButton {
                                text: window.pendingControl && window.pendingControl.action==="terminate" ? "Terminate process" : window.pendingControl ? "Confirm "+window.pendingControl.action : "Confirm"
                                enabled: !!window.pendingControl && !telemetry.busy && (window.pendingControl.action!=="terminate" || terminateAck.checked)
                                onClicked: {
                                    const p=window.pendingControl
                                    window.pendingControl=null
                                    if(p) telemetry.controlProcess(p.action,p.pid,p.start,p.token)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Component {
        id: hierarchyPage
        ColumnLayout {
            spacing: 8
            Label { text: "Process relationships"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
            RowLayout {
                Layout.fillWidth: true
                ActionButton { text: "Hierarchy"; checkable: true; checked: !window.groupTreeByName; onClicked: window.groupTreeByName=false }
                ActionButton { text: "Name groups"; checkable: true; checked: window.groupTreeByName; onClicked: window.groupTreeByName=true }
                Item { Layout.fillWidth: true }
            }
            Label {
                Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                text: window.groupTreeByName ? "Groups use kernel process labels, not application identity. RSS sums can double-count shared memory." : "Parent links observed across two samples. Missing, changed or out-of-scope parents remain unlinked."
            }
            Label {
                Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.ink
                text: window.sample.kind==="process_tree" ? (window.sample.rows || []).length+" processes · "+(window.sample.groups || []).length+" groups · "+window.sample.unresolved_parents+" unresolved parents" : "Sampling…"
            }
            RowLayout {
                Layout.fillWidth: true; Layout.rightMargin: 8; spacing: 8
                Label { text: window.groupTreeByName ? "Process label" : "Process / PID"; Layout.fillWidth: true; color: window.soft }
                Label { text: window.groupTreeByName ? "Count" : "Parent"; Layout.preferredWidth: 64; color: window.soft }
                Label { text: window.groupTreeByName ? "Known RSS sum" : "RSS"; Layout.preferredWidth: 118; color: window.soft }
                Item { visible: !window.groupTreeByName; Layout.preferredWidth: 44 }
            }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: window.sample.kind==="process_tree" ? (window.groupTreeByName ? window.sample.groups || [] : window.sample.rows || []) : []
                ScrollBar.vertical: ScrollBar {}
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: 48
                    color: "transparent"
                    RowLayout {
                        anchors.fill: parent
                        anchors.rightMargin: 8
                        spacing: 8
                        Item { Layout.preferredWidth: window.groupTreeByName ? 0 : Math.min(modelData.depth || 0, 8)*10 }
                        Label {
                            Layout.fillWidth: true; elide: Text.ElideRight; color: window.ink; textFormat: Text.PlainText
                            text: (modelData.name || "")+(window.groupTreeByName ? "" : " · "+modelData.pid)
                        }
                        Label {
                            Layout.preferredWidth: 64; color: window.soft
                            text: window.groupTreeByName ? String(modelData.process_count) : window.available(modelData.observed_parent_pid) ? String(modelData.observed_parent_pid) : "—"
                        }
                        Label {
                            Layout.preferredWidth: 118; color: window.ink
                            text: window.groupTreeByName ? window.bytes(modelData.known_rss_sum_bytes) : window.bytes(modelData.rss_bytes)
                        }
                        ActionButton {
                            visible: !window.groupTreeByName
                            Layout.minimumWidth: 44; Layout.preferredWidth: 44; Layout.maximumWidth: 44; Layout.preferredHeight: 44
                            contentItem: Item { Glyph { name: "search"; width: 20; height: 20; anchors.centerIn: parent } }
                            enabled: !telemetry.busy && modelData.pid>0
                            Accessible.name: "Inspect current PID "+modelData.pid
                            onClicked: {
                                window.inspectPid=String(modelData.pid)
                                window.navigate("Inspector")
                                telemetry.inspectProcess(window.inspectPid)
                            }
                        }
                    }
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: window.line }
                }
            }
            Label { visible: window.sample.kind==="process_tree" && window.sample.partial; text: "Partial snapshot: some rows or relationships may be missing."; color: window.soft; wrapMode: Text.WordWrap; Layout.fillWidth: true }
        }
    }
    Component {
        id: autostartPage
        ColumnLayout {
            id: startupView
            spacing: 9
            readonly property bool currentSample: window.sample.kind==="desktop_autostart"
            readonly property var states: ["all","no_known_exclusion","conditional","hidden","desktop_excluded","unknown"]
            readonly property var stateNames: ["All states","No known exclusion","Conditional","Hidden","Desktop excluded","Unknown"]
            readonly property var rows: currentSample ? (window.sample.rows || []).filter(r=>
                (window.autostartFilter===0 || r.state===states[window.autostartFilter]) &&
                String(r.entry || "").toLowerCase().includes(window.autostartQuery.toLowerCase())) : []
            Label { text: "Login startup entries"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
            Label {
                Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                text: "Read-only desktop configuration inventory. User entries take precedence. No executable is checked or launched; no known exclusion is not proof of login execution."
            }
            ActionButton {
                primary: true; text: "Inspect startup entries"
                enabled: !telemetry.busy
                onClicked: telemetry.refresh("Desktop Startup")
                Accessible.name: "Read desktop autostart configuration"
            }
            Label {
                visible: startupView.currentSample
                Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                text: window.sample.desktop_context_available ? "Desktop context present in this process" : "Desktop context unavailable; conditional entries require review"
            }
            Label {
                visible: startupView.currentSample
                Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                text: (window.sample.shadowed_entries || 0)+" shadowed entries · "+(window.sample.roots_unavailable || 0)+" unavailable roots · "+(window.sample.roots_missing || 0)+" missing roots"
            }
            RowLayout {
                Layout.fillWidth: true
                SearchField {
                    Layout.fillWidth: true
                    placeholderText: "Filter startup entries"
                    Accessible.name: "Filter startup entry labels"
                    text: window.autostartQuery
                    onTextEdited: window.autostartQuery=text
                }
                ChoiceBox {
                    objectName: "autostartStateSelector"
                    Layout.preferredWidth: 164
                    model: startupView.stateNames
                    currentIndex: window.autostartFilter
                    Accessible.name: "Startup state filter"
                    onActivated: window.autostartFilter=currentIndex
                }
            }
            Label { text: startupView.currentSample ? startupView.rows.length+" matching entries" : "Inspect entries to begin."; color: window.ink }
            RowLayout {
                Layout.fillWidth: true
                Label { Layout.fillWidth: true; text: "Entry label"; color: window.soft }
                Label { Layout.preferredWidth: 58; text: "Scope"; color: window.soft }
                Label { Layout.preferredWidth: 148; text: "Observation"; color: window.soft }
            }
            ListView {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true
                model: startupView.rows
                ScrollBar.vertical: ScrollBar {}
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width; height: 44; color: "transparent"
                    RowLayout {
                        anchors.fill: parent; anchors.rightMargin: 8
                        Label { Layout.fillWidth: true; text: modelData.entry || ""; elide: Text.ElideRight; textFormat: Text.PlainText; color: window.ink }
                        Label { Layout.preferredWidth: 58; text: modelData.scope || ""; color: window.soft }
                        Label { Layout.preferredWidth: 148; text: startupView.stateNames[startupView.states.indexOf(modelData.state)] || "Unknown"; elide: Text.ElideRight; color: window.ink }
                    }
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: window.line }
                }
            }
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Entry labels only; commands, paths and launch conditions are not exposed. No changes supported."; color: window.soft }
        }
    }
    Component {
        id: servicePage
        ColumnLayout {
            id: serviceView
            spacing: 8
            readonly property bool startup: window.destination==="Startup"
            readonly property bool currentSample: window.sample.kind===(startup ? "startup_units" : "service_status")
            readonly property var rows: currentSample ? (window.sample.rows || []).filter(r=>
                (window.serviceScope==="all" || r.scope===window.serviceScope) &&
                (!window.failedOnly || startup || r.active==="failed") &&
                String(r.unit || "").toLowerCase().indexOf(window.serviceQuery.toLowerCase())>=0) : []
            Label { text: serviceView.startup ? "Service startup inventory" : "Service states"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
            Label {
                Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                text: serviceView.startup ? "Installed service-unit enablement, not actual boot execution or desktop autostart. Read-only." : "Loaded service units in the local user and system managers. Inactive does not mean unhealthy. Read-only."
            }
            RowLayout {
                Layout.fillWidth: true
                SearchField {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 100
                    placeholderText: "Filter unit names"
                    Accessible.name: "Filter service unit names"
                    text: window.serviceQuery
                    onTextEdited: window.serviceQuery=text
                }
                ChoiceBox {
                    objectName: "serviceScopeSelector"
                    Layout.preferredWidth: 140
                    model: ["All scopes","User","System"]
                    currentIndex: ["all","user","system"].indexOf(window.serviceScope)
                    Accessible.name: "Service scope"
                    onActivated: window.serviceScope=["all","user","system"][currentIndex]
                }
                CheckBox {
                    visible: !serviceView.startup
                    text: "Failed only"
                    checked: window.failedOnly
                    onToggled: window.failedOnly=checked
                }
            }
            Repeater {
                model: serviceView.currentSample ? window.sample.scopes || [] : []
                Label {
                    required property var modelData
                    Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.soft
                    text: (modelData.scope==="user" ? "User" : "System")+": "+(modelData.available ? modelData.count+" entries"+(modelData.partial ? " (partial)" : "") : "Unavailable")
                }
            }
            Label {
                text: serviceView.rows.length+" matching entries"
                color: window.ink; font.weight: Font.DemiBold
            }
            RowLayout {
                Layout.fillWidth: true
                Label { Layout.fillWidth: true; text: "Service unit"; color: window.soft }
                Label { Layout.preferredWidth: 74; text: "Scope"; color: window.soft }
                Label { Layout.preferredWidth: 122; text: serviceView.startup ? "Enablement" : "State"; color: window.soft }
            }
            ListView {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true
                model: serviceView.rows
                ScrollBar.vertical: ScrollBar {}
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width; height: 52; color: "transparent"
                    RowLayout {
                        anchors.fill: parent; anchors.rightMargin: 8
                        Label { Layout.fillWidth: true; elide: Text.ElideRight; text: modelData.unit || ""; color: window.ink; textFormat: Text.PlainText }
                        Label { Layout.preferredWidth: 74; text: modelData.scope || ""; color: window.soft; textFormat: Text.PlainText }
                        ColumnLayout {
                            Layout.preferredWidth: 122; spacing: 2
                            Label { Layout.fillWidth: true; elide: Text.ElideRight; color: window.ink; text: serviceView.startup ? modelData.enablement || "" : modelData.active || ""; textFormat: Text.PlainText }
                            Label { Layout.fillWidth: true; elide: Text.ElideRight; color: window.soft; font.pixelSize: 11; text: serviceView.startup ? "Preset: "+(modelData.preset || "—") : (modelData.load || "")+" · "+(modelData.sub || ""); textFormat: Text.PlainText }
                        }
                    }
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: window.line }
                }
            }
            Label { visible: serviceView.currentSample && serviceView.rows.length===0 && !telemetry.busy; text: "No matching entries"; color: window.soft }
        }
    }
    Component {
        id: storagePage
        ColumnLayout {
            spacing: 9
            RowLayout {
                Layout.fillWidth: true
                ActionButton { text: "Devices"; primary: window.storageMode===0; onClicked: window.storageMode=0; Accessible.description: window.storageMode===0 ? "Current view" : "" }
                ActionButton { text: "Filesystem usage"; primary: window.storageMode===1; onClicked: window.storageMode=1; Accessible.description: window.storageMode===1 ? "Current view" : "" }
                Item { Layout.fillWidth: true }
            }
            ColumnLayout {
                visible: window.storageMode===0
                Layout.fillWidth: true; Layout.fillHeight: true
                spacing: 9
            Label { text: "Block devices"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
            RowLayout {
                Layout.fillWidth: true
                SearchField {
                    Layout.fillWidth: true; Layout.minimumWidth: 100
                    placeholderText: "Find block device"
                    text: window.storageQuery; maximumLength: 128
                    onTextEdited: window.storageQuery=text
                    Accessible.name: "Search block devices"
                }
                ChoiceBox {
                    objectName: "storageKindSelector"
                    Layout.preferredWidth: 148
                    model: ["All devices","Other devices","Partitions","Loop devices"]
                    currentIndex: window.storageFilter
                    onActivated: window.storageFilter=currentIndex
                    Accessible.name: "Filter block device type"
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Label { text: window.storageVisible.length+" of "+window.storageRows.length+" observed"; color: window.soft }
                Item { Layout.fillWidth: true }
                Label { text: "Scale: "+window.bytes(window.storageMax); color: window.soft }
            }
            Label {
                Layout.fillWidth: true; wrapMode: Text.WordWrap
                text: "Capacity compared with the largest observed device. Partitions, loop and other devices can overlap; do not add these sizes."
                color: window.soft
            }
            ListView {
                Layout.fillWidth: true; Layout.fillHeight: true
                Layout.minimumHeight: 72; clip: true
                model: window.storageVisible
                ScrollBar.vertical: ScrollBar {}
                delegate: Item {
                    required property var modelData
                    width: ListView.view.width-8; height: 64
                    ActionButton {
                        id: storageRow
                        anchors.fill: parent; anchors.bottomMargin: 3
                        text: modelData.name
                        Accessible.name: modelData.name+", "+window.bytes(modelData.capacity_bytes)+", "+window.storageKind(modelData)
                        Accessible.description: window.storageSelected===modelData.name ? "Selected observation" : "Show device observation"
                        onClicked: window.storageSelected=window.storageSelected===modelData.name ? "" : modelData.name
                        background: Rectangle {
                            radius: 12
                            color: window.storageSelected===modelData.name ? window.selection : storageRow.hovered ? window.tonal : "transparent"
                            border.width: storageRow.activeFocus ? 2 : 0
                            border.color: window.focusRing
                        }
                        contentItem: ColumnLayout {
                            spacing: 4
                            RowLayout {
                                Layout.fillWidth: true
                                Glyph { name: "folder"; Layout.preferredWidth: 18; Layout.preferredHeight: 18 }
                                Label { text: modelData.name; color: window.ink; font.weight: Font.Medium; textFormat: Text.PlainText }
                                Label { Layout.fillWidth: true; elide: Text.ElideRight; text: window.storageKind(modelData)==="partition" ? "Partition" : window.storageKind(modelData)==="loop" ? "Loop" : "Block device"; color: window.soft; font.pixelSize: 12 }
                                Label { text: window.bytes(modelData.capacity_bytes); color: window.ink }
                            }
                            Rectangle {
                                Layout.fillWidth: true; Layout.preferredHeight: 7
                                radius: 3.5; color: window.tonal
                                visible: window.available(modelData.capacity_bytes) && modelData.capacity_bytes>=0 && window.storageMax>0
                                Rectangle { height: parent.height; radius: 3.5; color: window.accent; width: parent.visible ? parent.width*Math.min(1,Math.max(0,modelData.capacity_bytes/window.storageMax)) : 0 }
                            }
                        }
                    }
                }
            }
            Label { visible: window.sample.kind==="block_devices" && !window.storageVisible.length; text: "No matching block devices."; color: window.soft }
            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
            RowLayout {
                Layout.fillWidth: true
                Label { Layout.fillWidth: true; text: window.storageDetail ? window.storageDetail.name+" · "+window.bytes(window.storageDetail.capacity_bytes) : "Select a device to review its observed capacity"; elide: Text.ElideRight; textFormat: Text.PlainText; font.weight: Font.DemiBold; color: window.ink }
                ActionButton { text: "Clear"; visible: !!window.storageDetail; onClicked: window.storageSelected="" }
                ActionButton { text: "Analyze folder"; onClicked: window.navigate("Analysis"); enabled: !window.protectedObservation; Accessible.name: "Open owned-folder analysis workspace" }
            }
            Label {
                Layout.fillWidth: true; wrapMode: Text.WordWrap
                text: "Read-only inventory · name is a snapshot label, not a persistent device identity. Filesystem usage, parent relationships and mount state are not inferred."
                color: window.soft; font.pixelSize: 12
            }
            }
            ScrollView {
                id: filesystemScroll
                objectName: "filesystemUsageView"
                visible: window.storageMode===1
                Layout.fillWidth: true; Layout.fillHeight: true
                contentWidth: availableWidth; clip: true
                ColumnLayout {
                    width: filesystemScroll.availableWidth; spacing: 16
                    Label { text: "Filesystem usage"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
                    Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "System root and owned home only. Capacity describes the filesystem, not the size of a folder or partition."; color: window.soft }
                    Label { visible: !window.filesystemRows.length; text: "No filesystem observation yet."; color: window.soft }
                    Repeater {
                        model: window.filesystemRows
                        delegate: ColumnLayout {
                            required property var modelData
                            readonly property var cap: modelData.capacity
                            Layout.fillWidth: true; spacing: 7
                            Label { text: modelData.scope==="root" ? "System root" : "Owned home"; font.pixelSize: 17; font.weight: Font.DemiBold; color: window.ink }
                            Label { text: modelData.filesystem_type ? modelData.filesystem_type : "Filesystem type unavailable"; color: window.soft; textFormat: Text.PlainText }
                            Metric { visible: !!parent.cap; Layout.fillWidth: true; label: "Used / total"; value: parent.cap ? window.bytes(parent.cap.used_bytes)+" / "+window.bytes(parent.cap.total_bytes) : "Unavailable"; fraction: window.filesystemFraction(parent.cap) }
                            Repeater {
                                model: parent.cap ? [{label:"Available",value:parent.cap.available_bytes},{label:"Free (including reserved)",value:parent.cap.free_bytes},{label:"Free but unavailable",value:parent.cap.reserved_bytes}] : []
                                delegate: RowLayout {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    Label { text: modelData.label; color: window.soft; Layout.fillWidth: true }
                                    Label { text: window.bytes(modelData.value); color: window.ink }
                                }
                            }
                            Label { visible: !parent.cap; Layout.fillWidth: true; wrapMode: Text.WordWrap; text: modelData.state==="same_mount_as_root" ? "Same mount as system root. Refer to the root observation; not counted again." : "Unsupported or unavailable. No capacity estimate."; color: window.soft }
                            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                        }
                    }
                    Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: "Free but unavailable = free minus available to unprivileged users. Separate mounts may share a backing filesystem. Do not sum these values. No network mount probing, mount paths or device identity disclosed."; color: window.soft; font.pixelSize: 12 }
                }
            }
        }
    }
    Component {
        id: tablePage
        ColumnLayout {
            spacing: 8
            RowLayout {
                visible: window.destination === "Processes"
                Layout.fillWidth: true
                SearchField {
                    id: processSearch
                    Layout.fillWidth: true
                    placeholderText: "Search process name or PID"
                    text: window.processQuery
                    onTextEdited: window.processQuery = text
                    Accessible.name: "Search processes"
                    maximumLength: 128
                }
                ChoiceBox {
                    objectName: "processSortSelector"
                    Layout.preferredWidth: 140
                    model: ["Memory", "CPU share", "PID"]
                    currentIndex: window.processSort
                    onActivated: window.processSort = currentIndex
                    Accessible.name: "Sort processes by"
                }
            }
            Label {
                visible: window.destination === "Processes"
                text: window.visibleProcessCount + " of " + ((window.sample.rows || []).length) + " processes"
                color: window.soft
            }
            RowLayout {
                Layout.fillWidth: true; Layout.rightMargin: 8; spacing: 8
                Label { Layout.fillWidth: true; text: window.destination==="Processes" ? "Process" : "Block device"; color: window.soft }
                Label { visible: window.destination==="Processes"; Layout.preferredWidth: 68; text: "PID"; color: window.soft }
                Label { Layout.preferredWidth: 120; text: window.destination==="Processes" ? "Resident RAM" : window.destination==="CPU" ? "Utilization" : "Capacity"; color: window.soft }
                Label { visible: window.destination==="Processes"; Layout.preferredWidth: 90; text: "CPU share"; color: window.soft }
                Item { visible: window.destination==="Processes"; Layout.preferredWidth: 44 }
            }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: window.filteredRows
                ScrollBar.vertical: ScrollBar {}
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: 48
                    color: "transparent"
                    RowLayout {
                        anchors.fill: parent
                        anchors.rightMargin: 8
                        spacing: 8
                        Text { Layout.fillWidth: true; text: window.destination==="Processes" ? (modelData.name || "") : (modelData.name || "")+"  ·  "+(modelData.kind || ""); color: window.ink; elide: Text.ElideRight; textFormat: Text.PlainText }
                        Text { visible: window.destination==="Processes"; Layout.preferredWidth: 68; text: String(modelData.pid || ""); color: window.soft; textFormat: Text.PlainText }
                        Text { Layout.preferredWidth: 120; text: window.destination==="Processes" ? window.bytes(modelData.rss_bytes) : window.destination==="CPU" ? window.pct(modelData.percent) : window.bytes(modelData.capacity_bytes); color: window.ink; textFormat: Text.PlainText }
                        ColumnLayout {
                            visible: window.destination==="Processes"; Layout.preferredWidth: 90; spacing: 4
                            Text { text: window.pct(modelData.cpu_percent); color: window.ink; textFormat: Text.PlainText }
                            Rectangle {
                                Layout.fillWidth: true; Layout.preferredHeight: 4; radius: 2; color: window.tonal
                                Rectangle { height: parent.height; width: window.available(modelData.cpu_percent) ? parent.width*Math.min(1,Math.max(0,modelData.cpu_percent/100)) : 0; radius: 2; color: window.accent }
                            }
                        }
                        ActionButton {
                            visible: window.destination==="Processes"; Layout.preferredWidth: 44; Layout.minimumWidth: 44; Layout.maximumWidth: 44; Layout.preferredHeight: 44
                            enabled: !telemetry.busy && modelData.pid>0
                            Accessible.name: "Inspect current PID "+modelData.pid
                            contentItem: Item { Glyph { name: "search"; tone: window.ink; width: 20; height: 20; anchors.centerIn: parent } }
                            onClicked: {
                                window.inspectPid=String(modelData.pid)
                                window.navigate("Inspector")
                                telemetry.inspectProcess(window.inspectPid)
                            }
                        }
                    }
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: window.line }
                }
            }
            ActionButton {
                visible: window.destination==="Processes"
                text: "Inspect a process by PID"
                enabled: !telemetry.busy
                onClicked: window.navigate("Inspector")
            }
            Label { visible: window.destination==="Processes" && !telemetry.busy && window.visibleProcessCount===0; text: "No matching processes"; color: window.soft }
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; text: window.destination==="Processes" ? "Same-user samples · CPU share across all logical CPUs · RSS is not additive" : window.destination==="Storage" ? "Raw block capacities · partitions may overlap · not filesystem free space" : "Utilization from kernel counter deltas"; color: window.soft }
        }
    }
}
