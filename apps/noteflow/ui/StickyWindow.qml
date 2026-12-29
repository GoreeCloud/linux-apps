import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Window

Window {
    id:stick
    title:"FlowStick · Noteflow"
    width:340;height:360;minimumWidth:270;minimumHeight:240
    visible:false
    color:"#F7F7F7"
    property var note:null
    property bool editAvailable:false
    property bool topmost:false
    flags:Qt.Window | (topmost ? Qt.WindowStaysOnTopHint : 0)
    signal editRequested(var noteId)
    NotePalette{id:palette}
    readonly property string preview:!note?"":note.kind==="checklist"?
        note.items.slice(0,20).map(i=>(i.checked?"✓ ":"○ ")+i.text.slice(0,240)).join("\n"):
        note.body.slice(0,4000)
    readonly property bool truncated:!!note&&(note.kind==="checklist"?
        note.items.length>20||note.items.some(i=>i.text.length>240):note.body.length>4000)
    function present(n){
        note=n;topmost=false;show()
    }
    function dismiss(){
        hide();note=null;topmost=false
    }
    onClosing:function(event){note=null;topmost=false}
    Rectangle {
        anchors.fill:parent;anchors.margins:10
        radius:16
        color:palette.surface(note?note.color:"neutral")
        border.color:"#D2D2D2"
        ColumnLayout {
            anchors.fill:parent;anchors.margins:16;spacing:10
            RowLayout{
                Layout.fillWidth:true
                Label{Layout.fillWidth:true;text:"FlowStick · Snapshot";font.pixelSize:12;color:palette.ink(note?note.color:"neutral")}
                Button{text:"×";Accessible.name:"Close FlowStick";onClicked:stick.dismiss()}
            }
            Label {
                Layout.fillWidth:true
                text:note?(note.title||"Untitled note"):""
                textFormat:Text.PlainText;wrapMode:Text.Wrap;maximumLineCount:3;elide:Text.ElideRight
                font.pixelSize:20;font.weight:Font.DemiBold;color:palette.ink(note?note.color:"neutral")
            }
            ScrollView {
                Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                TextArea {
                    text:stick.preview;readOnly:true;selectByMouse:true
                    textFormat:TextEdit.PlainText;wrapMode:TextEdit.Wrap
                    color:palette.ink(note?note.color:"neutral")
                    Accessible.name:"Read-only note preview"
                    background:Rectangle{color:"transparent"}
                }
            }
            Label {
                Layout.fillWidth:true;wrapMode:Text.Wrap
                text:stick.truncated?"Preview shortened. Open editor for full note.":"Local snapshot. Reopen for current content."
                color:palette.ink(note?note.color:"neutral");font.pixelSize:12
            }
            RowLayout {
                Layout.fillWidth:true
                CheckBox {text:"On top";checked:stick.topmost;onToggled:stick.topmost=checked;Accessible.name:"Request always on top"}
                Item{Layout.fillWidth:true}
                Button{text:"Open editor";enabled:stick.editAvailable&&stick.note!==null
                    onClicked:if(stick.note)stick.editRequested(stick.note.id)}
            }
        }
    }
}
