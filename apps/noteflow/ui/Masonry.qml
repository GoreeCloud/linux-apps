import QtQuick

Item {
    id:root
    NotePalette { id:noteColors }
    property var notes:[]
    property bool uniformList:false
    property int gap:12
    property int minimumWidth:232
    property color surface:"#FFFFFF"
    property color foreground:"#202020"
    property color subtle:"#525252"
    property color outline:"#D2D2D2"
    property bool interactive:true
    property real viewportTop:0
    property real viewportHeight:height
    property int overscan:280
    property int columns:uniformList?1:Math.max(1,Math.floor((width+gap)/(minimumWidth+gap)))
    property var positions:[]
    property int layoutEpoch:0
    signal opened(var note)
    implicitHeight:0
    clip:true
    // One native Text layout probe per section; no per-note heavyweight widget
    // is needed to establish geometry. Full delegates are loaded near viewport.
    Text {
        id:probe
        x:-100000
        opacity:0
        textFormat:Text.PlainText
        wrapMode:Text.Wrap
        elide:Text.ElideRight
        Accessible.ignored:true
    }
    function measure(text,size,weight,lines,w,strike){
        probe.width=Math.max(1,w);probe.font.pixelSize=size;probe.font.weight=weight
        probe.font.strikeout=!!strike;probe.maximumLineCount=lines;probe.text=text
        probe.forceLayout()
        return Math.ceil(probe.contentHeight)
    }
    function tileHeight(n,w){
        let parts=[]
        let inner=Math.max(1,w-32)
        if(n.title.length)parts.push(measure(n.title,16,Font.DemiBold,3,inner,false))
        if(n.kind==="checklist"){
            let h=0
            for(let i=0;i<n.items.length;i++){
                const item=n.items[i]
                h+=Math.max(16,measure(item.text,14,Font.Normal,2,inner-24,item.checked))+(i===0?0:6)
            }
            parts.push(h)
        }else if(n.body.length)parts.push(measure(n.body,14,Font.Normal,9,inner,false))
        if(n.labels.length)parts.push(measure(n.labels.map(l=>"#"+l).join("  ·  "),12,Font.Normal,2,inner,false))
        const footer=(n.pinned?"Pinned  ·  ":"")+(n.kind==="checklist"?n.checked_count+" / "+n.item_count+" complete":"Open note")
        parts.push(measure(footer,12,Font.Normal,2,inner,false))
        return 36+parts.reduce((a,b)=>a+b,0)+8*Math.max(0,parts.length-1)
    }
    function schedule(){Qt.callLater(relayout)}
    onWidthChanged:schedule()
    onColumnsChanged:schedule()
    onNotesChanged:schedule()
    Component.onCompleted:schedule()
    function relayout(){
        if(width<=0)return
        const heights=Array(columns).fill(0)
        const w=(width-gap*(columns-1))/columns
        let result=[]
        for(let i=0;i<notes.length;i++){
            let col=0
            for(let c=1;c<columns;c++)if(heights[c]<heights[col])col=c
            const h=tileHeight(notes[i],w)
            result.push({x:col*(w+gap),y:heights[col],w:w,h:h})
            heights[col]+=h+gap
        }
        positions=result
        implicitHeight=Math.max(0,Math.max.apply(null,heights)-gap)
        layoutEpoch++
    }
    function loadedCount(){
        let n=0
        for(let i=0;i<slots.count;i++)if(slots.itemAt(i)&&slots.itemAt(i).tileItem)n++
        return n
    }
    function focusLoadedNote(id){
        for(let i=0;i<slots.count;i++){
            const slot=slots.itemAt(i)
            if(notes[i].id===id&&slot&&slot.tileItem){
                slot.tileItem.forceActiveFocus(Qt.TabFocusReason)
                return slot.tileItem.activeFocus
            }
        }
        return false
    }
    function activeNoteId(){
        for(let i=0;i<slots.count;i++){
            const slot=slots.itemAt(i)
            if(slot&&slot.tileItem&&slot.tileItem.activeFocus)return notes[i].id
        }
        return null
    }
    function loadedIds(){
        let ids=[]
        for(let i=0;i<slots.count;i++)if(slots.itemAt(i)&&slots.itemAt(i).tileItem)ids.push(notes[i].id)
        return ids
    }
    function geometryValid(){
        if(positions.length!==notes.length||slots.count!==notes.length)return false
        for(let i=0;i<positions.length;i++){
            const a=positions[i]
            if(a.x<0||a.y<0||a.x+a.w>width+0.1||a.h<=0)return false
            const item=slots.itemAt(i).tileItem
            if(item&&(!Qt.colorEqual(item.background.color,noteColors.surface(notes[i].color))||item.implicitHeight>a.h+1))return false
            for(let j=i+1;j<positions.length;j++){
                const b=positions[j]
                if(a.x<b.x+b.w-0.1&&b.x<a.x+a.w-0.1&&a.y<b.y+b.h-0.1&&b.y<a.y+a.h-0.1)return false
            }
        }
        return true
    }
    Repeater {
        id:slots
        model:root.notes
        delegate:Item{
            id:slot
            required property int index
            required property var modelData
            property var geometry:index<root.positions.length?root.positions[index]:null
            property alias tileItem:loader.item
            property bool heldFocus:false
            x:geometry?geometry.x:0
            y:geometry?geometry.y:0
            width:geometry?geometry.w:0
            height:geometry?geometry.h:0
            Loader{
                id:loader
                anchors.fill:parent
                active:slot.geometry!==null&&(root.uniformList||slot.heldFocus||
                    (slot.y+slot.height>=root.viewportTop-root.overscan&&slot.y<=root.viewportTop+root.viewportHeight+root.overscan))
                focus:true
                sourceComponent:NoteTile{
                    note:slot.modelData
                    outline:root.outline
                    focusInk:root.foreground
                    enabled:root.interactive
                    onOpened:function(n){root.opened(n)}
                    onActiveFocusChanged:slot.heldFocus=activeFocus
                }
            }
        }
    }
}
