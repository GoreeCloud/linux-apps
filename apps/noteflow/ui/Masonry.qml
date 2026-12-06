import QtQuick
import QtQuick.Controls

Item {
    id: root
    property var notes: []
    property bool uniformList: false
    property int gap: 12
    property int minimumWidth: 232
    property color surface: "#FFFFFF"
    property color foreground: "#202020"
    property color subtle: "#525252"
    property color outline: "#D2D2D2"
    property bool interactive: true
    signal opened(var note)
    property int columns: uniformList ? 1 : Math.max(1, Math.floor((width+gap)/(minimumWidth+gap)))
    implicitHeight: 0
    function schedule() { Qt.callLater(relayout) }
    onWidthChanged: schedule()
    onColumnsChanged: schedule()
    onNotesChanged: schedule()
    function relayout() {
        if(width<=0)return
        let heights=[]
        for(let c=0;c<columns;c++)heights.push(0)
        let w=(width-gap*(columns-1))/columns
        for(let i=0;i<cards.count;i++){
            const item=cards.itemAt(i)
            if(!item)continue
            let col=0
            for(let c=1;c<columns;c++)if(heights[c]<heights[col])col=c
            item.width=w
            item.x=col*(w+gap)
            item.y=heights[col]
            heights[col]+=item.implicitHeight+gap
        }
        implicitHeight=Math.max(0,Math.max.apply(null,heights)-gap)
    }
    function geometryValid(){
        if(cards.count!==notes.length)return false
        for(let i=0;i<cards.count;i++){
            const a=cards.itemAt(i)
            if(!a||a.x<0||a.y<0||a.x+a.width>width+0.1)return false
            for(let j=i+1;j<cards.count;j++){
                const b=cards.itemAt(j)
                if(a.x<b.x+b.width-0.1 && b.x<a.x+a.width-0.1 && a.y<b.y+b.height-0.1 && b.y<a.y+a.height-0.1)return false
            }
        }
        return true
    }
    Repeater{
        id:cards
        model:root.notes
        onItemAdded:root.schedule()
        onItemRemoved:root.schedule()
        delegate: AbstractButton{
            id:tile
            required property var modelData
            enabled:root.interactive
            hoverEnabled:true
            focusPolicy:Qt.StrongFocus
            implicitHeight:content.implicitHeight+32
            height:implicitHeight
            onImplicitHeightChanged:root.schedule()
            Accessible.name:modelData.title||"Untitled note"
            Accessible.description:modelData.body
            onClicked:root.opened(modelData)
            background:Rectangle{
                radius:12
                color:root.surface
                border.width:tile.activeFocus?2:1
                border.color:tile.activeFocus?root.foreground:root.outline
            }
            contentItem:Column{
                id:content
                spacing:8
                width:Math.max(1,tile.width-32)
                Text {
                    width:parent.width
                    visible:text.length>0
                    text:tile.modelData.title
                    color:root.foreground
                    font.pixelSize:16
                    font.weight:Font.DemiBold
                    textFormat:Text.PlainText
                    wrapMode:Text.Wrap
                    maximumLineCount:3
                    elide:Text.ElideRight
                }
                Text{
                    width:parent.width
                    visible:text.length>0
                    text:tile.modelData.body
                    color:root.foreground
                    textFormat:Text.PlainText
                    font.pixelSize:14
                    wrapMode:Text.Wrap
                    maximumLineCount:9
                    elide:Text.ElideRight
                }
                Text{
                    text:tile.modelData.pinned?"Pinned  ·  Open note":"Open note"
                    font.pixelSize:12
                    color:root.subtle
                }
            }
            leftPadding:16;rightPadding:16;topPadding:16;bottomPadding:16
        }
    }
}
