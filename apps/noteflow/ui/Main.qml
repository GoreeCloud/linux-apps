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
    property bool dirty: editor.visible && (editing ? titleField.text!==editing.title || bodyField.text!==editing.body : titleField.text.length>0 || bodyField.text.length>0)
    property int testStep:0
    property var testNote:null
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
    function newNote(){
        editing=null;titleField.text="";bodyField.text="";editor.open();titleField.forceActiveFocus()
    }
    function save(){
        const r={action:editing?"edit":"create",title:titleField.text,body:bodyField.text}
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
                    editing=result;titleField.text=result.title;bodyField.text=result.body;editor.open();bodyField.text="Updated tea note"
                    if(!dirty){Qt.exit(10);return}
                    testStep=6;win.save();return}
                if(testStep===6){editor.close();testStep=7;send({action:"search",query:"tea"});return}
                if(testStep===7){if(result.length!==1||result[0].body!=="Updated tea note"){Qt.exit(7);return}
                    console.log("Noteflow desktop self-test passed: four persisted notes, pinned/recent masonry at two widths, edit and indexed search.")
                    Qt.exit(0);return}
            }
            if(action==="list"||action==="search"){
                notes=result;appliedQuery=pendingQuery;status=notes.length===200?"Showing first 200 notes · local only":"Stored locally · "+notes.length+" notes"
            }else if(action==="show"){
                editing=result;titleField.text=result.title;bodyField.text=result.body;editor.open();titleField.forceActiveFocus()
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
    Shortcut{sequence:"Ctrl+N";enabled:!localBridge.busy&&!editor.visible;onActivated:win.newNote()}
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
            Button{text:"New note";enabled:!localBridge.busy;onClicked:win.newNote();Accessible.name:"Create a new note"}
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
        title:editing?"Edit note":"New note"
        closePolicy:Popup.NoAutoClose
        ColumnLayout{
            anchors.fill:parent;spacing:12
            TextField{id:titleField;Layout.fillWidth:true;placeholderText:"Title";readOnly:localBridge.busy||(editing!==null&&editing.trashed);Accessible.name:"Note title"}
            ScrollView{
                Layout.fillWidth:true;Layout.fillHeight:true
                TextArea{id:bodyField;placeholderText:"Capture a thought…";wrapMode:TextEdit.Wrap;textFormat:TextEdit.PlainText;readOnly:localBridge.busy||(editing!==null&&editing.trashed);Accessible.name:"Note body"}
            }
            Label{Layout.fillWidth:true;text:localBridge.busy?"Working locally…":dirty?status+" · Unsaved changes":status;color:soft;wrapMode:Text.Wrap;font.pixelSize:12}
            RowLayout{
                Layout.fillWidth:true
                Button{text:"Discard / close";enabled:!localBridge.busy;onClicked:editor.close()}
                Item{Layout.fillWidth:true}
                Button{text:"Save";visible:!editing||!editing.trashed;enabled:!localBridge.busy&&(titleField.text.trim().length>0||bodyField.text.trim().length>0);onClicked:win.save()}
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
