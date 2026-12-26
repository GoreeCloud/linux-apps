#include <QCoreApplication>
#include <QGuiApplication>
#include <QIcon>
#include <QImage>
#include <QPixmap>
#include <QCryptographicHash>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QProcess>
#include <QTimer>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonArray>
#include <QFileInfo>
#include <QVariantMap>
#include <QRegularExpression>
#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QVariant>
#include <QUrl>
#include <QDebug>
#include <QQuickStyle>
#include <QQuickWindow>
#include <unistd.h>

// Fixed v2 six-scope counts-only boundary. A successful child exit alone is insufficient.
static bool validPackageSummary(const QJsonObject &object) {
    if(object.size()!=6 || !object.value("schema_version").isDouble() ||
       object.value("schema_version").toDouble()!=2.0 ||
       object.value("kind").toString()!="package_summary" ||
       object.value("scope").toString()!="package_inventory" ||
       !object.value("complete_for_all_sources").isBool() ||
       object.value("complete_for_all_sources").toBool() ||
       !object.value("operations_supported").isBool() ||
       object.value("operations_supported").toBool() ||
       !object.value("sources").isArray()) return false;
    const QStringList sources={"dpkg","flatpak","flatpak","snap","rpm","pacman"};
    const QStringList scopes={"system","user","system","system","system","system"};
    const auto rows=object.value("sources").toArray();
    if(rows.size()!=sources.size()) return false;
    for(qsizetype i=0;i<rows.size();++i) {
        if(!rows.at(i).isObject()) return false;
        const auto row=rows.at(i).toObject();
        if(row.size()!=4 || row.value("source").toString()!=sources.at(i) ||
           row.value("scope").toString()!=scopes.at(i)) return false;
        const auto state=row.value("state").toString();
        const auto count=row.value("count");
        if(state=="observed") {
            if(!count.isDouble() || count.toDouble()<0 || count.toDouble()>20000 ||
               count.toDouble()!=count.toInt(-1)) return false;
        } else if((state!="unavailable" && state!="not_installed") || !count.isNull()) return false;
    }
    return true;
}

static bool packageSummaryFixturesOk() {
    const auto valid=QJsonDocument::fromJson(R"({"schema_version":2,"kind":"package_summary","scope":"package_inventory","complete_for_all_sources":false,"operations_supported":false,"sources":[{"source":"dpkg","scope":"system","state":"observed","count":2532},{"source":"flatpak","scope":"user","state":"observed","count":0},{"source":"flatpak","scope":"system","state":"observed","count":17},{"source":"snap","scope":"system","state":"observed","count":5},{"source":"rpm","scope":"system","state":"unavailable","count":null},{"source":"pacman","scope":"system","state":"not_installed","count":null}]})").object();
    if(!validPackageSummary(valid)) return false;
    for(const auto &flag:{"operations_supported","complete_for_all_sources"}) {
        auto bad=valid; bad[flag]=true;
        if(validPackageSummary(bad)) return false;
    }
    auto rows=valid.value("sources").toArray();
    auto bad=valid; auto row=rows.at(4).toObject();
    row["count"]=0; rows[4]=row; bad["sources"]=rows;
    if(validPackageSummary(bad)) return false;
    rows=valid.value("sources").toArray();
    row=rows.at(0).toObject(); row["count"]=0.5; rows[0]=row; bad["sources"]=rows;
    if(validPackageSummary(bad)) return false;
    rows=valid.value("sources").toArray();
    rows[0]=rows.at(1); bad["sources"]=rows;
    if(validPackageSummary(bad)) return false;
    rows=valid.value("sources").toArray();
    row=rows.at(0).toObject(); row["name"]="private-name"; rows[0]=row; bad["sources"]=rows;
    if(validPackageSummary(bad)) return false;
    bad=valid; bad["schema_version"]=1;
    if(validPackageSummary(bad)) return false;
    bad=valid; rows=valid.value("sources").toArray(); rows.removeFirst(); bad["sources"]=rows;
    if(validPackageSummary(bad)) return false;
    bad=valid; rows=valid.value("sources").toArray(); row=rows.at(0).toObject();
    row["state"]="unavailable"; row["count"]=QJsonValue(QJsonValue::Null); rows[0]=row; bad["sources"]=rows;
    return validPackageSummary(bad);
}

class Bridge final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    Q_PROPERTY(QString error READ error NOTIFY changed)
    Q_PROPERTY(QVariantMap data READ data NOTIFY changed)
    Q_PROPERTY(QString page READ page NOTIFY changed)
public:
    explicit Bridge(QObject *parent=nullptr):QObject(parent) {
        // Resolve the running Linux executable once, independently of argv[0],
        // the installed command symlink and future current-selector switches.
        const auto self=QFileInfo("/proc/self/exe").canonicalFilePath();
        if(!self.isEmpty() && QFileInfo(self).isFile()) binaryDir=QFileInfo(self).absolutePath();
        timeout.setSingleShot(true);
        connect(&timeout,&QTimer::timeout,this,[this]{ failed=true; child.kill(); });
        connect(&child,&QProcess::readyReadStandardOutput,this,[this]{
            QByteArray chunk=child.readAllStandardOutput();
            if (chunk.size()>maxOutput-buffer.size()) { failed=true; child.kill(); return; }
            buffer+=chunk;
        });
        connect(&child,&QProcess::readyReadStandardError,this,[this]{ child.readAllStandardError(); });
        connect(&child,&QProcess::errorOccurred,this,[this](QProcess::ProcessError e){
            if (e==QProcess::FailedToStart) { timeout.stop(); finishError(); }
        });
        connect(&child,qOverload<int,QProcess::ExitStatus>(&QProcess::finished),this,
          [this](int code,QProcess::ExitStatus status){
            timeout.stop();
            auto rest=child.readAllStandardOutput();
            if(rest.size()>maxOutput-buffer.size()) failed=true; else buffer+=rest;
            if(failed || status!=QProcess::NormalExit || code!=0) { finishError(); return; }
            QJsonParseError parse;
            const auto doc=QJsonDocument::fromJson(buffer,&parse);
            const auto object=doc.object();
            const auto kind=object.value("kind").toString();
            if(parse.error!=QJsonParseError::NoError || !doc.isObject() ||
               object.value("schema_version").toInt()!=(current=="Packages" ? 2 : 1) ||
               (current=="Overview" ? object.value("scope").toString()!="linux_procfs" :
                kind!=expectedKind)) { finishError(); return; }
            if(current=="Packages" && !validPackageSummary(object)) { finishError(); return; }
            if(expectedKind=="process_control" &&
               (object.size()!=9 || !object.value("audit_recorded").isBool() ||
                !object.value("receipt_id").isDouble() || object.value("receipt_id").toInteger(-1)<0 ||
                object.value("receipt_id").toInteger(-1)>=65536 || !object.value("signal_sent").isBool() ||
                !object.value("signal_sent").toBool() || !object.value("state_observed").isBool() ||
                !object.value("pid").isDouble() || !object.value("start_ticks").isDouble() ||
                object.value("pid").toInteger()!=controlPid ||
                object.value("start_ticks").toInteger()!=controlStart ||
                object.value("action").toString()!=controlAction)) {finishError();return;}
            values=object.toVariantMap();
            message.clear(); active=false; emit busyChanged(); emit changed();
          });
    }
    ~Bridge() override { if(child.state()!=QProcess::NotRunning){child.kill();child.waitForFinished(1000);} }
    bool busy() const { return active; }
    QString error() const { return message; }
    QString page() const { return current; }
    QVariantMap data() const { return values; }
    Q_INVOKABLE void refresh(const QString &requested) {
        if(active) return;
        QStringList args;
        if(requested=="Overview"){args={"status"}; expectedKind.clear();}
        else if(requested=="CPU"){args={"cpu","cores"}; expectedKind="cpu_cores";}
        else if(requested=="Processes"){args={"process","list"}; expectedKind="same_uid_processes";}
        else if(requested=="Hierarchy"){args={"process","tree"}; expectedKind="process_tree";}
        else if(requested=="Memory"){args={"memory","pressure"}; expectedKind="memory_detail";}
        else if(requested=="Storage"){args={"storage","list"}; expectedKind="block_devices";}
        else if(requested=="Hardware"){args={"hardware","status"}; expectedKind="hardware_status";}
        else if(requested=="Network"){args={"network","status"}; expectedKind="network_status";}
        else if(requested=="Diagnostics"){args={"diagnose"}; expectedKind="diagnostics";}
        else if(requested=="Services"){args={"services","list"}; expectedKind="service_status";}
        else if(requested=="Startup"){args={"startup","status"}; expectedKind="startup_units";}
        else if(requested=="Desktop Startup"){args={"startup","desktop"}; expectedKind="desktop_autostart";}
        else return;
        args.append("--json");
        launch(requested,args);
    }
    Q_INVOKABLE void inspectProcess(const QString &pid) {
        if(active || pid.isEmpty() || pid.size()>10) return;
        for(const auto ch:pid) if(ch<'0'||ch>'9') return;
        bool ok=false;
        const auto value=pid.toUInt(&ok);
        if(!ok || value==0) return;
        values.clear();
        expectedKind="process_inspect";
        launch("Inspector",{"process","inspect",QString::number(value),"--json"});
    }
    Q_INVOKABLE void controlProcess(const QString &action,const QString &pid,const QString &start,const QString &token) {
        if(active || current!="Inspector" || expectedKind!="process_inspect" ||
           !values.value("operations_supported").toBool() ||
           (action=="terminate" ? values.value("terminate_token").toString()!=token :
             ((action!="pause" && action!="resume") || values.value("control_action").toString()!=action ||
              values.value("control_token").toString()!=token)) ||
           !QRegularExpression("^[0-9]{1,10}$").match(pid).hasMatch() ||
           !QRegularExpression("^[0-9]{1,16}$").match(start).hasMatch() ||
           !QRegularExpression("^[a-f0-9]{64}$").match(token).hasMatch()) return;
        bool pOk=false,sOk=false;
        const auto p=pid.toLongLong(&pOk), t=start.toLongLong(&sOk);
        if(!pOk || !sOk || p<=1 || p>2147483647 || t<=0 || t>9007199254740991LL ||
           values.value("pid").toLongLong()!=p || values.value("start_ticks").toLongLong()!=t) return;
        controlPid=p; controlStart=t; controlAction=action;
        expectedKind="process_control"; values.clear();
        launch("Inspector",{"process","control",action,pid,start,token,action=="terminate"?"--confirm-terminate":"--confirm","--json"});
    }
    Q_INVOKABLE void scanFolder(const QUrl &url,bool mapped) {
        if(active || !url.isLocalFile() || !url.host().isEmpty()) return;
        const auto path=url.toLocalFile();
        if(!QDir::isAbsolutePath(path) || path.size()>4096 || path.contains(QChar::Null)) return;
        expectedKind="directory_scan";
        values.clear();
        launch("Analysis",{"storage",mapped ? "map" : "scan",path,"--json"});
    }
    Q_INVOKABLE void findDuplicates(const QUrl &url) {
        if(active || !url.isLocalFile() || !url.host().isEmpty()) return;
        const auto path=url.toLocalFile();
        if(!QDir::isAbsolutePath(path) || path.size()>4096 || path.contains(QChar::Null)) return;
        expectedKind="duplicate_inventory";
        values.clear();
        launch("Duplicates",{"storage","duplicates",path,"--json"});
    }
    Q_INVOKABLE void observePackages() {
        if(active) return;
        values.clear();
        expectedKind="package_summary";
        launch("Packages",{"packages","summary","--all-sources","--json"});
    }
    Q_INVOKABLE void previewCleaner() {
        if(active) return;
        expectedKind="clean_preview";
        values.clear();
        launch("Cleaner",{"clean","preview","--json"});
    }
    Q_INVOKABLE void cancelScan() {
        if(active && (current=="Analysis" || current=="Cleaner" || current=="Duplicates")){ canceled=true; failed=true; child.kill(); }
    }
signals:
    void busyChanged();
    void changed();
private:
    void launch(const QString &requested,const QStringList &args) {
        if(current!=requested) values.clear();
        current=requested;
        const QString executable=binaryDir+"/gc-system";
        const QFileInfo info(executable);
        if(binaryDir.isEmpty() || !info.isFile() || !info.isExecutable() || info.isSymLink() || ::geteuid()==0){
            finishError();return;
        }
        buffer.clear(); failed=false; canceled=false; active=true; message.clear();
        emit busyChanged(); emit changed();
        child.setProgram(executable); child.setArguments(args);
        child.setWorkingDirectory(binaryDir);
        child.start(QIODevice::ReadOnly); timeout.start(requested=="Packages" ? 40000 : 5000);
    }
    static constexpr qsizetype maxOutput=4*1024*1024;
    QProcess child;
    QTimer timeout;
    QByteArray buffer;
    bool active=false, failed=false, canceled=false;
    QString current, expectedKind, message, binaryDir, controlAction;
    qint64 controlPid=0,controlStart=0;
    QVariantMap values;
    void finishError(){ values.clear(); message=canceled ? "Scan canceled." : expectedKind=="process_control" ? "Action refused or outcome unavailable (including local receipt storage). Re-inspect before retrying." : "Observation unavailable. Check the local CLI and permissions."; active=false; emit busyChanged(); emit changed(); }
};
int main(int argc,char **argv) {
    QGuiApplication app(argc,argv);
    if(::geteuid()==0) return 2;
    app.setApplicationName("GoreeCloud System Manager"); // Names the settings folder. People see the display name.
    app.setApplicationDisplayName("System Manager");
    app.setOrganizationName("GoreeCloud");
    app.setDesktopFileName("com.goreecloud.systemmanager");
    QFile iconSource(":/brand/pulse-frame.svg");
    if(!iconSource.open(QIODevice::ReadOnly) ||
       QCryptographicHash::hash(iconSource.readAll(),QCryptographicHash::Sha256).toHex()!="3069fb4c7d7d70cf5e0c051a6ad295cf9de180af98290b8c72179e4a5f2e358c") {
        qWarning("Official System Manager icon integrity failed"); return 1;
    }
    const QIcon icon(":/brand/pulse-frame.svg");
    if(icon.isNull()) {qWarning("Official System Manager icon unavailable"); return 1;}
    app.setWindowIcon(icon);
    if(app.arguments().contains("--verify-icon") || app.arguments().contains("--self-test")){
        for(int size:{16,32,48,128}){
            const auto img=app.windowIcon().pixmap(size,size).toImage().convertToFormat(QImage::Format_ARGB32);
            bool light=false,dark=false,transparent=false;
            for(int y=0;y<img.height();y++) for(int x=0;x<img.width();x++){
                const auto c=img.pixel(x,y);
                if(qAlpha(c)>240 && qRed(c)>220 && qGreen(c)>220 && qBlue(c)>220) light=true;
                if(qAlpha(c)>240 && qRed(c)<60 && qGreen(c)<60 && qBlue(c)<60) dark=true;
                if(qAlpha(c)<20) transparent=true;
            }
            if(img.width()!=size || img.height()!=size || !light || !dark || !transparent){
                qWarning("Official System Manager icon render failed at %d",size); return 1;
            }
        }
        qInfo("Official Pulse Frame source and 16/32/48/128 px renders verified");
        if(app.arguments().contains("--verify-icon")) return 0;
    }
    QQuickStyle::setStyle("Basic");
    Bridge bridge;
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("telemetry",&bridge);
    engine.load(QUrl("qrc:/Main.qml"));
    if(engine.rootObjects().isEmpty()) return 1;
    if(app.arguments().contains("--self-test")) {
        if(!packageSummaryFixturesOk()){ qWarning("Package summary fixture contract failed"); return 1; }
        QObject *root=engine.rootObjects().first();
        root->setProperty("paused",true);
        QTemporaryDir fixture;
        if(!fixture.isValid()) return 1;
        QFile file(fixture.filePath("sample"));
        if(!file.open(QIODevice::WriteOnly) || file.write("abc",3)!=3) return 1;
        file.close();
        QDir dir(fixture.path());
        if(!dir.mkpath("alpha/nested")) return 1;
        QFile nested(fixture.filePath("alpha/nested/sample"));
        if(!nested.open(QIODevice::WriteOnly) || nested.write("defg",4)!=4) return 1;
        nested.close();
        QStringList pages={"Overview","CPU","Processes","Hierarchy","Inspector","Memory","Storage","Analysis","Duplicates","Cleaner","Hardware","Network","Services","Startup","Desktop Startup","Diagnostics","Packages"};
        const bool capturePreview=app.arguments().contains("--capture-preview");
        QTemporaryDir captures(QDir::tempPath()+"/gc-system-visual-XXXXXX");
        if(capturePreview){
            if(!captures.isValid()) return 1;
            captures.setAutoRemove(false);
            qInfo().noquote()<<"Private aggregate screenshot directory:"<<captures.path();
        }
        // Queue the latest selection while an ordinary observation is in flight.
        // It must complete even when automatic sampling is paused.
        if(!bridge.busy()) bridge.refresh("Overview");
        if(!bridge.busy() ||
           !QMetaObject::invokeMethod(root,"navigate",Q_ARG(QVariant,QVariant("CPU"))) ||
           !QMetaObject::invokeMethod(root,"navigate",Q_ARG(QVariant,QVariant("Overview"))) ||
           root->property("queuedPage").toString()!="Overview" ||
           root->property("destination").toString()!="Overview") {
            qWarning("Desktop qualification failed: queued navigation"); return 1;
        }
        auto selectorOk=[&](const QString &name,const QString &label){
            auto *box=root->findChild<QObject *>(name);
            if(!box) return false;
            auto *content=box->property("contentItem").value<QObject *>();
            return content && box->property("width").toDouble()>=112 &&
                content->property("width").toDouble()>=60 &&
                content->property("text").toString()==label;
        };
        int step=0;
        QTimer poll;
        QObject::connect(&poll,&QTimer::timeout,&app,[&]{
            if(bridge.busy() || !root->property("queuedPage").toString().isEmpty()) return;
            if(!bridge.error().isEmpty() || bridge.page()!=pages.at(step) ||
               root->property("destination").toString()!=pages.at(step) || bridge.data().isEmpty()) {
                qWarning("Desktop qualification failed: sample or navigation");
                app.exit(1); return;
            }
            QVariant geometryOk;
            if(!QMetaObject::invokeMethod(root,"navigationGeometryOk",Q_RETURN_ARG(QVariant,geometryOk)) || !geometryOk.toBool()){
                qWarning("Desktop qualification failed: navigation geometry/glyph"); app.exit(1); return;
            }
            if(pages.at(step)=="Storage") {
                QVariant fixtureOk;
                if(!QMetaObject::invokeMethod(root,"storageFixtureOk",Q_RETURN_ARG(QVariant,fixtureOk)) ||
                   !fixtureOk.toBool() || !selectorOk("storageKindSelector","All devices")){
                    qWarning("Desktop qualification failed: storage capacity comparison/filter"); app.exit(1);return;
                }
                const auto fs=bridge.data().value("filesystems").toMap();
                const auto volumes=fs.value("rows").toList();
                if(fs.value("scope")!="root_and_owned_home" || volumes.size()!=2 ||
                   volumes.at(0).toMap().value("scope")!="root" || volumes.at(1).toMap().value("scope")!="home" ||
                   root->property("filesystemRows").toList().size()!=2) {
                    qWarning("Desktop qualification failed: filesystem observation contract"); app.exit(1);return;
                }
                for(const auto &r:volumes){
                    const auto row=r.toMap();
                    if(row.value("state")=="measured"){
                        const auto cap=row.value("capacity").toMap();
                        const auto total=cap.value("total_bytes").toULongLong();
                        const auto free=cap.value("free_bytes").toULongLong();
                        const auto available=cap.value("available_bytes").toULongLong();
                        if(available>free || free>total || cap.value("used_bytes").toULongLong()!=total-free ||
                           cap.value("reserved_bytes").toULongLong()!=free-available){
                            qWarning("Desktop qualification failed: filesystem accounting"); app.exit(1);return;
                        }
                    }
                }
                root->setProperty("storageMode",1);
                auto *usage=root->findChild<QObject *>("filesystemUsageView");
                if(!usage || !usage->property("visible").toBool()){
                    qWarning("Desktop qualification failed: filesystem view selection"); app.exit(1);return;
                }
                root->setProperty("storageMode",0);
                const auto rows=bridge.data().value("rows").toList();
                if(root->property("storageVisible").toList().size()!=rows.size()){
                    qWarning("Desktop qualification failed: storage count"); app.exit(1);return;
                }
                if(!rows.isEmpty()){
                    root->setProperty("storageSelected",rows.first().toMap().value("name"));
                    if(root->property("storageDetail").isNull()){
                        qWarning("Desktop qualification failed: storage selection"); app.exit(1);return;
                    }
                    root->setProperty("storageQuery","zz_no_matching_block_7cb4e3");
                    if(!root->property("storageVisible").toList().isEmpty() ||
                       !root->property("storageSelected").toString().isEmpty()){
                        qWarning("Desktop qualification failed: stale storage selection"); app.exit(1);return;
                    }
                    root->setProperty("storageQuery","");
                }
            }
            if(pages.at(step)=="Processes") {
                if(!selectorOk("processSortSelector","Memory")){
                    qWarning("Desktop qualification failed: process selector label/width"); app.exit(1);return;
                }
                const int total=root->property("visibleProcessCount").toInt();
                root->setProperty("processQuery","zz_no_matching_process_7cb4e3");
                const int empty=root->property("visibleProcessCount").toInt();
                root->setProperty("processQuery","");
                if(total<1 || empty!=0 || root->property("visibleProcessCount").toInt()!=total) {
                    qWarning("Desktop qualification failed: filtering"); app.exit(1); return;
                }
                root->setProperty("processSort",1);
            }
            if(pages.at(step)=="Analysis" &&
               (bridge.data().value("logical_bytes").toLongLong()!=7 ||
                bridge.data().value("unique_files").toInt()!=2 || bridge.data().value("partial").toBool() || bridge.data().value("filesystem").toMap().value("total_bytes").toLongLong()<=0 || bridge.data().value("size_buckets").toList().size()!=4)) {
                qWarning("Desktop qualification failed: scan result"); app.exit(1); return;
            }
            if(pages.at(step)=="Analysis") {
                const auto groups=bridge.data().value("map_groups").toList();
                int folder=-1;
                qlonglong logical=0,allocated=0;
                for(qsizetype i=0;i<groups.size();i++){
                    const auto g=groups[i].toMap();
                    logical+=g.value("logical_bytes").toLongLong();
                    allocated+=g.value("allocated_bytes").toLongLong();
                    if(g.value("kind").toString()=="folder") folder=int(i);
                }
                if(groups.size()!=2 || folder<0 || logical!=7 || allocated!=bridge.data().value("allocated_bytes").toLongLong()) {
                    qWarning("Desktop qualification failed: map reconciliation"); app.exit(1); return;
                }
                root->setProperty("mapLogical",true);
                if(root->property("mapRects").toList().size()!=2 ||
                   !QMetaObject::invokeMethod(root,"chooseMapGroup",Q_ARG(QVariant,QVariant(folder))) ||
                   root->property("mapLevel").toInt()!=folder) {
                    qWarning("Desktop qualification failed: map drill-down"); app.exit(1); return;
                }
                QMetaObject::invokeMethod(root,"mapBack");
                root->setProperty("mapLogical",false);
            }
            if(pages.at(step)=="Cleaner" &&
               (bridge.data().value("kind").toString()!="clean_preview" ||
                bridge.data().value("execution_supported").toBool() ||
                bridge.data().value("cache_present").toBool() ||
                bridge.data().value("rows").toList().size()!=4)) {
                qWarning("Desktop qualification failed: isolated cleaner preview"); app.exit(1); return;
            }
            if(pages.at(step)=="Hardware" && (!bridge.data().contains("batteries") || !bridge.data().contains("thermal_zones") || !bridge.data().contains("gpus"))) {
                qWarning("Desktop qualification failed: hardware schema"); app.exit(1); return;
            }
            if(pages.at(step)=="Network" && (!bridge.data().contains("rows") || bridge.data().value("sample_ms").toInt()<300)) {
                qWarning("Desktop qualification failed: network schema"); app.exit(1); return;
            }
            if(pages.at(step)=="Inspector" &&
               (bridge.data().value("pid").toLongLong()!=QCoreApplication::applicationPid() ||
                bridge.data().value("operations_supported").toBool() || bridge.data().value("threads").toLongLong()<1)) {
                qWarning("Desktop qualification failed: own-process inspection"); app.exit(1); return;
            }
            if(pages.at(step)=="Inspector"){
                auto *preview=root->findChild<QObject *>("processControlPreview");
                auto *terminate=root->findChild<QObject *>("processTerminatePreview");
                if(!preview || preview->property("visible").toBool() || !terminate || terminate->property("visible").toBool() ||
                   !bridge.data().value("terminate_token").isNull() ||
                   !bridge.data().value("control_action").isNull() ||
                   !bridge.data().value("control_token").isNull()){
                    qWarning("Desktop qualification failed: protected process controls"); app.exit(1);return;
                }
                bridge.controlProcess("pause",QString::number(QCoreApplication::applicationPid()),
                                      bridge.data().value("start_ticks").toString(),QString(64,'0'));
                bridge.controlProcess("terminate",QString::number(QCoreApplication::applicationPid()),
                                      bridge.data().value("start_ticks").toString(),QString(64,'0'));
                if(bridge.busy() || bridge.data().value("kind")!="process_inspect"){
                    qWarning("Desktop qualification failed: protected control dispatch"); app.exit(1);return;
                }
            }
            if(pages.at(step)=="Diagnostics" &&
               (bridge.data().value("rows").toList().size()!=5 || bridge.data().value("history_available").toBool())) {
                qWarning("Desktop qualification failed: diagnostic schema"); app.exit(1); return;
            }
            if(pages.at(step)=="Hierarchy") {
                auto rows=bridge.data().value("rows").toList();
                auto groups=bridge.data().value("groups").toList();
                qsizetype count=0;
                for(const auto &g:groups) count+=g.toMap().value("process_count").toInt();
                if(rows.isEmpty() || count!=rows.size()) {
                    qWarning("Desktop qualification failed: hierarchy accounting"); app.exit(1); return;
                }
                root->setProperty("groupTreeByName",true);
                root->setProperty("groupTreeByName",false);
            }
            if(pages.at(step)=="Services" || pages.at(step)=="Startup") {
                const auto scopes=bridge.data().value("scopes").toList();
                qsizetype count=0;
                for(const auto &s:scopes) count+=s.toMap().value("count").toInt();
                if(scopes.size()!=2 || count!=bridge.data().value("rows").toList().size() ||
                   bridge.data().value("operations_supported").toBool()) {
                    qWarning("Desktop qualification failed: service scope reconciliation"); app.exit(1); return;
                }
                root->setProperty("serviceScope","user");
                root->setProperty("serviceQuery","zz_no_matching_service_714e");
                root->setProperty("failedOnly",true);
                root->setProperty("serviceScope","all");
                root->setProperty("serviceQuery","");
                root->setProperty("failedOnly",false);
            }
            if(pages.at(step)=="Desktop Startup") {
                const auto rows=bridge.data().value("rows").toList();
                bool hidden=false,conditional=false;
                for(const auto &r:rows){
                    const auto row=r.toMap();
                    if(row.value("entry").toString()=="override.desktop" && row.value("state").toString()=="hidden") hidden=true;
                    if(row.value("entry").toString()=="check.desktop" && row.value("state").toString()=="conditional") conditional=true;
                }
                if(rows.size()!=2 || !hidden || !conditional || bridge.data().value("shadowed_entries").toInt()!=1 ||
                   bridge.data().value("partial").toBool() || bridge.data().value("operations_supported").toBool()){
                    qWarning("Desktop qualification failed: autostart fixture"); app.exit(1); return;
                }
                root->setProperty("autostartFilter",3);
                root->setProperty("autostartQuery","override");
                root->setProperty("autostartFilter",0);
                root->setProperty("autostartQuery","");
            }
            if(pages.at(step)=="Duplicates") {
                const auto groups=bridge.data().value("groups").toList();
                if(groups.size()!=1 || bridge.data().value("duplicate_files").toInt()!=2 ||
                   bridge.data().value("redundant_logical_bytes").toLongLong()!=3 ||
                   bridge.data().value("operations_supported").toBool() || bridge.data().value("partial").toBool()){
                    qWarning("Desktop qualification failed: duplicate fixture"); app.exit(1); return;
                }
            }
            if(pages.at(step)=="Services" || pages.at(step)=="Startup"){
                if(!selectorOk("serviceScopeSelector","All scopes")){
                    qWarning("Desktop qualification failed: scope selector label/width"); app.exit(1);return;
                }
                root->setProperty("serviceScope","user");
                if(!selectorOk("serviceScopeSelector","User")){
                    qWarning("Desktop qualification failed: scope selector binding"); app.exit(1);return;
                }
                root->setProperty("serviceScope","all");
            }
            if(pages.at(step)=="Desktop Startup" && !selectorOk("autostartStateSelector","All states")){
                qWarning("Desktop qualification failed: autostart selector label/width"); app.exit(1);return;
            }
            if(capturePreview && (pages.at(step)=="Overview" || pages.at(step)=="CPU" || pages.at(step)=="Memory" || pages.at(step)=="Analysis")){
                auto *w=qobject_cast<QQuickWindow *>(root);
                const auto shot=w ? w->grabWindow() : QImage{};
                if(shot.isNull() || !shot.save(captures.filePath(pages.at(step)+".png"))){
                    qWarning("Desktop qualification failed: aggregate screenshot capture"); app.exit(1); return;
                }
            }
            if(pages.at(step)=="Packages") {
                const auto rows=bridge.data().value("sources").toList();
                if(rows.size()!=6 || !root->property("manualPage").toBool() ||
                   root->property("packageRows").toList().size()!=6 ||
                   !root->findChild<QObject *>("packageObserveButton")) {
                    qWarning("Desktop qualification failed: package summary"); app.exit(1);return;
                }
                qInfo("Six-scope package summary view and strict contract fixtures passed");
            }
            if(++step==pages.size()) {
                poll.stop();
                QTimer::singleShot(350,&app,[&]{ qInfo("Desktop self-test passed: seventeen views, responsive navigation/glyphs, queued navigation and selector labels, protected scan, storage filter/selection/scale/filesystem accounting, process filter/hierarchy/inspection, synthetic scan/map drill-down, duplicate fixture, isolated cleaner preview, hardware/network, services/startup/desktop autostart and diagnostics"); app.exit(0); }); return;
            }
            root->setProperty("darkMode",step%2==0 || (capturePreview && pages.at(step)=="CPU"));
            root->setProperty("width",step%3==0 ? 720 : step%3==1 ? 1050 : 1150);
            root->setProperty("height",step%3==0 ? 480 : step%3==1 ? 700 : 740);
            if(!QMetaObject::invokeMethod(root,"navigate",Q_ARG(QVariant,QVariant(pages.at(step))))) {
                app.exit(1);return;
            }
            if(pages.at(step)=="Inspector") bridge.inspectProcess(QString::number(QCoreApplication::applicationPid()));
            if(pages.at(step)=="Analysis") bridge.scanFolder(QUrl::fromLocalFile(fixture.path()),true);
            if(pages.at(step)=="Duplicates") {
                if(!dir.mkpath("duplicate-fixture")){app.exit(1);return;}
                for(const auto &name:{"one","two","different"}){
                    QFile f(fixture.filePath("duplicate-fixture/"+QString::fromLatin1(name)));
                    if(!f.open(QIODevice::WriteOnly) || f.write(QString::fromLatin1(name)=="different"?"abd":"abc",3)!=3){app.exit(1);return;}
                }
                bridge.findDuplicates(QUrl::fromLocalFile(fixture.filePath("duplicate-fixture")));
                if(!bridge.busy() ||
                   !QMetaObject::invokeMethod(root,"navigate",Q_ARG(QVariant,QVariant("Overview"))) ||
                   root->property("destination").toString()!="Duplicates"){
                    qWarning("Desktop qualification failed: explicit scan navigation protection"); app.exit(1);return;
                }
            }
            if(pages.at(step)=="Desktop Startup") {
                if(!dir.mkpath("xdg-user/autostart") || !dir.mkpath("xdg-system/autostart")) {app.exit(1);return;}
                const auto writeEntry=[&](const QString &relative,const QByteArray &content){
                    QFile f(fixture.filePath(relative));
                    return f.open(QIODevice::WriteOnly) && f.write(content)==content.size() &&
                        f.setPermissions(QFileDevice::ReadOwner|QFileDevice::WriteOwner);
                };
                if(!QFile::setPermissions(fixture.filePath("xdg-user/autostart"),QFileDevice::ReadOwner|QFileDevice::WriteOwner|QFileDevice::ExeOwner) ||
                   !QFile::setPermissions(fixture.filePath("xdg-system/autostart"),QFileDevice::ReadOwner|QFileDevice::WriteOwner|QFileDevice::ExeOwner) ||
                   !writeEntry("xdg-user/autostart/override.desktop","[Desktop Entry]\nHidden=true\n") ||
                   !writeEntry("xdg-system/autostart/override.desktop","[Desktop Entry]\nType=Application\nExec=never-run\n") ||
                   !writeEntry("xdg-system/autostart/check.desktop","[Desktop Entry]\nType=Application\nExec=never-run\nTryExec=/never-check\n")){
                    app.exit(1);return;
                }
                qputenv("XDG_CONFIG_HOME",fixture.filePath("xdg-user").toUtf8());
                qputenv("XDG_CONFIG_DIRS",fixture.filePath("xdg-system").toUtf8());
                qputenv("XDG_CURRENT_DESKTOP","GNOME");
                bridge.refresh("Desktop Startup");
            }
            if(pages.at(step)=="Packages") {
                if(bridge.busy() || !root->property("manualPage").toBool() ||
                   !root->property("packageRows").toList().isEmpty()){
                    qWarning("Desktop qualification failed: package observation must be opt-in"); app.exit(1);return;
                }
                auto *button=root->findChild<QObject *>("packageObserveButton");
                if(!button || !QMetaObject::invokeMethod(button,"clicked") || !bridge.busy()){
                    qWarning("Desktop qualification failed: explicit package observation"); app.exit(1);return;
                }
            }
            if(pages.at(step)=="Cleaner") {
                // Self-test only: route the explicit preview into the disposable fixture.
                qputenv("XDG_CACHE_HOME",fixture.path().toUtf8());
                bridge.previewCleaner();
            }
        });
        QTimer::singleShot(60000,&app,[&]{qWarning("Desktop qualification timed out"); app.exit(1);});
        poll.start(75);
        return app.exec();
    }
    return app.exec();
}
#include "main.moc"
