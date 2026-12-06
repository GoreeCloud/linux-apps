#include <QGuiApplication>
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

int main(int argc,char **argv){
    QGuiApplication app(argc,argv);
    app.setApplicationName("Noteflow");
    app.setOrganizationName("GoreeCloud");
    QQuickStyle::setStyle("Basic");
    const bool test=app.arguments().contains("--self-test");
    std::unique_ptr<QTemporaryDir> fixture;
    if(test){
        fixture=std::make_unique<QTemporaryDir>();
        if(!fixture->isValid())return 2;
        qputenv("XDG_DATA_HOME",fixture->path().toUtf8());
    }
    LocalBridge bridge;
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("localBridge",&bridge);
    engine.rootContext()->setContextProperty("selfTest",test);
    engine.load(QUrl("qrc:/Main.qml"));
    if(engine.rootObjects().isEmpty())return 2;
    if(test) QTimer::singleShot(25000,&app,[&app]{app.exit(3);});
    return app.exec();
}
#include "main.moc"
