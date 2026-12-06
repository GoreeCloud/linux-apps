import QtQuick
import QtQuick.Controls

AbstractButton{
    id:tile
    required property var note
    property color outline: "#D2D2D2"
    property color focusInk: "#202020"
    signal opened(var note)
    NotePalette { id: noteColors }

    hoverEnabled:true
    focusPolicy:Qt.StrongFocus
    implicitHeight:content.implicitHeight+32


    Accessible.name:note.title||"Untitled note"
    Accessible.description:(note.kind==="checklist" ? note.checked_count+" of "+note.item_count+" completed. " : "")+note.body+(note.labels.length?" Labels: "+note.labels.join(", "):"")
    property color noteInk:noteColors.ink(note.color)
    onClicked:tile.opened(note)
    background:Rectangle{
        radius:12
        color:noteColors.surface(tile.note.color)
        border.width:tile.activeFocus?2:1
        border.color:tile.activeFocus?tile.focusInk:tile.outline
    }
    contentItem:Column{
        id:content
        spacing:8
        width:Math.max(1,tile.width-32)
        Text {
            width:parent.width
            visible:text.length>0
            text:tile.note.title
            color:tile.noteInk
            font.pixelSize:16
            font.weight:Font.DemiBold
            textFormat:Text.PlainText
            wrapMode:Text.Wrap
            maximumLineCount:3
            elide:Text.ElideRight
        }
        Text{
            width:parent.width
            visible:tile.note.kind!=="checklist"&&text.length>0
            text:tile.note.body
            color:tile.noteInk
            textFormat:Text.PlainText
            font.pixelSize:14
            wrapMode:Text.Wrap
            maximumLineCount:9
            elide:Text.ElideRight
        }
        Column {
            width:parent.width
            spacing:6
            visible:tile.note.kind==="checklist"
            Repeater {
                model:tile.note.kind==="checklist"?tile.note.items:[]
                delegate: Row {
                    required property var modelData
                    width:parent.width
                    spacing:8
                    Rectangle {
                        width:16;height:16;radius:4
                        color:parent.modelData.checked?tile.noteInk:"transparent"
                        border.color:tile.noteInk
                        Text {
                            anchors.centerIn:parent
                            visible:parent.parent.modelData.checked
                            text:"✓";color:noteColors.surface(tile.note.color);font.pixelSize:12
                        }
                    }
                    Text {
                        width:Math.max(1,parent.width-24)
                        text:parent.modelData.text
                        textFormat:Text.PlainText
                        color:tile.noteInk
                        font.pixelSize:14
                        font.strikeout:parent.modelData.checked
                        wrapMode:Text.Wrap
                        maximumLineCount:2
                        elide:Text.ElideRight
                    }
                }
            }
        }
        Text {
            width:parent.width
            visible:tile.note.labels.length>0
            text:tile.note.labels.map(l=>"#"+l).join("  ·  ")
            textFormat:Text.PlainText
            color:tile.noteInk
            font.pixelSize:12
            wrapMode:Text.Wrap
            maximumLineCount:2
            elide:Text.ElideRight
        }
        Text{
            width:parent.width
            text:(tile.note.pinned?"Pinned  ·  ":"")+
                 (tile.note.kind==="checklist"?tile.note.checked_count+" / "+tile.note.item_count+" complete":"Open note")
            font.pixelSize:12
            color:tile.noteInk
            textFormat:Text.PlainText
            wrapMode:Text.Wrap
            maximumLineCount:2
            elide:Text.ElideRight
        }
    }
    leftPadding:16;rightPadding:16;topPadding:16;bottomPadding:16
}
