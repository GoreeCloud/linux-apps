import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ApplicationWindow {
    id:win
    width:captureMode?560:1080;height:captureMode?510:740;minimumWidth:480;minimumHeight:420
    title:compactCapture?"FlowCapture · Noteflow":"Noteflow"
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
    property var labelCatalog:[]
    property var labelNodes:[]
    property var treeParent:null
    property var treeAfter:null
    property var treeNext:null
    property var treeHistory:[null]
    property var requestedTreeParent:null
    property var requestedTreeHistory:[null]
    property var selectedNode:null
    property var labelImpact:null
    property var pendingLabelChange:null
    function loadTree(parent,history){
        if(localBridge.busy)return
        requestedTreeParent=parent;requestedTreeHistory=history.slice()
        send({action:"label_tree",request:{parent:parent,after:history[history.length-1],limit:48}})
    }
    function acceptTree(result){
        treeParent=result.parent;treeHistory=requestedTreeHistory.slice()
        treeAfter=treeHistory[treeHistory.length-1];treeNext=result.next
        labelNodes=result.nodes;selectedNode=null;labelImpact=null
        treeError.text="";renamePath.text=""
    }
    function openLabelTree(){
        if(localBridge.busy)return
        labelNodes=[];selectedNode=null;labelImpact=null;pendingLabelChange=null;treeError.text="";treeDialog.open()
        loadTree(null,[null])
    }
    function upTree(){
        const parts=treeParent?treeParent.split("/"):[]
        parts.pop();loadTree(parts.length?parts.join("/"):null,[null])
    }
    function useLabel(path){
        if(!path)return
        labelFilter.text=path;treeDialog.close();refresh()
    }
    function previewLabel(change){
        if(localBridge.busy)return
        pendingLabelChange=change;labelImpact=null
        send({action:"label_preview",change:change})
    }
    function applyLabelImpact(){
        if(localBridge.busy||!labelImpact||labelImpact.draft_blocked||
          (!labelImpact.destination&&labelImpact.collection_count>0))return
        send({action:"label_apply",change:pendingLabelChange,generation:labelImpact.generation})
    }
    function acceptLabelChange(result){
        draftGeneration=result.draft_generation
        const old=labelFilter.text
        if(old===result.source||old.startsWith(result.source+"/"))
            labelFilter.text=result.destination?result.destination+old.slice(result.source.length):""
        labelImpact=null;pendingLabelChange=null;selectedNode=null
        activeCollectionName="";treeDialog.close();refresh()
    }

    property var collectionCatalog:[]
    property var selectedCollection:null
    property string activeCollectionName:""
    property var pendingCollection:null
    function selectCollection(index){
        selectedCollection=index>=0&&index<collectionCatalog.length?collectionCatalog[index]:null
        collectionName.text=selectedCollection?selectedCollection.name:""
    }
    function applyCollection(record){
        if(!record||localBridge.busy)return
        const f=record.filter
        view=f.view;search.text=f.query||"";labelFilter.text=f.label||""
        kindFilter.currentIndex=f.kind==="text"?1:f.kind==="checklist"?2:0
        colorFilter.currentIndex=f.color?notePalette.names.indexOf(f.color)+1:0
        activeCollectionName=record.name
        collectionDialog.close()
        requestPage(f,[null],false)
    }
    function createCollection(){
        if(localBridge.busy||!collectionName.text.trim())return
        send({action:"collection_create",name:collectionName.text,filter:filterRequest()})
    }
    function updateCollection(){
        if(localBridge.busy||!selectedCollection||!collectionName.text.trim())return
        send({action:"collection_update",id:selectedCollection.id,revision:selectedCollection.revision,
            name:collectionName.text,filter:filterRequest()})
    }
    function removeCollection(){
        if(localBridge.busy||!pendingCollection)return
        send({action:"collection_remove",id:pendingCollection.id,revision:pendingCollection.revision})
    }
    function openCollections(){
        if(localBridge.busy)return
        selectedCollection=null;collectionName.text="";collectionPicker.currentIndex=-1
        collectionDialog.open()
        send({action:"collections"})
    }
    property bool appliedFilters:false
    property bool pendingFilters:false
    property int pageSize:48
    property int pageNumber:1
    property var pageHistory:[null]
    property var nextCursor:null
    property var appliedFilter:null
    property var requestedHistory:[null]
    property var requestedFilter:null
    property real requestedScroll:0
    function resetViewport(){
        if(scroller.contentItem)scroller.contentItem.contentY=0
    }
    function requestPage(filter,history,keepScroll){
        if(localBridge.busy)return
        restoreScroll.stop()
        requestedHistory=history.slice();requestedFilter=filter
        requestedScroll=keepScroll?scroller.contentItem.contentY:0
        pendingQuery=filter.query||""
        pendingFilters=!!(filter.query||filter.label||filter.kind||filter.color)
        send({action:"page",request:{filter:filter,after:history[history.length-1],limit:pageSize}})
    }
    Timer {
        id:restoreScroll;interval:40
        onTriggered:scroller.contentItem.contentY=Math.max(0,Math.min(requestedScroll,scroller.contentItem.contentHeight-scroller.availableHeight))
    }
    function nextPage(){
        if(nextCursor&&appliedFilter)requestPage(appliedFilter,pageHistory.concat([nextCursor]))
    }
    function previousPage(){
        if(pageHistory.length>1&&appliedFilter)requestPage(appliedFilter,pageHistory.slice(0,-1))
    }
    function acceptPage(result){
        notes=result.notes;labelCatalog=result.labels;collectionCatalog=result.collections||[];nextCursor=result.next
        pageHistory=requestedHistory.slice();pageNumber=pageHistory.length;appliedFilter=requestedFilter
        appliedQuery=pendingQuery;appliedFilters=pendingFilters
        if(requestedScroll>0) {
            // Reflow completes in a later QML layout pass. Clamp the saved
            // position to the new content size after both sections relayout.
            restoreScroll.restart()
        } else resetViewport()
        status="Page "+pageNumber+" · "+notes.length+" notes · local only"
    }
    function enteredLabels(){
        return labelEditor.text.split(",").map(x=>x.trim()).filter(x=>x.length>0).sort()
    }
    function labelKey(values){
        return JSON.stringify((values||[]).slice().sort())
    }
    function resetFilters(){
        search.text="";labelFilter.text="";kindFilter.currentIndex=0;colorFilter.currentIndex=0
    }
    function filterRequest(){
        return {view:view,query:search.text.trim()||null,label:labelFilter.text.trim()||null,
            kind:kindFilter.currentIndex===0?null:kindFilter.currentIndex===1?"text":"checklist",
            color:colorFilter.currentIndex===0?null:notePalette.names[colorFilter.currentIndex-1]}
    }
    property bool listMode:false
    property string status:"Loading local notes…"
    property var editing:null
    property bool draftReady:selfTest
    property bool compactCapture:captureMode
    property double draftGeneration:0
    property bool draftPresent:false
    property bool recovered:false
    property bool recoveryBlocked:false
    property string acknowledgedSnapshot:""
    property string pendingIntent:""
    property bool pendingCopy:false
    property var pendingDraft:null
    function snapshot(){
        return {target:editing?{id:editing.id,revision:editing.revision}:null,
            content:{title:titleField.text,body:noteKind==="text"?bodyField.text:"",
            kind:noteKind,items:noteKind==="checklist"?checklistItems():[],
            color:notePalette.names[colorChoice.currentIndex],labels:enteredLabels()}}
    }
    function snapshotKey(d){return JSON.stringify(d)}
    function acceptDraftState(result){
        draftGeneration=result.generation;draftPresent=result.draft!==null
        acknowledgedSnapshot=draftPresent?snapshotKey(result.draft):""
    }
    function recoverDraft(d){
        recovered=true
        const c=d.content
        editing=d.target?{id:d.target.id,revision:d.target.revision,title:c.title,body:c.body,
            kind:c.kind,color:c.color||"neutral",items:c.items,labels:c.labels||[],trashed:false}:null
        noteKind=c.kind;titleField.text=c.title;bodyField.text=c.kind==="text"?c.body:""
        colorChoice.currentIndex=notePalette.index(c.color||"neutral")
        labelEditor.text=(c.labels||[]).join(", ")
        listItems.clear()
        for(const item of c.items)listItems.append({itemText:item.text,done:item.checked})
        changedItems();editor.open();titleField.forceActiveFocus()
        acknowledgedSnapshot=snapshotKey(snapshot())
        status="Recovered local draft. Save, save a copy, or discard."
    }
    function checkpoint(intent,asCopy){
        if(!draftReady||localBridge.busy||!editor.visible)return
        pendingIntent=intent;pendingCopy=!!asCopy;pendingDraft=snapshot()
        if(!send({action:"draft_checkpoint",generation:draftGeneration,draft:pendingDraft})){
            pendingIntent="";recoveryBlocked=true
        }
    }
    function appendClipboard(){
        if(!editorWritable||noteKind!=="text")return
        const result=localBridge.appendClipboardText(bodyField.text)
        if(result.ok){
            bodyField.text=result.text;bodyField.cursorPosition=bodyField.length
            bodyField.forceActiveFocus();status="Clipboard text appended locally"
        }else status=result.message
    }
    function requestDiscard(){
        if(draftPresent||dirty||recovered)discardConfirm.open()
        else discardEditor()
    }
    function discardEditor(){
        if(localBridge.busy||!draftReady)return
        if(!draftPresent&&!dirty&&!recovered){editor.close();if(compactCapture)Qt.quit();return}
        send({action:"draft_discard",generation:draftGeneration})
    }
    function finishEditor(){
        recovered=false;recoveryBlocked=false;pendingIntent="";pendingDraft=null
        editor.close()
    }
    Timer {
        interval:850;repeat:true
        running:editor.visible&&draftReady&&!activationTest&&(!selfTest||testStep===39)
        onTriggered:{
            if(!localBridge.busy&&!recoveryBlocked&&editorWritable&&(dirty||draftPresent)
              &&snapshotKey(snapshot())!==acknowledgedSnapshot)checkpoint("auto",false)
        }
    }
    NotePalette { id:notePalette }
    ListModel { id:listItems }
    property string noteKind:"text"
    property int itemVersion:0
    property bool editorWritable:draftReady&&!localBridge.busy&&(!editing||!editing.trashed)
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
    property bool dirty: editor.visible && (recovered || (editing ?
        titleField.text!==editing.title || notePalette.names[colorChoice.currentIndex]!==editing.color || labelKey(enteredLabels())!==labelKey(editing.labels) ||
            (noteKind==="checklist" ? (itemVersion>=0&&!sameItems()) : bodyField.text!==editing.body)
        : titleField.text.length>0 || bodyField.text.length>0 || colorChoice.currentIndex!==0 || labelEditor.text.trim().length>0 ||
            (noteKind==="checklist"&&itemVersion>=0&&checklistItems().some(i=>i.text.length>0||i.checked))))
    property int activationStep:0
    function runActivationTest(){
        if(!activationTest||activationStep!==0)return
        if(compactCapture){
            if(!editor.visible||noteKind!=="text"){Qt.exit(71);return}
            bodyField.text="Activation retained this draft"
            activationStep=2
            if(!activationHarness.launch("checklist"))Qt.exit(72)
        }else{
            activationStep=1
            if(!activationHarness.launch("text"))Qt.exit(73)
        }
    }
    Connections {
        target:activationHarness
        function onCompleted(code,message){
            if(!activationTest)return
            if(activationStep===5){
                if(code!==3||!discardConfirm.visible||bodyField.text!=="Activation retained this draft"){Qt.exit(80);return}
                discardConfirm.close()
                activationStep=3
                if(!activationHarness.launch("workspace"))Qt.exit(78)
                return
            }
            if(code!==0){console.log("Activation peer failed",code,message);Qt.exit(74);return}
            if(activationStep===1){
                if(!editor.visible||noteKind!=="text"||compactCapture){Qt.exit(75);return}
                bodyField.text="Activation retained this draft"
                activationStep=2
                if(!activationHarness.launch("checklist"))Qt.exit(76)
            }else if(activationStep===2){
                if(!editor.visible||noteKind!=="text"||bodyField.text!=="Activation retained this draft"||!message.includes("existing editor retained")){Qt.exit(77);return}
                // A modal confirmation must not be displaced by activation.
                discardConfirm.open()
                activationStep=5
                if(!activationHarness.launch("workspace"))Qt.exit(78)
            }else if(activationStep===3){
                if(compactCapture||!editor.visible||bodyField.text!=="Activation retained this draft"){Qt.exit(79);return}
                activationStep=4
                save(false)
            }
        }
    }
    property int testStep:0
    property var testNote:null
    property var testChecklist:null
    property var testCollection:null
    property var testPageFirst:[]
    property real testFirstHeight:0
    property var testTopIds:[]
    property var testFocusedId:null
    // FlowStick v1 is a session-only, read-only snapshot. All edits use the
    // existing revision/generation checked editor, never a second writer.
    function detachNote(){
        if(compactCapture||!editor.visible||!editing||editing.trashed||editing.archived||
           dirty||draftPresent||localBridge.busy||!draftReady||recoveryBlocked)return false
        sticky.present(editing)
        editor.close()
        return true
    }
    property bool stickyCanReopen:!localBridge.busy&&!editor.visible&&!draftPresent&&draftReady&&!recoveryBlocked&&
        !collectionDialog.visible&&!treeDialog.visible&&!impactDialog.visible&&!discardConfirm.visible&&
        !reloadConfirm.visible&&!collectionUpdateConfirm.visible&&!collectionRemoveConfirm.visible
    function reopenSticky(id){
        if(!stickyCanReopen||!sticky.note||sticky.note.id!==id)return
        sticky.dismiss()
        win.show();win.raise();win.requestActivate()
        openNote({id:id})
    }
    function send(r){
        // Drop snapshots before local note or organization mutations. External
        // CLI changes are not observed until explicit reopen; never auto-write.
        if(["create","edit","state","draft_commit","set_labels","label_apply"].includes(r.action))
            sticky.dismiss()
        if(!localBridge.request(r)){status="Local operation unavailable or busy.";return false}
        return true
    }
    function refresh(){
        if(!draftReady)return
        activeCollectionName=""
        requestPage(filterRequest(),[null])
    }
    function activateFromPeer(intent){
        if(!draftReady||localBridge.busy||collectionDialog.visible||treeDialog.visible||
           impactDialog.visible||discardConfirm.visible||reloadConfirm.visible||
           collectionUpdateConfirm.visible||collectionRemoveConfirm.visible)return "BUSY"
        if(intent==="W"){
            if(compactCapture){compactCapture=false;win.width=1080;win.height=740}
            if(editor.visible){status="Existing editor retained";return "EXISTING"}
            refresh();return "OK"
        }
        if(intent!=="T"&&intent!=="C")return "BUSY"
        if(editor.visible||draftPresent){
            status="Existing editor retained; finish it before starting another capture"
            return "EXISTING"
        }
        newNote(intent==="C"?"checklist":"text")
        if(noteKind==="text")bodyField.forceActiveFocus()
        return editor.visible?"OK":"BUSY"
    }
    function openNote(n){if(!draftReady||draftPresent)return;send({action:"show",id:n.id})}
    function newNote(kind){
        if(!draftReady||draftPresent||editor.visible)return
        recovered=false;recoveryBlocked=false;acknowledgedSnapshot=""
        editing=null;noteKind=kind||"text";titleField.text="";bodyField.text=""
        colorChoice.currentIndex=0;labelEditor.text="";listItems.clear()
        if(noteKind==="checklist")listItems.append({itemText:"",done:false})
        changedItems();status="New local "+(noteKind==="checklist"?"checklist":"note")
        editor.open()
        if(compactCapture&&noteKind==="text")bodyField.forceActiveFocus()
        else titleField.forceActiveFocus()
    }
    function loadEditor(n){
        recovered=false;recoveryBlocked=false;acknowledgedSnapshot=""
        editing=n;noteKind=n.kind;titleField.text=n.title
        bodyField.text=n.kind==="text"?n.body:""
        colorChoice.currentIndex=notePalette.index(n.color)
        labelEditor.text=(n.labels||[]).join(", ")
        listItems.clear()
        for(const item of n.items)listItems.append({itemText:item.text,done:item.checked})
        changedItems();editor.open();titleField.forceActiveFocus()
    }
    function save(asCopy){
        if(!canSave)return
        checkpoint("commit",asCopy)
    }
    function selectView(v){
        view=v;resetFilters();appliedQuery="";appliedFilters=false;notes=[];nextCursor=null;pageHistory=[null];pageNumber=1;appliedFilter=null;refresh()
    }
    onClosing:function(close){
        if(localBridge.busy||editor.visible){close.accepted=false;status="Finish the local operation, save, keep draft and quit, or discard."}
        else sticky.dismiss()
    }
    StickyWindow {
        id:sticky
        transientParent:null
        editAvailable:win.stickyCanReopen
        onEditRequested:function(noteId){win.reopenSticky(noteId)}
    }
    Component.onCompleted: {
        if(selfTest){testStep=1;send({action:"create",title:"Synthetic A",body:"Coffee and ideas"})}
        else send({action:"draft_load"})
    }
    Connections{
        target:localBridge
        function onCompleted(action,ok,result,message){
            if(!ok){
                status=message
                if(action.indexOf("draft_")===0){recoveryBlocked=true;pendingIntent=""}
                if(action.indexOf("label_")===0&&treeDialog.visible){
                    labelImpact=null;treeError.text="Label operation failed. Check the path, draft, collection dependencies and destination; preview again before applying."
                }
                if(action.indexOf("collection")===0&&collectionDialog.visible)
                    collectionError.text="Local collection operation failed. Refresh the list; names must be unique and revisions current."
                if(selfTest||captureTest.length||activationTest)Qt.exit(4)
                return
            }
            if(action==="draft_load"){
                acceptDraftState(result);draftReady=true
                if(selfTest&&testStep===40){
                    if(!result.draft||result.draft.content.body!=="Unpublished recovery text"){Qt.exit(18);return}
                    recoverDraft(result.draft)
                    if(bodyField.text!=="Unpublished recovery text"||labelEditor.text!=="Ideas/Local"||!draftPresent){Qt.exit(19);return}
                    testStep=41;discardEditor();return
                }
                if(result.draft)recoverDraft(result.draft)
                else if(compactCapture)newNote(captureKind)
                else refresh()
                if(activationTest&&compactCapture)runActivationTest()
                if(captureTest.length){
                    if(!editor.visible){Qt.exit(50);return}
                    if(captureTest==="recovery"||captureTest==="discard"){
                        if(!recovered||bodyField.text!=="Unpublished capture text"||labelEditor.text!=="Ideas/Capture"){Qt.exit(58);return}
                        if(captureTest==="discard"){
                            requestDiscard()
                            if(!discardConfirm.visible){Qt.exit(63);return}
                            discardConfirm.accept()
                        }else save(false)
                    }else if(captureTest==="checklist"){
                        if(noteKind!=="checklist"||listItems.count!==1){Qt.exit(59);return}
                        titleField.text="Synthetic capture checklist"
                        listItems.setProperty(0,"itemText","First item")
                        listItems.setProperty(0,"done",true)
                        listItems.append({itemText:"Second item",done:false});changedItems()
                        save(false)
                    }else if(captureTest==="keep"){
                        bodyField.text="Keep this unpublished";checkpoint("quit",false)
                    }else if(["empty","oversize","nul"].includes(captureTest)){
                        bodyField.text="Unchanged body";appendClipboard()
                        if(bodyField.text!=="Unchanged body"||status==="Clipboard text appended locally"){Qt.exit(64);return}
                        save(false)
                    }else{
                        if(bodyField.text!==""||noteKind!=="text"){Qt.exit(60);return}
                        titleField.text="Synthetic capture";bodyField.text="Captured thought"
                        appendClipboard()
                        if(bodyField.text!=="Captured thought\nClipboard <literal>\nsecond line"){Qt.exit(61);return}
                        save(false)
                    }
                }
                return
            }
            if(action==="draft_checkpoint"){
                acceptDraftState(result)
                acknowledgedSnapshot=snapshotKey(pendingDraft)
                recoveryBlocked=false
                const intent=pendingIntent;pendingIntent=""
                if(selfTest&&testStep===39){testStep=40;editor.close();send({action:"draft_load"});return}
                if(intent==="commit"){
                    if(!send({action:"draft_commit",generation:draftGeneration,draft:pendingDraft,as_copy:pendingCopy}))
                        recoveryBlocked=true
                }else if(intent==="quit"){
                    finishEditor();Qt.quit()
                }else status="Draft saved locally · not yet published"
                return
            }
            if(action==="draft_discard"){
                acceptDraftState(result);finishEditor()
                if(selfTest&&testStep===41){testStep=42;send({action:"list",view:"active"});return}
                status="Draft discarded";if(compactCapture)Qt.quit();else refresh();return
            }
            if(action==="draft_commit"){
                draftGeneration=result.generation;draftPresent=false;acknowledgedSnapshot=""
                recovered=false;recoveryBlocked=false;pendingDraft=null
                const wasNew=!editing||pendingCopy
                result=result.note
                if(activationTest&&activationStep===4){finishEditor();Qt.quit();return}
                if(compactCapture){finishEditor();Qt.quit();return}
                action=wasNew?"create":"edit"
            }
            if(selfTest){
                if(testStep===60){
                    if(action!=="collections"||result.length!==0){Qt.exit(33);return}
                    collectionCatalog=result;collectionName.text="Project shopping";testStep=61;createCollection();return
                }
                if(testStep===61){
                    if(action!=="collection_create"||result.name!=="Project shopping"||result.filter.label!=="Work"){Qt.exit(34);return}
                    testCollection=result;testStep=62;send({action:"collections"});return
                }
                if(testStep===62){
                    if(result.length!==1||result[0].id!==testCollection.id){Qt.exit(35);return}
                    collectionCatalog=result;selectCollection(0)
                    resetFilters();testStep=63;applyCollection(selectedCollection);return
                }
                if(testStep===63){
                    acceptPage(result)
                    if(notes.length!==1||notes[0].id!==testChecklist.id||activeCollectionName!=="Project shopping"){Qt.exit(36);return}
                    testStep=64;send({action:"state",id:notes[0].id,revision:notes[0].revision,operation:"archive"});return
                }
                if(testStep===64){testStep=65;requestPage(appliedFilter,[null]);return}
                if(testStep===65){
                    acceptPage(result)
                    if(notes.length!==0){Qt.exit(37);return}
                    view="archive";collectionName.text="Archived project shopping";selectedCollection=testCollection
                    testStep=66;updateCollection();return
                }
                if(testStep===66){
                    if(result.revision!==2||result.filter.view!=="archive"){Qt.exit(38);return}
                    testCollection=result;testStep=67;applyCollection(result);return
                }
                if(testStep===67){
                    acceptPage(result)
                    if(notes.length!==1||notes[0].id!==testChecklist.id){Qt.exit(39);return}
                    pendingCollection=testCollection;testStep=68;removeCollection();return
                }
                if(testStep===68){testStep=69;send({action:"collections"});return}
                if(testStep===69){
                    if(result.length!==0){Qt.exit(40);return}
                    testStep=70;send({action:"show",id:testChecklist.id});return
                }
                if(testStep===70){
                    if(result.id!==testChecklist.id||!result.archived){Qt.exit(41);return}
                    testChecklist=result;testStep=71;openLabelTree();return
                }
                if(testStep===71){
                    acceptTree(result)
                    const work=labelNodes.find(n=>n.path==="Work")
                    if(!work||!work.has_children||work.note_count!==1||work.direct_count!==0){Qt.exit(42);return}
                    testStep=72;loadTree("Work",[null]);return
                }
                if(testStep===72){
                    acceptTree(result)
                    if(labelNodes.length!==1||labelNodes[0].path!=="Work/Projects"){Qt.exit(43);return}
                    testStep=73;previewLabel({source:"Work",destination:"Studio"});return
                }
                if(testStep===73){
                    labelImpact=result
                    if(result.note_count!==1||result.label_count!==1||result.draft_blocked){Qt.exit(44);return}
                    testStep=74;applyLabelImpact();return
                }
                if(testStep===74){
                    if(result.source!=="Work"||result.destination!=="Studio"||result.draft_generation!==draftGeneration+1){Qt.exit(45);return}
                    draftGeneration=result.draft_generation
                    testStep=75;send({action:"show",id:testChecklist.id});return
                }
                if(testStep===75){
                    if(result.labels.join(",")!=="Shopping,Studio/Projects"||result.revision!==testChecklist.revision+1||!result.archived){Qt.exit(46);return}
                    testChecklist=result;testStep=76;previewLabel({source:"Studio",destination:null});return
                }
                if(testStep===76){
                    labelImpact=result
                    if(result.collection_count!==0||result.note_count!==1){Qt.exit(47);return}
                    testStep=77;applyLabelImpact();return
                }
                if(testStep===77){testStep=78;send({action:"show",id:testChecklist.id});return}
                if(testStep===78){
                    if(result.labels.join(",")!=="Shopping"||result.body!==testChecklist.body||result.revision!==testChecklist.revision+1||!result.archived){Qt.exit(48);return}
                    treeDialog.close()
                    console.log("Noteflow desktop self-test passed: prior workflows, hierarchical labels and FlowStick text/checklist snapshots, fresh reopen and dirty rejection.")
                    Qt.exit(0);return
                }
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
                    loadEditor(result)
                    if(!detachNote()||!sticky.visible||sticky.note.id!==result.id||sticky.preview!=="Coffee and ideas"||editor.visible){Qt.exit(81);return}
                    testStep=85;reopenSticky(result.id)
                    if(sticky.visible||sticky.note!==null){Qt.exit(82);return}
                    return
                }
                if(testStep===85){
                    if(action!=="show"||result.id!==testNote.id||result.body!=="Coffee and ideas"){Qt.exit(86);return}
                    loadEditor(result);bodyField.text="Updated tea note";colorChoice.currentIndex=1
                    if(detachNote()||sticky.visible){Qt.exit(83);return}
                    if(!dirty){Qt.exit(10);return}
                    testStep=6;win.save();return}
                if(testStep===6){editor.close();testStep=7;send({action:"search",query:"tea"});return}
                if(testStep===7){
                    if(result.length!==1||result[0].body!=="Updated tea note"||result[0].color!=="iris"){Qt.exit(7);return}
                    newNote("checklist");titleField.text="Synthetic checklist";colorChoice.currentIndex=4;labelEditor.text="Work/Projects, Shopping"
                    listItems.setProperty(0,"itemText","Purchase beans")
                    listItems.append({itemText:"Review agenda",done:false});changedItems()
                    testStep=30;save();return
                }
                if(testStep===30){
                    if(result.kind!=="checklist"||result.color!=="moss"||result.item_count!==2||result.checked_count!==0||result.labels.join(",")!=="Shopping,Work/Projects"){Qt.exit(11);return}
                    testChecklist=result;editor.close();testStep=31;send({action:"show",id:result.id});return
                }
                if(testStep===31){
                    loadEditor(result)
                    if(dirty||listItems.count!==2){Qt.exit(12);return}
                    if(!detachNote()||!sticky.visible||!sticky.preview.includes("Purchase beans")||!sticky.preview.includes("Review agenda")){Qt.exit(84);return}
                    sticky.dismiss();win.requestActivate();loadEditor(result)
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
                if(testStep===42){
                    if(result.length!==5||draftPresent){Qt.exit(20);return}
                    labelFilter.text="Work";search.text="beans";kindFilter.currentIndex=2;colorFilter.currentIndex=5
                    testStep=43;refresh();return
                }
                if(testStep===43){
                    if(result.notes.length!==1||result.notes[0].id!==testChecklist.id||result.labels.length!==2){Qt.exit(21);return}
                    notes=result.notes;labelCatalog=result.labels
                    testStep=44;labelFilter.text="Work/Other";refresh();return
                }
                if(testStep===44){
                    if(result.notes.length!==0){Qt.exit(22);return}
                    resetFilters();pageSize=2;testStep=45;refresh();return
                }
                if(testStep===45){
                    acceptPage(result)
                    if(notes.length!==2||!nextCursor||!notes[0].pinned||pageNumber!==1){Qt.exit(23);return}
                    testPageFirst=notes.map(n=>n.id)
                    testStep=46;nextPage();return
                }
                if(testStep===46){
                    acceptPage(result)
                    if(notes.length!==2||!nextCursor||pageNumber!==2||notes.some(n=>testPageFirst.includes(n.id))){Qt.exit(24);return}
                    testStep=47;nextPage();return
                }
                if(testStep===47){
                    acceptPage(result)
                    if(notes.length!==1||nextCursor||pageNumber!==3){Qt.exit(25);return}
                    testStep=48;previousPage();return
                }
                if(testStep===48){
                    acceptPage(result)
                    if(notes.length!==2||pageNumber!==2){Qt.exit(26);return}
                    testStep=49;previousPage();return
                }
                if(testStep===49){
                    acceptPage(result)
                    if(pageNumber!==1||notes.map(n=>n.id).join(",")!==testPageFirst.join(",")){Qt.exit(27);return}
                    let fixture=[]
                    for(let i=0;i<48;i++){
                        let n=Object.assign({},notes[0])
                        n.id=i+1000;n.pinned=false;n.title="Synthetic tile "+i
                        n.kind=i%5===0?"checklist":"text"
                        n.body=("A mixed-width note with text.\n").repeat(i%7+2)
                        n.items=n.kind==="checklist"?[{text:"A synthetic checked item",checked:true},{text:"A second wrapping item "+n.body.slice(0,60),checked:false}]:[]
                        n.item_count=n.items.length;n.checked_count=n.items.length?1:0
                        n.labels=["Work/Projects","Ideas"];fixture.push(n)
                    }
                    notes=fixture;win.width=1080;resetViewport();virtualTop.start();return
                }
            }
            if(action==="label_tree"){
                acceptTree(result)
            }else if(action==="label_preview"){
                labelImpact=result;treeError.text=""
                impactDialog.open()
            }else if(action==="label_apply"){
                acceptLabelChange(result)
            }else if(action==="collections"){
                collectionCatalog=result;selectedCollection=null;collectionPicker.currentIndex=-1
                collectionName.text="";collectionError.text=""
                status="Local collections loaded"
            }else if(action==="collection_create"||action==="collection_update"){
                collectionError.text="";collectionDialog.close()
                applyCollection(result)
            }else if(action==="collection_remove"){
                if(pendingCollection&&activeCollectionName===pendingCollection.name)activeCollectionName=""
                pendingCollection=null;selectedCollection=null;collectionDialog.close()
                if(appliedFilter)requestPage(appliedFilter,pageHistory,true)
                else refresh()
            }else if(action==="page"){
                acceptPage(result)
                if(activationTest&&activationStep===0)runActivationTest()
            }else if(action==="list"||action==="search"){
                notes=result;appliedQuery=pendingQuery;status=notes.length===200?"Showing first 200 notes · local only":"Stored locally · "+notes.length+" notes"
            }else if(action==="show"){
                status="Opened locally";loadEditor(result)
            }else{
                if(editor.visible)editor.close()
                if(action==="create"){view="active";resetFilters();appliedQuery="";appliedFilters=false;notes=[];status="Saved locally";refresh()}
                else {
                    status="Saved locally"
                    if(appliedFilter)requestPage(appliedFilter,pageHistory,true)
                    else refresh()
                }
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
            newNote("text");titleField.text="Recovered test";bodyField.text="Unpublished recovery text";labelEditor.text="Ideas/Local"
            testStep=39
        }
    }
    Timer {
        id:virtualTop;interval:350
        onTriggered:{
            const count=recent.loadedCount()
            if(!recent.geometryValid()||count<1||count>=48){console.log("FlowGrid top",count,recent.implicitHeight);Qt.exit(28);return}
            testFirstHeight=recent.implicitHeight;testTopIds=recent.loadedIds()
            testFocusedId=testTopIds[0]
            if(!recent.focusLoadedNote(testFocusedId)){console.log("FlowGrid focus unavailable");Qt.exit(32);return}
            scroller.contentItem.contentY=Math.max(0,scroller.contentItem.contentHeight-scroller.availableHeight)
            console.log("FlowGrid top loaded tiles",count,"of",notes.length)
            virtualBottom.start()
        }
    }
    Timer {
        id:virtualBottom;interval:350
        onTriggered:{
            const count=recent.loadedCount()
            const ids=recent.loadedIds()
            if(!recent.geometryValid()||count<1||count>=48||testFirstHeight!==recent.implicitHeight
              ||scroller.contentItem.contentY<=0||!ids.some(id=>!testTopIds.includes(id))||!testTopIds.some(id=>!ids.includes(id))
              ||recent.activeNoteId()!==testFocusedId||!ids.includes(testFocusedId)){
                console.log("FlowGrid bottom",count,recent.implicitHeight);Qt.exit(29);return
            }
            console.log("FlowGrid bottom loaded tiles",count,"of",notes.length,"with focused offscreen tile retained")
            search.forceActiveFocus()
            win.width=500;resetViewport();virtualNarrow.start()
        }
    }
    Timer {
        id:virtualNarrow;interval:350
        onTriggered:{
            if(!recent.geometryValid()||recent.columns!==1||recent.loadedCount()<1||recent.loadedCount()>=48){Qt.exit(31);return}
            console.log("FlowGrid narrow loaded tiles",recent.loadedCount(),"of",notes.length)
            listMode=true;virtualList.start()
        }
    }
    Timer {
        id:virtualList;interval:350
        onTriggered:{
            if(!recent.geometryValid()||recent.loadedCount()!==48||recent.columns!==1){Qt.exit(30);return}
            listMode=false;win.width=1080;pageSize=48;resetFilters()
            search.text="beans";labelFilter.text="Work";kindFilter.currentIndex=2;colorFilter.currentIndex=5
            testStep=60;openCollections()
        }
    }
    Shortcut{sequence:"Ctrl+N";enabled:draftReady&&!localBridge.busy&&!editor.visible;onActivated:win.newNote("text")}
    Shortcut{sequence:"Ctrl+Shift+N";enabled:draftReady&&!localBridge.busy&&!editor.visible;onActivated:win.newNote("checklist")}
    Shortcut{sequence:"Ctrl+F";enabled:!compactCapture&&!editor.visible;onActivated:search.forceActiveFocus()}
    Shortcut{sequence:"Ctrl+Return";enabled:editor.visible&&canSave;onActivated:save(false)}
    Shortcut{sequence:"Ctrl+Enter";enabled:editor.visible&&canSave;onActivated:save(false)}
    ColumnLayout{
        visible:!compactCapture
        anchors.fill:parent;anchors.margins:24;spacing:16
        RowLayout{
            Layout.fillWidth:true;spacing:12
            ColumnLayout{
                spacing:2
                Label{text:"Noteflow";font.pixelSize:26;font.weight:Font.DemiBold;color:ink}
                Label{text:"Your notes. Only on this device.";font.pixelSize:12;color:soft}
            }
            Item{Layout.fillWidth:true}
            Button{text:"Retry local load";visible:!draftReady;enabled:!localBridge.busy;onClicked:send({action:"draft_load"})}
            Button{text:"Checklist";enabled:draftReady&&!localBridge.busy;onClicked:win.newNote("checklist");Accessible.name:"Create a checklist"}
            Button{text:"New note";enabled:draftReady&&!localBridge.busy;onClicked:win.newNote("text");Accessible.name:"Create a new note"}
        }
        RowLayout{
            Layout.fillWidth:true;spacing:8
            TextField{
                id:search;Layout.fillWidth:true;placeholderText:"Search notes · Enter to apply";enabled:draftReady&&!localBridge.busy
                onAccepted:win.refresh()
                Accessible.name:"Search notes"
            }
            Button{text:"Search";enabled:draftReady&&!localBridge.busy;onClicked:win.refresh()}
            Button{text:"Clear";enabled:draftReady&&!localBridge.busy;onClicked:{resetFilters();win.refresh()}}
            Button{text:listMode?"Masonry":"List";enabled:!localBridge.busy;onClicked:listMode=!listMode}
            Button{text:"Collections";enabled:draftReady&&!localBridge.busy;onClicked:openCollections();Accessible.name:"Manage local smart collections"}
        }
        RowLayout {
            Layout.fillWidth:true;spacing:8
            TextField {
                id:labelFilter
                Layout.fillWidth:true;Layout.minimumWidth:70
                maximumLength:80
                placeholderText:"Label path"
                enabled:draftReady&&!localBridge.busy
                Accessible.name:"Filter by label path including descendants"
                onAccepted:win.refresh()
            }
            Button {
                text:"Labels"
                enabled:draftReady&&!localBridge.busy
                Accessible.name:"Browse hierarchical labels"
                onClicked:openLabelTree()
            }
            ComboBox {
                id:kindFilter
                Layout.preferredWidth:94
                model:["Any type","Text","Checklist"]
                enabled:draftReady&&!localBridge.busy
                Accessible.name:"Filter by note type"
                onActivated:win.refresh()
            }
            ComboBox {
                id:colorFilter
                Layout.preferredWidth:92
                model:["Any color"].concat(notePalette.labels)
                enabled:draftReady&&!localBridge.busy
                Accessible.name:"Filter by note color"
                onActivated:win.refresh()
            }
        }
        ScrollView{
            id:scroller;Layout.fillWidth:true;Layout.fillHeight:true
            clip:true;contentWidth:availableWidth
            Column{
                width:scroller.availableWidth;spacing:12
                Label{text:"PINNED";font.pixelSize:12;font.weight:Font.DemiBold;color:soft;visible:pinned.notes.length>0}
                Masonry{
                    id:pinned;width:parent.width;uniformList:listMode
                    viewportTop:scroller.contentItem.contentY-y
                    viewportHeight:scroller.availableHeight
                    notes:view==="active"?win.notes.filter(n=>n.pinned):[]
                    surface:win.surface;foreground:win.ink;subtle:win.soft;outline:win.outline
                    interactive:draftReady&&!localBridge.busy;onOpened:function(n){win.openNote(n)}
                }
                Label{
                    text:activeCollectionName.length?activeCollectionName:(view==="active"?(appliedFilters?"FILTERED NOTES":"NOTES"):(view==="archive"?"ARCHIVE":"TRASH"))
                    textFormat:Text.PlainText;width:parent.width;elide:Text.ElideRight
                    font.pixelSize:12;font.weight:Font.DemiBold;color:soft;visible:recent.notes.length>0
                }
                Masonry{
                    id:recent;width:parent.width;uniformList:listMode
                    viewportTop:scroller.contentItem.contentY-y
                    viewportHeight:scroller.availableHeight
                    notes:view==="active"?win.notes.filter(n=>!n.pinned):win.notes
                    surface:win.surface;foreground:win.ink;subtle:win.soft;outline:win.outline
                    interactive:draftReady&&!localBridge.busy;onOpened:function(n){win.openNote(n)}
                }
                Label{
                    visible:win.notes.length===0&&!localBridge.busy
                    text:appliedFilters?"No matching notes.":view==="active"?"Nothing here yet. Capture your first thought.":"Nothing here."
                    wrapMode:Text.Wrap;width:parent.width;color:soft;padding:24
                }
            }
        }
        RowLayout {
            Layout.alignment:Qt.AlignHCenter
            spacing:8
            Button { text:"Previous";enabled:draftReady&&!localBridge.busy&&pageNumber>1;onClicked:previousPage() }
            Label { text:"Page "+pageNumber;color:soft;Accessible.name:"Current page "+pageNumber }
            Button { text:"Next";enabled:draftReady&&!localBridge.busy&&nextCursor!==null;onClicked:nextPage() }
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
    ColumnLayout {
        anchors.centerIn:parent
        width:Math.min(parent.width-48,400)
        visible:compactCapture&&!editor.visible
        spacing:12
        Label {Layout.fillWidth:true;text:"FlowCapture";font.pixelSize:26;font.weight:Font.DemiBold;color:ink}
        Label {Layout.fillWidth:true;text:status;wrapMode:Text.Wrap;textFormat:Text.PlainText;color:soft}
        Button {text:"Retry local recovery";enabled:!localBridge.busy;onClicked:{draftReady=false;send({action:"draft_load"})}}
        Button {text:"Close";enabled:!localBridge.busy;onClicked:Qt.quit()}
    }
    Dialog{
        id:editor;modal:true;anchors.centerIn:parent
        width:Math.min(win.width-40,640);height:Math.min(win.height-40,520)
        title:compactCapture&&recovered?"FlowCapture · Recovered draft":(compactCapture?"FlowCapture · ":"")+(editing?"Edit ":"New ")+(noteKind==="checklist"?"checklist":"note")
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
            TextField {
                id:labelEditor
                Layout.fillWidth:true
                maximumLength:1310
                placeholderText:"Labels (e.g. Work/Projects, Ideas)"
                readOnly:!editorWritable
                Accessible.name:"Note labels, comma separated; slash for nested paths"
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
            Button {
                text:"Append clipboard text"
                visible:compactCapture&&noteKind==="text"
                enabled:editorWritable
                Accessible.name:"Explicitly append plain text from clipboard"
                onClicked:appendClipboard()
            }
            Label{Layout.fillWidth:true;text:localBridge.busy?"Working locally…":dirty?status+" · Editor changes not published":status;color:soft;wrapMode:Text.Wrap;font.pixelSize:12}
            RowLayout{
                Layout.fillWidth:true
                Button{text:"Discard / close";enabled:!localBridge.busy;onClicked:requestDiscard()}
                Item{Layout.fillWidth:true}
                Button{text:compactCapture?"Save & close":"Save";visible:!editing||!editing.trashed;enabled:canSave;onClicked:win.save(false)}
            }
            RowLayout {
                visible:editorWritable
                Layout.fillWidth:true
                Button{text:"Keep draft & quit";enabled:!localBridge.busy;onClicked:checkpoint("quit",false)}
                Button{text:"Save as copy";visible:editing!==null;enabled:canSave;onClicked:save(true)}
            }
            Button {
                Layout.fillWidth:true
                visible:recoveryBlocked
                enabled:!localBridge.busy
                text:"Reload disk draft…"
                onClicked:reloadConfirm.open()
            }
            RowLayout{
                visible:!compactCapture&&editing!==null&&!recovered;Layout.fillWidth:true
                Button{text:"Detach";visible:editing!==null&&!editing.trashed&&!editing.archived
                    enabled:editorWritable&&!dirty&&!draftPresent&&!recoveryBlocked
                    Accessible.name:"Open read-only FlowStick desktop note"
                    onClicked:detachNote()}
                Button{text:editing&&editing.pinned?"Unpin":"Pin";visible:editing!==null&&!editing.trashed;enabled:!localBridge.busy&&!dirty&&!draftPresent;onClicked:win.send({action:"state",id:editing.id,revision:editing.revision,operation:editing.pinned?"unpin":"pin"})}
                Button{text:editing&&editing.archived?"Unarchive":"Archive";visible:editing!==null&&!editing.trashed;enabled:!localBridge.busy&&!dirty&&!draftPresent;onClicked:win.send({action:"state",id:editing.id,revision:editing.revision,operation:editing.archived?"unarchive":"archive"})}
                Button{text:editing&&editing.trashed?"Restore":"Trash";enabled:!localBridge.busy&&!dirty&&!draftPresent&&editing!==null;onClicked:win.send({action:"state",id:editing.id,revision:editing.revision,operation:editing.trashed?"restore":"trash"})}
            }
        }
    }
    Dialog {
        id:reloadConfirm
        parent:Overlay.overlay
        anchors.centerIn:parent
        modal:true
        title:"Reload recovery checkpoint?"
        standardButtons:Dialog.Ok|Dialog.Cancel
        width:Math.min(win.width-48,420)
        Label {
            width:parent.width
            wrapMode:Text.Wrap
            text:"Changes in this editor that were not checkpointed may be lost. The existing disk draft and committed notes will not be deleted. Copy any unsaved text before continuing."
        }
        onAccepted:{
            finishEditor()
            draftReady=false
            if(!send({action:"draft_load"}))status="Could not load local recovery. Use Retry local load."
        }
    }

    Dialog {
        id:collectionDialog
        parent:Overlay.overlay
        anchors.centerIn:parent
        modal:true
        width:Math.min(win.width-40,520)
        title:"Smart collections"
        closePolicy:Popup.NoAutoClose
        ColumnLayout {
            width:parent.width
            spacing:10
            Label {
                Layout.fillWidth:true;wrapMode:Text.Wrap
                text:"Save the current filter settings as a reusable local view. Matching notes are evaluated when opened."
                textFormat:Text.PlainText;color:soft
            }
            ComboBox {
                id:collectionPicker
                Layout.fillWidth:true
                model:collectionCatalog.map(c=>c.name)
                currentIndex:-1
                displayText:currentIndex>=0?currentText:"Choose a saved collection"
                enabled:!localBridge.busy&&collectionCatalog.length>0
                Accessible.name:"Saved collections"
                onActivated:function(i){selectCollection(i)}
            }
            Label {
                Layout.fillWidth:true;wrapMode:Text.Wrap
                visible:selectedCollection!==null
                text:selectedCollection?("Saved filter: "+selectedCollection.filter.view+
                    (selectedCollection.filter.query?" · "+selectedCollection.filter.query:"")+
                    (selectedCollection.filter.label?" · "+selectedCollection.filter.label:"")+
                    (selectedCollection.filter.kind?" · "+selectedCollection.filter.kind:"")+
                    (selectedCollection.filter.color?" · "+selectedCollection.filter.color:"")):""
                textFormat:Text.PlainText;color:soft
            }
            TextField {
                id:collectionName;Layout.fillWidth:true;maximumLength:80
                placeholderText:"Collection name"
                readOnly:localBridge.busy
                Accessible.name:"Collection name"
            }
            Label {
                id:collectionError;Layout.fillWidth:true;wrapMode:Text.Wrap
                visible:text.length>0;color:ink;textFormat:Text.PlainText
            }
            RowLayout {
                Layout.fillWidth:true
                Button {text:"Open";enabled:selectedCollection!==null&&!localBridge.busy;onClicked:applyCollection(selectedCollection)}
                Button {text:"Save current";enabled:collectionName.text.trim().length>0&&!localBridge.busy;onClicked:createCollection()}
                Button {text:"Update";enabled:selectedCollection!==null&&collectionName.text.trim().length>0&&!localBridge.busy;onClicked:collectionUpdateConfirm.open()}
            }
            RowLayout {
                Layout.fillWidth:true
                Button {text:"Refresh";enabled:!localBridge.busy;onClicked:send({action:"collections"})}
                Button {text:"Remove…";enabled:selectedCollection!==null&&!localBridge.busy;onClicked:{pendingCollection=selectedCollection;collectionRemoveConfirm.open()}}
                Item{Layout.fillWidth:true}
                Button {text:"Close";enabled:!localBridge.busy;onClicked:collectionDialog.close()}
            }
        }
    }
    Dialog {
        id:collectionUpdateConfirm;parent:Overlay.overlay;anchors.centerIn:parent
        modal:true;title:"Update collection definition?"
        width:Math.min(win.width-48,420)
        standardButtons:Dialog.Ok|Dialog.Cancel
        Label {width:parent.width;wrapMode:Text.Wrap;text:"Replace the selected collection name and filter with the current workspace settings? Notes will not be changed."}
        onAccepted:updateCollection()
    }
    Dialog {
        id:collectionRemoveConfirm;parent:Overlay.overlay;anchors.centerIn:parent
        modal:true;title:"Remove collection?"
        width:Math.min(win.width-48,420)
        standardButtons:Dialog.Ok|Dialog.Cancel
        Label {width:parent.width;wrapMode:Text.Wrap;text:"Only the saved collection definition will be removed. All matching notes and their labels remain unchanged."}
        onAccepted:removeCollection()
        onRejected:pendingCollection=null
    }

    Dialog {
        id:treeDialog;parent:Overlay.overlay;anchors.centerIn:parent
        modal:true;width:Math.min(win.width-40,560);title:"Label navigator"
        closePolicy:Popup.NoAutoClose
        ColumnLayout {
            width:parent.width;spacing:8
            RowLayout {
                Layout.fillWidth:true
                Button {text:"Up";enabled:treeParent!==null&&!localBridge.busy;onClicked:upTree()}
                Label {Layout.fillWidth:true;text:treeParent||"All labels";elide:Text.ElideRight;textFormat:Text.PlainText;color:ink;font.weight:Font.DemiBold}
                Button {text:"Show notes";enabled:treeParent!==null&&!localBridge.busy;onClicked:useLabel(treeParent)}
            }
            Label {Layout.fillWidth:true;wrapMode:Text.Wrap;text:"Counts include active, archived and trashed notes. Open a branch or filter the workspace by its path.";color:soft}
            ListView {
                id:treeList;Layout.fillWidth:true;Layout.preferredHeight:Math.min(208,Math.max(64,labelNodes.length*38))
                clip:true;model:labelNodes;spacing:2
                ScrollBar.vertical:ScrollBar{}
                delegate: ItemDelegate {
                    required property var modelData
                    width:treeList.width
                    height:36
                    highlighted:selectedNode!==null&&selectedNode.path===modelData.path
                    text:modelData.path.split("/").pop()+"  ·  "+modelData.note_count+(modelData.has_children?"  ›":"")
                    Accessible.name:modelData.path+", "+modelData.note_count+" notes"
                    enabled:!localBridge.busy
                    onClicked:{selectedNode=modelData;renamePath.text=modelData.path}
                    onDoubleClicked:if(modelData.has_children)loadTree(modelData.path,[null]);else useLabel(modelData.path)
                }
            }
            RowLayout {
                Layout.fillWidth:true
                Button {text:"Previous";enabled:treeHistory.length>1&&!localBridge.busy;onClicked:loadTree(treeParent,treeHistory.slice(0,-1))}
                Button {text:"Next";enabled:treeNext!==null&&!localBridge.busy;onClicked:loadTree(treeParent,treeHistory.concat([treeNext]))}
                Item{Layout.fillWidth:true}
                Button {text:"Browse";enabled:selectedNode!==null&&selectedNode.has_children&&!localBridge.busy;onClicked:loadTree(selectedNode.path,[null])}
                Button {text:"Filter";enabled:selectedNode!==null&&!localBridge.busy;onClicked:useLabel(selectedNode.path)}
            }
            TextField {id:renamePath;Layout.fillWidth:true;maximumLength:80;placeholderText:"New full label path";readOnly:localBridge.busy;Accessible.name:"New label subtree path"}
            Label {id:treeError;Layout.fillWidth:true;wrapMode:Text.Wrap;visible:text.length>0;textFormat:Text.PlainText;color:ink}
            RowLayout {
                Layout.fillWidth:true
                Button {text:"Rename…";enabled:selectedNode!==null&&renamePath.text.trim().length>0&&!localBridge.busy;onClicked:previewLabel({source:selectedNode.path,destination:renamePath.text})}
                Button {text:"Remove…";enabled:selectedNode!==null&&!localBridge.busy;onClicked:previewLabel({source:selectedNode.path,destination:null})}
                Item{Layout.fillWidth:true}
                Button {text:"Close";enabled:!localBridge.busy;onClicked:treeDialog.close()}
            }
        }
    }
    Dialog {
        id:impactDialog;parent:Overlay.overlay;anchors.centerIn:parent
        modal:true;width:Math.min(win.width-48,440);title:"Review label change"
        closePolicy:Popup.NoAutoClose
        ColumnLayout {
            width:parent.width;spacing:10
            Label {
                Layout.fillWidth:true;wrapMode:Text.Wrap;textFormat:Text.PlainText
                text:labelImpact?(labelImpact.destination?("Rename "+labelImpact.source+" to "+labelImpact.destination):("Remove label assignments under "+labelImpact.source))+
                    "\n"+labelImpact.label_count+" label definitions · "+labelImpact.note_count+" notes · "+labelImpact.collection_count+" directly dependent saved collections.\nOther collections may change membership. Note content will not be deleted.":""
            }
            Label {
                Layout.fillWidth:true;wrapMode:Text.Wrap;textFormat:Text.PlainText
                visible:labelImpact!==null&&(labelImpact.draft_blocked||(!labelImpact.destination&&labelImpact.collection_count>0))
                text:labelImpact&&labelImpact.draft_blocked?"Resolve the existing recovery draft first.":"Update dependent saved collections before removing this branch."
                color:ink
            }
            RowLayout {
                Layout.fillWidth:true
                Item{Layout.fillWidth:true}
                Button {text:"Cancel";enabled:!localBridge.busy;onClicked:impactDialog.close()}
                Button {text:"Apply";enabled:labelImpact!==null&&!labelImpact.draft_blocked&&(labelImpact.destination!==null||labelImpact.collection_count===0)&&!localBridge.busy;onClicked:{impactDialog.close();applyLabelImpact()}}
            }
        }
    }

    Dialog {
        id:discardConfirm;parent:Overlay.overlay;anchors.centerIn:parent
        modal:true;width:Math.min(win.width-48,420);title:"Discard editor changes?"
        standardButtons:Dialog.Ok|Dialog.Cancel
        Label {width:parent.width;wrapMode:Text.Wrap;text:"Discard the current unfinished changes and their local recovery checkpoint? Committed notes are not deleted."}
        onAccepted:discardEditor()
    }

}
