#include <QGuiApplication>
#include <QClipboard>
#include <QMimeData>
#include <QJsonArray>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QProcess>
#include <QTimer>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTemporaryDir>
#include <QFileInfo>
#include <QDir>
#include <memory>
#include <QWindow>
#include <QPointer>
#include "Activation.h"

class LocalBridge final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
public:
    explicit LocalBridge(QObject *parent=nullptr): QObject(parent) {
        timeout_.setSingleShot(true);
        connect(&timeout_, &QTimer::timeout, this, [this]{
            reason_="Local operation timed out. Refresh before retrying.";
            child_.kill();
        });
        connect(&child_, &QProcess::readyReadStandardOutput, this, [this]{
            output_ += child_.readAllStandardOutput();
            if(output_.size()>8*1024*1024){reason_="Local response exceeded limit.";child_.kill();}
        });
        connect(&child_, &QProcess::readyReadStandardError, this, [this]{child_.readAllStandardError();});
        connect(&child_, &QProcess::started, this, [this]{
            child_.write(input_); input_.clear(); child_.closeWriteChannel();
        });
        connect(&child_, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error){
            if(error==QProcess::FailedToStart) finish(false,"Local engine unavailable.");
        });
        connect(&child_, qOverload<int,QProcess::ExitStatus>(&QProcess::finished), this,[this](int code,QProcess::ExitStatus status){
            output_+=child_.readAllStandardOutput();
            if(!reason_.isEmpty()) {finish(false,reason_);return;}
            if(code!=0 || status!=QProcess::NormalExit){finish(false,"Local operation failed. A write may have completed; reopen to reconcile before retrying.");return;}
            if(output_.size()>8*1024*1024){finish(false,"Local response exceeded limit.");return;}
            QJsonParseError error;
            auto doc=QJsonDocument::fromJson(output_,&error);
            if(error.error!=QJsonParseError::NoError || doc.isNull()){finish(false,"Invalid local response.");return;}
            auto result=doc.toVariant();
            finish(true,{},result);
        });
    }
    bool busy() const {return busy_;}
    // Explicit UI action only. Never inspect clipboard on startup or change.
    Q_INVOKABLE QVariantMap appendClipboardText(const QString &current) {
        auto *clipboard=QGuiApplication::clipboard();
        const auto *mime=clipboard?clipboard->mimeData(QClipboard::Clipboard):nullptr;
        if(!mime || !mime->hasText())return {{"ok",false},{"message","Clipboard has no plain text."}};
        constexpr qsizetype limit=1'048'576;
        const QString text=mime->text();
        if(text.isEmpty())return {{"ok",false},{"message","Clipboard has no plain text."}};
        if(text.size()>limit || current.size()>limit || text.contains(QChar(0)) || current.contains(QChar(0)))
            return {{"ok",false},{"message","Clipboard text exceeds local limits or contains invalid characters."}};
        const QString combined=current+(current.isEmpty()||current.endsWith('\n')?QString():QStringLiteral("\n"))+text;
        if(combined.toUtf8().size()>limit)return {{"ok",false},{"message","Combined text exceeds the 1 MiB note limit."}};
        return {{"ok",true},{"text",combined}};
    }

    Q_INVOKABLE bool request(const QVariantMap &request) {
        if(busy_ || child_.state()!=QProcess::NotRunning) return false;
        const auto action=request.value("action").toString();
        const QStringList allowed={"list","search","show","create","edit","state","draft_load","draft_checkpoint","draft_discard","draft_commit","filter","labels","set_labels","page","collections","collection_create","collection_update","collection_remove","label_tree","label_preview","label_apply"};
        if(!allowed.contains(action))return false;
        const auto binary=QCoreApplication::applicationDirPath()+"/noteflow";
        QFileInfo info(binary);
        if(!info.isFile() || info.isSymLink() || !info.isExecutable())return false;
        input_=QJsonDocument(QJsonObject::fromVariantMap(request)).toJson(QJsonDocument::Compact);
        if(input_.size()>7'000'000){input_.clear();return false;}
        action_=action; output_.clear();reason_.clear();busy_=true;emit busyChanged();
        child_.setProgram(binary);child_.setArguments({"ui-request"});
        timeout_.start(12000);child_.start();return true;
    }
signals:
    void busyChanged();
    void completed(QString action, bool ok, QVariant result, QString message);
private:
    void finish(bool ok,QString message,QVariant result={}){
        if(!busy_)return;
        timeout_.stop();auto action=action_;busy_=false;output_.clear();input_.clear();reason_.clear();
        emit busyChanged();emit completed(action,ok,result,message);
    }
    QProcess child_;
    QTimer timeout_;
    QByteArray input_,output_;
    QString action_,reason_;
    bool busy_=false;
};

// Test-only peer process driver. Exposed only to isolated offscreen scenarios.
class ActivationHarness final : public QObject {
    Q_OBJECT
public:
    explicit ActivationHarness(bool enabled,QObject *parent=nullptr):QObject(parent),enabled_(enabled){
        connect(&peer_,qOverload<int,QProcess::ExitStatus>(&QProcess::finished),this,[this](int code,QProcess::ExitStatus status){
            const auto log=peer_.readAllStandardError()+peer_.readAllStandardOutput();
            emit completed(status==QProcess::NormalExit?code:99,QString::fromUtf8(log.left(256)));
        });
        connect(&peer_,&QProcess::errorOccurred,this,[this](QProcess::ProcessError e){
            if(e==QProcess::FailedToStart)emit completed(99,{});
        });
    }
    Q_INVOKABLE bool launch(const QString &mode){
        if(!enabled_||peer_.state()!=QProcess::NotRunning)return false;
        QStringList args;
        if(mode=="text")args<<"--capture";
        else if(mode=="checklist")args<<"--capture-checklist";
        else if(mode!="workspace")return false;
        peer_.start(QCoreApplication::applicationFilePath(),args);
        return true;
    }
signals:
    void completed(int code,QString message);
private:
    QProcess peer_;
    bool enabled_;
};

// Test-only direct request helper. Private temporary fixtures only.
static QJsonDocument fixtureRequest(const QJsonObject &request) {
    QProcess child;
    child.setProgram(QCoreApplication::applicationDirPath()+"/noteflow");
    child.setArguments({"ui-request"});
    child.start();
    if(!child.waitForStarted(3000))return {};
    child.write(QJsonDocument(request).toJson(QJsonDocument::Compact));
    child.closeWriteChannel();
    if(!child.waitForFinished(12000)||child.exitStatus()!=QProcess::NormalExit||child.exitCode()!=0)return {};
    return QJsonDocument::fromJson(child.readAllStandardOutput());
}

int main(int argc,char **argv){
    QGuiApplication app(argc,argv);
    app.setApplicationName("Noteflow");
    app.setOrganizationName("GoreeCloud");
    QQuickStyle::setStyle("Basic");
    const auto args=app.arguments();
    const bool test=args.contains("--self-test");
    const bool activationTest=args.contains("--self-test-activation");
    QString captureTest;
    const QStringList captureTests={"text","checklist","recovery","keep","discard","empty","oversize","nul"};
    for(const auto &kind:captureTests)if(args.contains("--self-test-capture-"+kind)) {
        if(!captureTest.isEmpty())return 2;
        captureTest=kind;
    }
    for(const auto &arg:args)if(arg.startsWith("--self-test-capture-")&&!captureTests.contains(arg.mid(20)))return 2;
    const bool capture=args.contains("--capture")||args.contains("--capture-checklist")||!captureTest.isEmpty();
    const bool checklist=args.contains("--capture-checklist")||captureTest=="checklist";
    if((test&&capture)||(args.contains("--capture")&&args.contains("--capture-checklist")))return 2;
    if((!captureTest.isEmpty()||activationTest)&&app.platformName()!="offscreen")return 2;
    if(activationTest&&(test||!captureTest.isEmpty()))return 2;
    std::unique_ptr<QTemporaryDir> fixture;
    if(test||!captureTest.isEmpty()||activationTest){
        fixture=std::make_unique<QTemporaryDir>();
        if(!fixture->isValid())return 2;
        qputenv("XDG_DATA_HOME",fixture->path().toUtf8());
        if(activationTest){
            const auto runtime=fixture->path()+"/r";
            if(::mkdir(QFile::encodeName(runtime).constData(),0700)!=0)return 2;
            qputenv("XDG_RUNTIME_DIR",runtime.toUtf8());
        }
    }
    if(captureTest=="recovery"||captureTest=="discard"){
        QJsonObject content{{"title","Recovered capture"},{"body","Unpublished capture text"},{"kind","text"},{"items",QJsonArray{}},{"color","iris"},{"labels",QJsonArray{"Ideas/Capture"}}};
        auto result=fixtureRequest({{"action","draft_checkpoint"},{"generation",0},{"draft",QJsonObject{{"target",QJsonValue::Null},{"content",content}}}});
        if(!result.isObject()||result.object().value("generation").toInt()!=1)return 2;
    }
    if(captureTest=="text")QGuiApplication::clipboard()->setText("Clipboard <literal>\nsecond line");
    if(captureTest=="empty")QGuiApplication::clipboard()->clear();
    if(captureTest=="oversize")QGuiApplication::clipboard()->setText(QString(524288,QChar(0x00e9)));
    if(captureTest=="nul")QGuiApplication::clipboard()->setText(QStringLiteral("Invalid")+QChar(0)+QStringLiteral("text"));
    Activation activation;
    if(!test&&captureTest.isEmpty()){
        int secondaryExit=4;
        const auto role=activation.start(capture?(checklist?"C":"T"):"W",secondaryExit);
        if(role==Activation::Role::Secondary)return secondaryExit;
        if(role!=Activation::Role::Primary){
            qWarning("Noteflow: secure local activation unavailable. Check XDG_RUNTIME_DIR and retry.");
            return 4;
        }
    }
    LocalBridge bridge;
    ActivationHarness activationHarness(activationTest);
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("localBridge",&bridge);
    engine.rootContext()->setContextProperty("selfTest",test);
    engine.rootContext()->setContextProperty("captureMode",capture);
    engine.rootContext()->setContextProperty("captureKind",checklist?QStringLiteral("checklist"):QStringLiteral("text"));
    engine.rootContext()->setContextProperty("captureTest",captureTest);
    engine.rootContext()->setContextProperty("activationTest",activationTest);
    engine.rootContext()->setContextProperty("activationHarness",&activationHarness);
    engine.load(QUrl("qrc:/Main.qml"));
    if(engine.rootObjects().isEmpty())return 2;
    const QPointer<QObject> root(engine.rootObjects().constFirst());
    activation.handler=[root,&app](const QByteArray &intent){
        if(!root)return QByteArray("BUSY\n");
        if(auto *window=qobject_cast<QWindow*>(root.data())){
            if(window->visibility()==QWindow::Minimized)window->showNormal();
            else window->show();
            if(app.platformName()!="offscreen"){window->raise();window->requestActivate();}
        }
        QVariant result;
        if(!QMetaObject::invokeMethod(root.data(),"activateFromPeer",Q_RETURN_ARG(QVariant,result),Q_ARG(QVariant,QString::fromLatin1(intent))))return QByteArray("ERR\n");
        const auto reply=result.toString().toLatin1();
        return reply=="OK"||reply=="EXISTING"||reply=="BUSY"?reply+"\n":QByteArray("ERR\n");
    };
    if(test||!captureTest.isEmpty()||activationTest)QTimer::singleShot(25000,&app,[&app]{app.exit(3);});
    const int result=app.exec();
    if(result!=0||(!activationTest&&captureTest.isEmpty()))return result;
    const auto draft=fixtureRequest({{"action","draft_load"}});
    const auto notes=fixtureRequest({{"action","list"},{"view","active"}});
    if(!draft.isObject()||!notes.isArray())return 51;
    const auto records=notes.array();
    const auto saved=draft.object().value("draft");
    if(activationTest){
        if(records.size()!=1||!saved.isNull()||records.at(0).toObject().value("body").toString()!="Activation retained this draft")return 70;
        qInfo("Noteflow activation self-test passed: %s",capture?"capture promotion":"workspace routing");
        return 0;
    }
    if(captureTest=="keep"){
        if(!records.isEmpty()||!saved.isObject()||saved.toObject().value("content").toObject().value("body").toString()!="Keep this unpublished")return 52;
    }else if(captureTest=="discard"){
        if(!records.isEmpty()||!saved.isNull())return 53;
    }else{
        if(records.size()!=1||!saved.isNull())return 54;
        const auto note=records.at(0).toObject();
        if(captureTest=="text"&&(note.value("body").toString()!="Captured thought\nClipboard <literal>\nsecond line"||note.value("title").toString()!="Synthetic capture"))return 55;
        if((captureTest=="empty"||captureTest=="oversize"||captureTest=="nul")&&note.value("body").toString()!="Unchanged body")return 62;
        if(captureTest=="checklist"&&(note.value("kind").toString()!="checklist"||note.value("item_count").toInt()!=2||note.value("checked_count").toInt()!=1))return 56;
        if(captureTest=="recovery"&&(note.value("body").toString()!="Unpublished capture text"||note.value("color").toString()!="iris"||note.value("labels").toArray()!=QJsonArray{"Ideas/Capture"}))return 57;
    }
    qInfo("Noteflow FlowCapture self-test passed: %s",qPrintable(captureTest));
    return 0;
}
#include "main.moc"
