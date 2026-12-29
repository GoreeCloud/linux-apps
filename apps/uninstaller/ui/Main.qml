import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ApplicationWindow {
    id: window
    width: 1100
    height: 740
    minimumWidth: 760
    minimumHeight: 540
    visible: true
    title: "GoreeCloud Uninstaller"
    property bool darkMode: false
    property string query: ""
    property string selectedId: ""
    property int filterIndex: 0
    property int sourceIndex: 0
    property int sortIndex: 0
    readonly property var theme: designTokens.semantic[darkMode ? "dark" : "light"]
    readonly property var brand: designTokens.accent[darkMode ? "dark" : "light"]
    readonly property color canvas: theme.canvas
    readonly property color ink: theme.text
    readonly property color muted: theme["text-soft"]
    readonly property color surface: theme.surface
    readonly property color line: theme["outline-soft"]
    readonly property color selection: brand["brand-container"]
    readonly property color accent: brand.brand
    readonly property int radiusSmall: parseInt(designTokens.radius.sm)
    readonly property int radiusMedium: parseInt(designTokens.radius.md)
    readonly property int radiusLarge: parseInt(designTokens.radius.lg)
    readonly property color tonal: theme["surface-tonal"]
    component GcButton: Button {
        id: control
        property bool primary: false
        implicitHeight: 42
        leftPadding: 14; rightPadding: 14
        font.weight: Font.Medium
        opacity: enabled ? 1 : 0.55
        contentItem: Text {
            text: control.text; font: control.font
            color: control.primary ? window.brand["on-brand"] : window.ink
            horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
        }
        background: Rectangle {
            radius: window.radiusMedium
            color: control.primary ? window.accent : (control.checked || control.down ? window.selection : control.hovered ? window.tonal : window.surface)
            border.width: control.activeFocus ? 2 : 1
            border.color: control.activeFocus ? window.theme["focus-ring"] : (control.primary ? window.accent : window.line)
        }
    }
    component GcTextField: TextField {
        id: field
        implicitHeight: 44
        leftPadding: 16; rightPadding: 16
        color: window.ink; placeholderTextColor: window.muted
        selectionColor: window.accent; selectedTextColor: window.brand["on-brand"]
        background: Rectangle {
            radius: window.radiusMedium; color: window.surface
            border.width: field.activeFocus ? 2 : 1
            border.color: field.activeFocus ? window.accent : window.line
        }
    }
    component GcComboBox: ComboBox {
        id: combo
        implicitHeight: 44; leftPadding: 14; rightPadding: 30
        font.weight: Font.Medium
        background: Rectangle {
            radius: window.radiusMedium; color: combo.down || combo.hovered ? window.tonal : window.surface
            border.width: combo.activeFocus ? 2 : 1
            border.color: combo.activeFocus ? window.accent : window.line
        }
        contentItem: Text {
            text: combo.displayText; font: combo.font; color: window.ink
            verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight
        }
        indicator: Text {
            x: combo.width-width-13; y: (combo.height-height)/2
            text: "⌄"; color: window.muted; font.pixelSize: 17
        }
        popup.background: Rectangle {
            radius: window.radiusMedium; color: window.surface; border.color: window.line
        }
    }
    component GcCheckBox: CheckBox {
        id: check
        implicitHeight: 36
        indicator: Rectangle {
            x: check.leftPadding; y: (check.height-height)/2
            width: 22; height: 22; radius: 7
            color: check.checked ? window.accent : window.surface
            border.width: check.activeFocus ? 2 : 1
            border.color: check.activeFocus ? window.accent : window.line
            Text { anchors.centerIn: parent; text: check.checked ? "✓" : ""; color: window.brand["on-brand"]; font.weight: Font.Bold }
        }
    }
    component GcSwitch: Switch {
        id: toggle
        implicitHeight: 40
        indicator: Rectangle {
            x: toggle.leftPadding; y: (toggle.height-height)/2
            width: 42; height: 24; radius: 12
            color: toggle.checked ? window.accent : window.tonal
            border.color: toggle.activeFocus ? window.accent : window.line
            Rectangle {
                width: 18; height: 18; radius: 9
                x: toggle.checked ? parent.width-width-3 : 3; y: 3
                color: toggle.checked ? window.brand["on-brand"] : window.muted
            }
        }
    }
    component GcDialog: Dialog {
        id: panel
        padding: 20
        background: Rectangle {
            radius: window.radiusLarge; color: window.surface
            border.color: window.line
        }
        header: Label {
            text: panel.title; color: window.ink; font.pixelSize: 21
            font.weight: Font.DemiBold; padding: 20; bottomPadding: 10
        }
        footer: Item {
            implicitHeight: 62
            GcButton {
                anchors.right: parent.right; anchors.rightMargin: 20
                anchors.verticalCenter: parent.verticalCenter
                text: "Close"; onClicked: panel.close()
            }
        }
    }
    readonly property var selected: backend.rows.find(r => r.id === selectedId) || ({})
    readonly property var plan: backend.preview.target && backend.preview.target.id === selectedId ? backend.preview : ({})
    readonly property var fileEvidence: backend.evidence.target && backend.evidence.target.id === selectedId ? backend.evidence : ({})
    readonly property int fileEvidenceCount: (fileEvidence.rows || []).length
    readonly property var dependencyEvidence: backend.dependencies.target && backend.dependencies.target.id === selectedId ? backend.dependencies : ({})
    readonly property int directDependencyCount: (dependencyEvidence.direct || []).length
    readonly property int reverseDependencyCount: (dependencyEvidence.reverse || []).length
    property bool reverseRelations: false
    property string serviceQuery: ""
    property int serviceType: 0
    readonly property int serviceCount: (backend.services.rows || []).length
    readonly property var filteredServices: (backend.services.rows || []).filter(r => (serviceType===0 || r.unit.endsWith(["",".service",".socket",".timer"][serviceType])) && (r.unit+" "+(r.unit_file_state || "")+" "+(r.active_state || "")+" "+(r.package_candidates || []).join(" ")).toLowerCase().includes(serviceQuery.trim().toLowerCase()))
    readonly property int filteredServiceCount: filteredServices.length
    readonly property int launcherCount: (backend.launchers.rows || []).length
    function canNavigateLauncher(row) {
        return !backend.busy && backend.launchers.ownership_state==="observed"
            && row.ownership_record_matched===true
            && backend.rows.some(p=>p.source==="dpkg" && p.id===row.package_id)
    }
    readonly property int navigableLauncherCount: filteredLaunchers.filter(r=>canNavigateLauncher(r)).length
    readonly property bool launcherWarningVisible: launcherWarning.visible
    function firstLauncherEnabled() {
        const item=appLauncherList.itemAtIndex(0)
        return item ? item.enabled : null
    }
    property bool showAllLaunchers: false
    property string launcherQuery: ""
    readonly property var filteredLaunchers: (backend.launchers.rows || []).filter(r => (showAllLaunchers || (!r.hidden && !r.no_display && !r.desktop_restricted)) && (r.name+" "+r.desktop_id+" "+(r.package_id || "")+" "+r.categories.join(" ")).toLowerCase().includes(launcherQuery.trim().toLowerCase()))
    readonly property var filtered: {
        const q=query.trim().toLowerCase()
        let result=backend.rows.filter(r => (!q || (r.id+" "+r.version+" "+r.source+" "+r.scope).toLowerCase().includes(q))
                   && (sourceIndex===0 || r.source===["","dpkg","flatpak","snap","rpm","pacman"][sourceIndex])
                   && (filterIndex===0 || (filterIndex===1 ? !r.protected_or_uncertain : r.protected_or_uncertain)))
        if(sortIndex===1) result.sort((a,b) => (b.installed_kib ?? -1)-(a.installed_kib ?? -1) || a.id.localeCompare(b.id))
        return result
    }
    readonly property int visibleCount: filtered.length
    color: canvas
    palette.window: canvas
    palette.windowText: ink
    palette.text: ink
    palette.base: surface
    palette.button: surface
    palette.buttonText: ink
    palette.highlight: accent
    palette.highlightedText: brand["on-brand"]
    function sizeText(value) {
        return typeof value === "number" && isFinite(value) ? (value/1024).toFixed(1)+" MiB" : "Unknown"
    }
    function choose(id) {
        if(backend.busy) return
        selectedId=id
        backend.clearPreview()
    }
    GcDialog {
        id: serviceDialog
        title: "System services"
        modal: true
        anchors.centerIn: parent
        width: Math.min(window.width-48,760)
        height: Math.min(window.height-48,600)
        ColumnLayout {
            anchors.fill: parent; spacing: 8
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.muted; text: "Read-only system services, sockets and timers. Package candidates are records, not verified effective owners. No service controls." }
            RowLayout {
                Layout.fillWidth: true
                GcTextField { Layout.fillWidth: true; placeholderText: "Search unit, state or package"; text: window.serviceQuery; onTextEdited: window.serviceQuery=text; Accessible.name: "Search system services" }
                GcComboBox { model: ["All units","Services","Sockets","Timers"]; currentIndex: window.serviceType; onActivated: window.serviceType=currentIndex; Accessible.name: "Filter system unit type" }
            }
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.muted; text: backend.busy ? "Reading system unit records…" : (backend.error || window.filteredServiceCount+" of "+window.serviceCount+" units · files: "+(backend.services.unit_files_state || "unknown")+" · runtime: "+(backend.services.runtime_state || "unknown")+" · ownership: "+(backend.services.ownership_state || "unknown")) }
            ListView {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true
                model: window.filteredServices
                ScrollBar.vertical: ScrollBar {}
                delegate: ItemDelegate {
                    required property var modelData
                    width: ListView.view.width; height: 78
                    enabled: !backend.busy && !!modelData.package_candidates && modelData.package_candidates.length===1 && backend.rows.some(p=>p.id===modelData.package_candidates[0])
                    Accessible.name: modelData.unit+", "+(modelData.active_state || "runtime unknown")
                    onClicked: { serviceDialog.close(); window.choose(modelData.package_candidates[0]) }
                    contentItem: ColumnLayout {
                        spacing: 2
                        Label { Layout.fillWidth: true; text: modelData.unit; textFormat: Text.PlainText; elide: Text.ElideRight; color: window.ink; font.weight: Font.DemiBold }
                        Label { Layout.fillWidth: true; text: (modelData.unit_file_state || "file state unknown")+" · "+(modelData.load_state || "load unknown")+" · "+(modelData.active_state || "runtime unknown")+(modelData.sub_state ? " / "+modelData.sub_state : ""); textFormat: Text.PlainText; elide: Text.ElideRight; color: window.muted }
                        Label { Layout.fillWidth: true; text: modelData.package_candidates ? "Package candidates: "+modelData.package_candidates.join(", ") : "Package association unknown"; textFormat: Text.PlainText; elide: Text.ElideRight; color: window.muted; font.pixelSize: 12 }
                    }
                }
            }
        }
    }
    GcDialog {
        id: appDialog
        title: "System applications"
        modal: true
        anchors.centerIn: parent
        width: Math.min(window.width-48,680)
        height: Math.min(window.height-48,580)
        ColumnLayout {
            anchors.fill: parent
            spacing: 8
            Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.muted; text: "System desktop-entry evidence only. No application will be launched. User and other package sources are not scanned." }
            GcTextField { Layout.fillWidth: true; placeholderText: "Search name, package or category"; text: window.launcherQuery; onTextEdited: window.launcherQuery=text; Accessible.name: "Search system applications" }
            GcCheckBox { text: "Include hidden and desktop-restricted entries"; checked: window.showAllLaunchers; onToggled: window.showAllLaunchers=checked }
            RowLayout {
                Layout.fillWidth: true
                Label { Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.muted; text: backend.busy ? "Reading system launcher records…" : (backend.error || window.filteredLaunchers.length+" of "+window.launcherCount+" recorded launchers") }
                GcButton { text: "Retry"; enabled: !backend.busy; onClicked: backend.inspectLaunchers(); Accessible.name: "Retry application inspection" }
            }
            Label {
                id: launcherWarning
                Layout.fillWidth: true; wrapMode: Text.WordWrap
                visible: !backend.busy && !!backend.launchers.kind && backend.launchers.ownership_state!=="observed"
                color: window.theme.warning
                text: backend.launchers.ownership_state==="timed_out" ? "Ownership lookup timed out twice. Application names are available; package navigation is disabled." : "Ownership records unavailable. Application names are available; package navigation is disabled."
            }
            ListView {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true
                id: appLauncherList
                model: window.filteredLaunchers
                ScrollBar.vertical: ScrollBar {}
                delegate: ItemDelegate {
                    required property var modelData
                    width: ListView.view.width; height: 66
                    enabled: window.canNavigateLauncher(modelData)
                    Accessible.name: modelData.name+", "+(modelData.package_id || "ownership uncertain")
                    onClicked: { if(window.canNavigateLauncher(modelData)) { appDialog.close(); window.choose(modelData.package_id) } }
                    contentItem: ColumnLayout {
                        spacing: 2
                        Label { Layout.fillWidth: true; text: modelData.name; textFormat: Text.PlainText; elide: Text.ElideRight; color: window.ink; font.weight: Font.DemiBold }
                        Label { Layout.fillWidth: true; text: (modelData.package_id ? modelData.package_id+(backend.rows.some(p=>p.source==="dpkg" && p.id===modelData.package_id) ? "" : " · Refresh package inventory") : "Ownership uncertain")+" · "+modelData.categories.join(", "); textFormat: Text.PlainText; elide: Text.ElideRight; color: window.muted; font.pixelSize: 12 }
                        Label { Layout.fillWidth: true; text: modelData.icon_theme_name ? "Icon: "+modelData.icon_theme_name : "No safe theme icon name"; textFormat: Text.PlainText; elide: Text.ElideRight; color: window.muted; font.pixelSize: 12 }
                    }
                }
            }
        }
    }
    readonly property bool applicationDialogVisible: appDialog.visible
    readonly property bool serviceDialogVisible: serviceDialog.visible
    readonly property int filteredLauncherCount: filteredLaunchers.length
    function openApplications() {
        if(backend.busy) return
        launcherQuery=""; showAllLaunchers=false
        appDialog.open(); backend.inspectLaunchers()
    }
    function openServices() {
        if(backend.busy) return
        serviceQuery=""; serviceType=0
        serviceDialog.open(); backend.inspectServices()
    }
    function closeApplications() { appDialog.close() }
    function closeServices() { serviceDialog.close() }
    Component.onCompleted: backend.refresh()
    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 24
        spacing: 10
        RowLayout {
            Layout.fillWidth: true
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                Label { text: "Uninstaller"; font.pixelSize: 32; font.weight: Font.DemiBold; color: window.ink }
                Label { text: backend.busy ? "Reading local software…" : backend.rows.length ? backend.rows.length.toLocaleString(Qt.locale())+" installed entries" : "Local software inventory"; color: window.muted; font.pixelSize: 13 }
            }
            GcButton {
                text: "Applications"
                enabled: !backend.busy
                onClicked: window.openApplications()
                Accessible.name: "Inspect system graphical applications"
            }
            GcButton {
                text: "Services"
                enabled: !backend.busy
                onClicked: window.openServices()
                Accessible.name: "Inspect system services"
            }
            GcSwitch { text: "Dark"; checked: window.darkMode; onToggled: window.darkMode=checked; Accessible.name: "Dark appearance" }
            GcButton {
                text: backend.busy ? "Reading…" : "Refresh"
                primary: true
                enabled: !backend.busy
                onClicked: { window.selectedId=""; backend.refresh() }
                Accessible.name: "Refresh installed packages"
            }
        }
        Label {
            Layout.fillWidth: true
            text: "Preview only — applications and personal files will not be removed."
            color: window.muted
            wrapMode: Text.WordWrap
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
        RowLayout {
            Layout.fillWidth: true
            GcTextField {
                Layout.fillWidth: true
                placeholderText: "Search packages or versions"
                text: window.query
                onTextEdited: window.query=text
                maximumLength: 128
                Accessible.name: "Search installed packages"
            }
            GcComboBox {
                Layout.preferredWidth: 170
                model: ["All entries","APT reviewable","Protected / uncertain"]
                currentIndex: window.filterIndex
                onActivated: window.filterIndex=currentIndex
                Accessible.name: "Filter package protection"
            }
            GcComboBox {
                Layout.preferredWidth: 112
                model: ["Name","Size"]
                currentIndex: window.sortIndex
                onActivated: window.sortIndex=currentIndex
                Accessible.name: "Sort packages"
            }
        }
        RowLayout {
            Layout.fillWidth: true
            GcComboBox {
                Layout.preferredWidth: 135
                model: ["All sources","dpkg","Flatpak","Snap","RPM","Pacman"]
                currentIndex: window.sourceIndex
                onActivated: window.sourceIndex=currentIndex
                Accessible.name: "Filter package source"
            }
            Label { Layout.fillWidth: true; text: backend.error.length && !backend.rows.length ? "Inventory unavailable" : window.visibleCount+" of "+backend.rows.length+" entries"; color: window.muted }
            Label { text: backend.busy ? "Reading local state…" : "Read-only"; color: window.muted }
        }
        Label {
            visible: backend.error.length>0
            text: backend.error
            color: window.theme.warning
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
        }
        Label {
            Layout.fillWidth: true
            text: backend.sources.map(s => s.source+" "+s.scope+": "+(s.state==="observed"?s.count:s.state.replace("_"," "))).join("  ·  ")
            color: window.muted
            wrapMode: Text.WordWrap
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 16
            ColumnLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 4
                RowLayout {
                    Layout.fillWidth: true
                    Label { Layout.fillWidth: true; text: "Package / version"; color: window.muted }
                    Label { Layout.preferredWidth: 84; text: "Size"; color: window.muted }
                }
                Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                ListView {
                    id: packages
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    clip: true
                    model: window.filtered
                    ScrollBar.vertical: ScrollBar {}
                    delegate: ItemDelegate {
                        id: entry
                        required property var modelData
                        width: ListView.view.width
                        height: 56
                        enabled: !backend.busy
                        highlighted: window.selectedId===modelData.id
                        Accessible.name: modelData.id+", version "+modelData.version+(modelData.protected_or_uncertain?", protected or uncertain":"")
                        onClicked: window.choose(modelData.id)
                        background: Rectangle {
                            color: entry.highlighted ? window.selection : entry.hovered ? window.theme["surface-tonal"] : "transparent"
                            radius: parseInt(designTokens.radius.sm)
                            border.width: entry.activeFocus ? 2 : 0
                            border.color: window.accent
                        }
                        contentItem: RowLayout {
                            spacing: 8
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                Text { Layout.fillWidth: true; text: entry.modelData.name; elide: Text.ElideRight; textFormat: Text.PlainText; font.weight: Font.DemiBold; color: window.ink }
                                Text { Layout.fillWidth: true; text: entry.modelData.source+" · "+entry.modelData.scope+" · "+entry.modelData.version+(entry.modelData.protected_or_uncertain?" · Uncertain":""); elide: Text.ElideRight; textFormat: Text.PlainText; color: window.muted; font.pixelSize: 12 }
                            }
                            Text { Layout.preferredWidth: 84; text: window.sizeText(entry.modelData.installed_kib); color: window.ink; font.pixelSize: 12 }
                        }
                    }
                }
                Label { visible: window.visibleCount===0 && !backend.busy; text: backend.error.length ? "Inventory could not be loaded — use Refresh to retry." : "No matching packages"; color: window.muted; Layout.fillWidth: true; wrapMode: Text.WordWrap }
            }
            Rectangle { Layout.preferredWidth: 1; Layout.fillHeight: true; color: window.line }
            ScrollView {
                Layout.preferredWidth: window.width<900 ? 280 : 350
                Layout.fillHeight: true
                contentWidth: availableWidth
                ColumnLayout {
                    width: parent.width
                    spacing: 12
                    Label { text: "Package details"; font.pixelSize: 20; font.weight: Font.DemiBold; color: window.ink }
                    Label {
                        visible: !window.selected.id
                        text: "Select a package to inspect its version, source and removal impact."
                        Layout.fillWidth: true
                        color: window.muted
                        wrapMode: Text.WordWrap
                    }
                    ColumnLayout {
                        visible: !!window.selected.id
                        Layout.fillWidth: true
                        spacing: 8
                        Label { text: window.selected.id || ""; textFormat: Text.PlainText; Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; font.pixelSize: 18; font.weight: Font.DemiBold; color: window.ink }
                        Repeater {
                            model: [{label:"Version",value:window.selected.version || "Unknown"},{label:"Source",value:(window.selected.source || "")+" / "+(window.selected.scope || "")},{label:"Installed size",value:window.sizeText(window.selected.installed_kib)}]
                            ColumnLayout {
                                required property var modelData
                                Layout.fillWidth: true
                                spacing: 2
                                Label { text: modelData.label; color: window.muted; font.pixelSize: 12 }
                                Label { text: modelData.value; textFormat: Text.PlainText; Layout.fillWidth: true; wrapMode: Text.WrapAnywhere; color: window.ink }
                            }
                        }
                        Label { visible: !!window.selected.protected_or_uncertain; text: window.selected.source==="dpkg" ? "Protected or uncertain — simulation blocked." : "Inventory only — native removal preview not qualified for this source."; color: window.theme.warning; Layout.fillWidth: true; wrapMode: Text.WordWrap }
                        GcButton {
                            text: "Preview removal"
                            primary: true
                            Layout.fillWidth: true
                            enabled: !backend.busy && !!window.selected.id && window.selected.source==="dpkg" && !window.selected.protected_or_uncertain
                            onClicked: backend.simulate(window.selectedId)
                            Accessible.name: "Simulate removal without changes"
                        }
                        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                        Label { text: "Removal impact"; color: window.ink; font.weight: Font.DemiBold }
                        Label {
                            text: window.plan.kind ? (window.plan.state==="blocked" ? "Blocked: protected dependency" : "Simulation complete · review only") : "No simulation for this selection."
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.plan.state==="blocked" ? window.theme.warning : window.muted
                        }
                        Label { visible: !!window.plan.kind; text: (window.plan.affected || []).length+" affected packages · "+window.sizeText(window.plan.reported_installed_kib)+" reported"; Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.ink }
                        ListView {
                            visible: !!window.plan.kind
                            Layout.fillWidth: true
                            Layout.preferredHeight: Math.min(220, (window.plan.affected || []).length*40)
                            clip: true
                            model: window.plan.affected || []
                            ScrollBar.vertical: ScrollBar {}
                            delegate: Label {
                                required property var modelData
                                width: ListView.view.width
                                height: 40
                                text: modelData.id+(modelData.protected_or_uncertain?" · Protected":"")
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                verticalAlignment: Text.AlignVCenter
                                color: window.ink
                            }
                        }
                        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                        Label { text: "DeepScan · recorded paths"; color: window.ink; font.weight: Font.DemiBold }
                        GcButton {
                            text: "Inspect package manifest"
                            Layout.fillWidth: true
                            enabled: !backend.busy && !!window.selected.id && window.selected.source==="dpkg"
                            onClicked: backend.scan(window.selectedId,false)
                            Accessible.name: "Inspect package file records without reading files"
                        }
                        GcButton {
                            text: "Observe system file metadata"
                            Layout.fillWidth: true
                            enabled: !backend.busy && !!window.selected.id && window.selected.source==="dpkg"
                            onClicked: backend.scan(window.selectedId,true)
                            Accessible.name: "Observe system file metadata without opening file contents"
                        }
                        Label {
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.muted
                            text: window.fileEvidence.kind ? window.fileEvidenceCount+" recorded paths · "+(window.fileEvidence.system_metadata_requested ? "bounded system metadata; exclusive ownership unverified" : "existence and exclusive ownership unverified") : "No manifest inspection for this selection."
                        }
                        Label {
                            visible: !!window.fileEvidence.kind
                            text: Object.keys(window.fileEvidence.categories || {}).map(k=>k.replace(/_/g," ")+": "+window.fileEvidence.categories[k]).join(" · ")
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.muted
                        }
                        ListView {
                            visible: !!window.fileEvidence.kind
                            Layout.fillWidth: true
                            Layout.preferredHeight: Math.min(240,window.fileEvidenceCount*64)
                            clip: true
                            model: window.fileEvidence.rows || []
                            ScrollBar.vertical: ScrollBar {}
                            delegate: Label {
                                required property var modelData
                                width: ListView.view.width; height: 64
                                text: modelData.path+"\n"+modelData.category.replace(/_/g," ")+(modelData.filesystem_observation ? "\n"+modelData.filesystem_observation.state.replace(/_/g," ")+" · "+modelData.filesystem_observation.file_type+(modelData.filesystem_observation.shared_or_directory ? " · shared or directory" : "")+(modelData.filesystem_observation.recorded_owner_ids ? " · "+modelData.filesystem_observation.recorded_owner_ids.length+" recorded owners" : "") : "")
                                textFormat: Text.PlainText; elide: Text.ElideRight; color: window.ink
                                Accessible.name: modelData.path+", "+modelData.category
                            }
                        }
                        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: window.line }
                        Label { text: "Dependency intelligence"; color: window.ink; font.weight: Font.DemiBold }
                        GcButton {
                            text: "Inspect relationships"
                            Layout.fillWidth: true
                            enabled: !backend.busy && !!window.selected.id && window.selected.source==="dpkg"
                            onClicked: backend.inspectDependencies(window.selectedId)
                            Accessible.name: "Inspect declared package relationships"
                        }
                        Label {
                            Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.muted
                            text: window.dependencyEvidence.kind ? window.directDependencyCount+" direct groups · "+window.reverseDependencyCount+" reverse references" : "No relationship inspection for this selection."
                        }
                        Label { visible: !!window.dependencyEvidence.kind; Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.muted; text: "Candidate references only. Versions, architecture, alternatives and actual removal impact are not resolved." }
                        RowLayout {
                            visible: !!window.dependencyEvidence.kind
                            Layout.fillWidth: true
                            GcButton { text: "Direct"; checkable: true; checked: !window.reverseRelations; onClicked: window.reverseRelations=false; Layout.fillWidth: true }
                            GcButton { text: "Reverse"; checkable: true; checked: window.reverseRelations; onClicked: window.reverseRelations=true; Layout.fillWidth: true }
                        }
                        ListView {
                            visible: !!window.dependencyEvidence.kind
                            Layout.fillWidth: true
                            Layout.preferredHeight: Math.min(260,(window.reverseRelations ? window.reverseDependencyCount : window.directDependencyCount)*76)
                            clip: true
                            model: window.reverseRelations ? (window.dependencyEvidence.reverse || []) : (window.dependencyEvidence.direct || [])
                            ScrollBar.vertical: ScrollBar {}
                            delegate: ColumnLayout {
                                required property var modelData
                                width: ListView.view.width; height: 76; spacing: 2
                                Label { Layout.fillWidth: true; text: (window.reverseRelations ? modelData.owner+" · " : "")+modelData.relation.replace(/_/g," "); textFormat: Text.PlainText; elide: Text.ElideRight; color: window.muted; font.pixelSize: 12 }
                                Label { Layout.fillWidth: true; text: modelData.expression; textFormat: Text.PlainText; elide: Text.ElideRight; color: window.ink }
                                Label { Layout.fillWidth: true; text: "Candidates: "+modelData.alternatives.map(a=>a.candidate_ids.length?a.candidate_ids.join(", "):"none observed").join(" | "); textFormat: Text.PlainText; elide: Text.ElideRight; color: window.muted; font.pixelSize: 12; Accessible.name: text }
                            }
                        }
                        Label { text: "Personal data and configuration retained. Reclaimable space is unknown. No execution authorization."; Layout.fillWidth: true; wrapMode: Text.WordWrap; color: window.muted }
                    }
                }
            }
        }
    }
}
