import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ApplicationWindow {
    id:win
    width:1080;height:740;minimumWidth:480;minimumHeight:420
    title:"Noteflow"
    visible:true
    property color canvas:"#F7F7F7"
    property color surface:"#FFFFFF"
    property color tonal:"#EEEEEE"
    property color ink:"#202020"
    property color soft:"#525252"
    property color outline:"#D2D2D2"
    color:canvas
    property var notes:[]
    property string view:"active"
    property string appliedQuery:""
    property string pendingQuery:""
    property bool listMode:false
    property string status:"Loading local notes…"
    property var editing:null
    NotePalette { id:notePalette }
    ListModel { id:listItems }
    property string noteKind:"text"
    property int itemVersion:0
    property bool editorWritable:!localBridge.busy&&(!editing||!editing.trashed)
    function checklistItems(){
        let items=[]
        for(let i=0;i<listItems.count;i++){
            let row=listItems.get(i)
            items.push({text:row.itemText,checked:row.done})
        }
        return items
    }
    function checklistValid(){
        if(listItems.count===0||listItems.count>100)return false
        for(let i=0;i<listItems.count;i++)if(!listItems.get(i).itemText.trim())return false
        return true
    }
    function changedItems(){itemVersion++}
    function sameItems(){
        return JSON.stringify(checklistItems())===JSON.stringify(editing.items.map(i=>({text:i.text,checked:i.checked})))
    }
    property bool canSave: editorWritable && (noteKind==="checklist" ? (itemVersion>=0&&checklistValid()) : titleField.text.trim().length>0||bodyField.text.trim().length>0)
    property bool dirty: editor.visible && (editing ?
        titleField.text!==editing.title || notePalette.names[colorChoice.currentIndex]!==editing.color ||
            (noteKind==="checklist" ? (itemVersion>=0&&!sameItems()) : bodyField.text!==editing.body)
        : titleField.text.length>0 || bodyField.text.length>0 || colorChoice.currentIndex!==0 ||
            (noteKind==="checklist"&&itemVersion>=0&&checklistItems().some(i=>i.text.length>0||i.checked)))
    property int testStep:0
    property var testNote:null
    property var testChecklist:null
    function send(r){
        if(!localBridge.request(r)){status="Local operation unavailable or busy.";return false}
        return true
    }
    function refresh(){
        pendingQuery=view==="active"?search.text.trim():""
        if(pendingQuery.length>0)send({action:"search",query:pendingQuery})
        else send({action:"list",view:view})
    }
    function openNote(n){send({action:"show",id:n.id})}
    function newNote(kind){
        editing=null;noteKind=kind||"text";titleField.text="";bodyField.text=""
        colorChoice.currentIndex=0;listItems.clear()
        if(noteKind==="checklist")listItems.append({itemText:"",done:false})
        changedItems();status="New local "+(noteKind==="checklist"?"checklist":"note")
        editor.open();titleField.forceActiveFocus()
    }
    function loadEditor(n){
        editing=n;noteKind=n.kind;titleField.text=n.title
        bodyField.text=n.kind==="text"?n.body:""
        colorChoice.currentIndex=notePalette.index(n.color)
        listItems.clear()
        for(const item of n.items)listItems.append({itemText:item.text,done:item.checked})
        changedItems();editor.open();titleField.forceActiveFocus()
    }
    function save(){
        if(!canSave)return
        const r={action:editing?"edit":"create",title:titleField.text,kind:noteKind,
            body:noteKind==="text"?bodyField.text:"",items:noteKind==="checklist"?checklistItems():[],
            color:notePalette.names[colorChoice.currentIndex]}
        if(editing){r.id=editing.id;r.revision=editing.revision}
        send(r)
    }
    function selectView(v){
        view=v;search.text="";appliedQuery="";notes=[];refresh()
    }
    onClosing:function(close){
        if(localBridge.busy||editor.visible){close.accepted=false;status="Finish the local operation or discard the open editor first."}
    }
    Component.onCompleted: {
        if(selfTest){testStep=1;send({action:"create",title:"Synthetic A",body:"Coffee and ideas"})}
        else refresh()
    }
    Connections{
        target:localBridge
        function onCompleted(action,ok,result,message){
            if(!ok){status=message;if(selfTest)Qt.exit(4);return}
            if(selfTest){
                if(testStep===1){testNote=result;testStep=2;send({action:"create",title:"Synthetic B",body:"A long note with several lines.\nSecond line.\nThird line.\nFourth line."});return}
                if(testStep===2){testStep=20;send({action:"create",title:"Synthetic C",body:"Short note"});return}
                if(testStep===20){testStep=21;send({action:"create",title:"Synthetic D",body:"Another long note.\nThis text deliberately has several lines.\nTesting masonry spacing.\nFourth line.\nFifth line."});return}
                if(testStep===21){testStep=3;send({action:"state",id:testNote.id,revision:testNote.revision,operation:"pin"});return}
                if(testStep===3){testNote=result;testStep=4;send({action:"list",view:"active"});return}
                if(testStep===4){
                    notes=result
                    if(notes.length!==4||!notes[0].pinned){Qt.exit(5);return}
                    geometryTimer.start();return
                }
                if(testStep===5){if(result.body!=="Coffee and ideas"){Qt.exit(6);return}
                    loadEditor(result);bodyField.text="Updated tea note";colorChoice.currentIndex=1
                    if(!dirty){Qt.exit(10);return}
                    testStep=6;win.save();return}
                if(testStep===6){editor.close();testStep=7;send({action:"search",query:"tea"});return}
                if(testStep===7){
                    if(result.length!==1||result[0].body!=="Updated tea note"||result[0].color!=="iris"){Qt.exit(7);return}
                    newNote("checklist");titleField.text="Synthetic checklist";colorChoice.currentIndex=4
                    listItems.setProperty(0,"itemText","Purchase beans")
                    listItems.append({itemText:"Review agenda",done:false});changedItems()
                    testStep=30;save();return
                }
                if(testStep===30){
                    if(result.kind!=="checklist"||result.color!=="moss"||result.item_count!==2||result.checked_count!==0){Qt.exit(11);return}
                    testChecklist=result;editor.close();testStep=31;send({action:"show",id:result.id});return
                }
                if(testStep===31){
                    loadEditor(result)
                    if(dirty||listItems.count!==2){Qt.exit(12);return}
                    listItems.setProperty(0,"done",true);listItems.move(0,1,1);changedItems()
                    if(!dirty){Qt.exit(13);return}
                    testStep=32;save();return
                }
                if(testStep===32){
                    if(result.checked_count!==1||result.items[1].text!=="Purchase beans"||!result.items[1].checked){Qt.exit(14);return}
                    editor.close();testStep=33;send({action:"search",query:"beans"});return
                }
                if(testStep===33){
                    if(result.length!==1||result[0].id!==testChecklist.id||result[0].color!=="moss"||result[0].checked_count!==1){Qt.exit(15);return}
                    testStep=34;send({action:"list",view:"active"});return
                }
                if(testStep===34){
                    if(result.length!==5){Qt.exit(16);return}
                    notes=result;win.width=1080;finalGeometry.start();return
                }
            }
            if(action==="list"||action==="search"){
                notes=result;appliedQuery=pendingQuery;status=notes.length===200?"Showing first 200 notes · local only":"Stored locally · "+notes.length+" notes"
            }else if(action==="show"){
                status="Opened locally";loadEditor(result)
            }else{
                if(editor.visible)editor.close()
                if(action==="create"){view="active";search.text="";appliedQuery="";notes=[]}
                status="Saved locally";refresh()
            }
        }
    }
    Timer{
        id:geometryTimer;interval:300
        onTriggered:{
            if(pinned.columns<2||!pinned.geometryValid()||!recent.geometryValid()){Qt.exit(8);return}
            win.width=500;secondGeometry.start()
        }
    }
    Timer{
        id:secondGeometry;interval:300
        onTriggered:{
            if(pinned.columns!==1||!pinned.geometryValid()||!recent.geometryValid()){Qt.exit(9);return}
            testStep=5;send({action:"show",id:testNote.id})
        }
    }
    Timer {
        id:finalGeometry;interval:300
        onTriggered:{
            if(!pinned.geometryValid()||!recent.geometryValid()||recent.notes.length!==4){Qt.exit(17);return}
            console.log("Noteflow desktop self-test passed: five persisted notes, responsive masonry, note colors, checklist create/reorder/completion and indexed search.")
            Qt.exit(0)
        }
    }
    Shortcut{sequence:"Ctrl+N";enabled:!localBridge.busy&&!editor.visible;onActivated:win.newNote("text")}
    Shortcut{sequence:"Ctrl+Shift+N";enabled:!localBridge.busy&&!editor.visible;onActivated:win.newNote("checklist")}
    Shortcut{sequence:"Ctrl+F";enabled:!editor.visible;onActivated:search.forceActiveFocus()}
    ColumnLayout{
        anchors.fill:parent;anchors.margins:24;spacing:16
        RowLayout{
            Layout.fillWidth:true;spacing:12
            ColumnLayout{
                spacing:2
                Label{text:"Noteflow";font.pixelSize:26;font.weight:Font.DemiBold;color:ink}
                Label{text:"Your notes. Only on this device.";font.pixelSize:12;color:soft}
            }
            Item{Layout.fillWidth:true}
            Button{text:"Checklist";enabled:!localBridge.busy;onClicked:win.newNote("checklist");Accessible.name:"Create a checklist"}
            Button{text:"New note";enabled:!localBridge.busy;onClicked:win.newNote("text");Accessible.name:"Create a new note"}
        }
        RowLayout{
            Layout.fillWidth:true;spacing:8
            TextField{
                id:search;Layout.fillWidth:true;placeholderText:"Search notes · Enter to apply";enabled:view==="active"&&!localBridge.busy
                onAccepted:win.refresh()
                Accessible.name:"Search notes"
            }
            Button{text:"Search";enabled:view==="active"&&!localBridge.busy;onClicked:win.refresh()}
            Button{text:"Clear";enabled:search.text.length>0&&!localBridge.busy;onClicked:{search.text="";win.refresh()}}
            Button{text:listMode?"Masonry":"List";enabled:!localBridge.busy;onClicked:listMode=!listMode}
        }
        ScrollView{
            id:scroller;Layout.fillWidth:true;Layout.fillHeight:true
            clip:true;contentWidth:availableWidth
            Column{
                width:scroller.availableWidth;spacing:12
                Label{text:"PINNED";font.pixelSize:12;font.weight:Font.DemiBold;color:soft;visible:pinned.notes.length>0}
                Masonry{
                    id:pinned;width:parent.width;uniformList:listMode
                    notes:view==="active"?win.notes.filter(n=>n.pinned):[]
                    surface:win.surface;foreground:win.ink;subtle:win.soft;outline:win.outline
                    interactive:!localBridge.busy;onOpened:function(n){win.openNote(n)}
                }
                Label{
                    text:view==="active"?(appliedQuery?"SEARCH RESULTS":"NOTES"):(view==="archive"?"ARCHIVE":"TRASH")
                    font.pixelSize:12;font.weight:Font.DemiBold;color:soft;visible:recent.notes.length>0
                }
                Masonry{
                    id:recent;width:parent.width;uniformList:listMode
                    notes:view==="active"?win.notes.filter(n=>!n.pinned):win.notes
                    surface:win.surface;foreground:win.ink;subtle:win.soft;outline:win.outline
                    interactive:!localBridge.busy;onOpened:function(n){win.openNote(n)}
                }
                Label{
                    visible:win.notes.length===0&&!localBridge.busy
                    text:appliedQuery?"No matching notes.":view==="active"?"Nothing here yet. Capture your first thought.":"Nothing here."
                    wrapMode:Text.Wrap;width:parent.width;color:soft;padding:24
                }
            }
        }
        Rectangle{
            Layout.alignment:Qt.AlignHCenter;implicitWidth:nav.implicitWidth+24;implicitHeight:nav.implicitHeight+12
            radius:26;color:surface;border.color:outline
            Row{
                id:nav;anchors.centerIn:parent;spacing:4
                Repeater{
                    model:[{label:"Notes",value:"active"},{label:"Archive",value:"archive"},{label:"Trash",value:"trash"}]
                    Button{required property var modelData;text:modelData.label;checkable:true;checked:view===modelData.value;enabled:!localBridge.busy;onClicked:win.selectView(modelData.value)}
                }
            }
        }
        Label{Layout.fillWidth:true;text:localBridge.busy?"Working locally…":status;color:soft;font.pixelSize:12;elide:Text.ElideRight}
    }
    Dialog{
        id:editor;modal:true;anchors.centerIn:parent
        width:Math.min(win.width-40,640);height:Math.min(win.height-40,520)
        title:(editing?"Edit ":"New ")+(noteKind==="checklist"?"checklist":"note")
        closePolicy:Popup.NoAutoClose
        ColumnLayout{
            anchors.fill:parent;spacing:12
            TextField{id:titleField;Layout.fillWidth:true;placeholderText:"Title";readOnly:!editorWritable;maximumLength:1024;Accessible.name:"Note title"}
            RowLayout {
                Layout.fillWidth:true
                Label { text:"Note color";color:ink }
                ComboBox {
                    id:colorChoice
                    model:notePalette.labels
                    enabled:editorWritable
                    Accessible.name:"Note color"
                }
                Rectangle {
                    width:30;height:30;radius:8
                    color:notePalette.surfaces[Math.max(0,colorChoice.currentIndex)]
                    border.color:notePalette.inks[Math.max(0,colorChoice.currentIndex)]
                }
                Item{Layout.fillWidth:true}
            }
            ScrollView{
                visible:noteKind==="text"
                Layout.fillWidth:true;Layout.fillHeight:true
                TextArea{id:bodyField;placeholderText:"Capture a thought…";wrapMode:TextEdit.Wrap;textFormat:TextEdit.PlainText;readOnly:!editorWritable;Accessible.name:"Note body"}
            }
            ColumnLayout {
                visible:noteKind==="checklist"
                Layout.fillWidth:true;Layout.fillHeight:true;spacing:6
                Label {
                    text:itemVersion>=0?(checklistItems().filter(i=>i.checked).length+" of "+listItems.count+" complete"):""
                    color:soft; font.pixelSize:13
                }
                ListView {
                    id:checklistEditor
                    Layout.fillWidth:true;Layout.fillHeight:true
                    clip:true;spacing:4
                    model:listItems
                    boundsBehavior:Flickable.StopAtBounds
                    ScrollBar.vertical:ScrollBar{}
                    delegate: RowLayout {
                        id:itemRow
                        required property int index
                        required property string itemText
                        required property bool done
                        width:checklistEditor.width-10
                        spacing:4
                        CheckBox {
                            checked:itemRow.done
                            enabled:editorWritable
                            Accessible.name:"Item "+(itemRow.index+1)+" completed"
                            onToggled:{listItems.setProperty(itemRow.index,"done",checked);changedItems()}
                        }
                        TextField {
                            Layout.fillWidth:true
                            text:itemRow.itemText
                            placeholderText:"List item"
                            maximumLength:2048
                            readOnly:!editorWritable
                            Accessible.name:"Checklist item "+(itemRow.index+1)
                            onTextEdited:{listItems.setProperty(itemRow.index,"itemText",text);changedItems()}
                        }
                        Button {
                            text:"↑";enabled:editorWritable&&itemRow.index>0
                            Accessible.name:"Move item "+(itemRow.index+1)+" up"
                            onClicked:{listItems.move(itemRow.index,itemRow.index-1,1);changedItems()}
                        }
                        Button {
                            text:"↓";enabled:editorWritable&&itemRow.index<listItems.count-1
                            Accessible.name:"Move item "+(itemRow.index+1)+" down"
                            onClicked:{listItems.move(itemRow.index,itemRow.index+1,1);changedItems()}
                        }
                        Button {
                            text:"×";enabled:editorWritable
                            Accessible.name:"Remove item "+(itemRow.index+1)
                            onClicked:{listItems.remove(itemRow.index);changedItems()}
                        }
                    }
                }
                Button {
                    text:"+ Add item";enabled:editorWritable&&listItems.count<100
                    onClicked:{listItems.append({itemText:"",done:false});changedItems();checklistEditor.positionViewAtEnd()}
                }
            }
            Label{Layout.fillWidth:true;text:localBridge.busy?"Working locally…":dirty?status+" · Unsaved changes":status;color:soft;wrapMode:Text.Wrap;font.pixelSize:12}
            RowLayout{
                Layout.fillWidth:true
                Button{text:"Discard / close";enabled:!localBridge.busy;onClicked:editor.close()}
                Item{Layout.fillWidth:true}
                Button{text:"Save";visible:!editing||!editing.trashed;enabled:canSave;onClicked:win.save()}
            }
            RowLayout{
                visible:editing!==null;Layout.fillWidth:true
                Button{text:editing&&editing.pinned?"Unpin":"Pin";visible:editing!==null&&!editing.trashed;enabled:!localBridge.busy&&!dirty;onClicked:win.send({action:"state",id:editing.id,revision:editing.revision,operation:editing.pinned?"unpin":"pin"})}
                Button{text:editing&&editing.archived?"Unarchive":"Archive";visible:editing!==null&&!editing.trashed;enabled:!localBridge.busy&&!dirty;onClicked:win.send({action:"state",id:editing.id,revision:editing.revision,operation:editing.archived?"unarchive":"archive"})}
                Button{text:editing&&editing.trashed?"Restore":"Trash";enabled:!localBridge.busy&&!dirty&&editing!==null;onClicked:win.send({action:"state",id:editing.id,revision:editing.revision,operation:editing.trashed?"restore":"trash"})}
            }
        }
    }
}
