#include <QCoreApplication>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QProcess>
#include <QTimer>
#include <QJsonDocument>
#include <QJsonObject>
#include <QFileInfo>
#include <QVariantMap>
#include <QDir>
#include <QQuickStyle>
#include <unistd.h>

class Bridge final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    Q_PROPERTY(QString error READ error NOTIFY changed)
    Q_PROPERTY(QVariantMap data READ data NOTIFY changed)
    Q_PROPERTY(QString page READ page NOTIFY changed)
public:
    explicit Bridge(QObject *parent=nullptr):QObject(parent) {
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
               object.value("schema_version").toInt()!=1 ||
               (current=="Overview" ? object.value("scope").toString()!="linux_procfs" :
                kind!=expectedKind)) { finishError(); return; }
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
        else if(requested=="Memory"){args={"memory","pressure"}; expectedKind="memory_detail";}
        else if(requested=="Storage"){args={"storage","list"}; expectedKind="block_devices";}
        else return;
        if(current!=requested) values.clear();
        current=requested;
        args.append("--json");
        const QString executable=QCoreApplication::applicationDirPath()+"/gc-system";
        const QFileInfo info(executable);
        if(!info.isFile() || !info.isExecutable() || info.isSymLink() || ::geteuid()==0){
            finishError();return;
        }
        buffer.clear(); failed=false; active=true; message.clear();
        emit busyChanged(); emit changed();
        child.setProgram(executable); child.setArguments(args);
        child.setWorkingDirectory(QCoreApplication::applicationDirPath());
        child.start(QIODevice::ReadOnly); timeout.start(5000);
    }
signals:
    void busyChanged();
    void changed();
private:
    static constexpr qsizetype maxOutput=4*1024*1024;
    QProcess child;
    QTimer timeout;
    QByteArray buffer;
    bool active=false, failed=false;
    QString current, expectedKind, message;
    QVariantMap values;
    void finishError(){ values.clear(); message="Observation unavailable. Check the local CLI and permissions."; active=false; emit busyChanged(); emit changed(); }
};
int main(int argc,char **argv) {
    QGuiApplication app(argc,argv);
    if(::geteuid()==0) return 2;
    QQuickStyle::setStyle("Basic");
    Bridge bridge;
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("telemetry",&bridge);
    engine.load(QUrl("qrc:/Main.qml"));
    if(engine.rootObjects().isEmpty()) return 1;
    return app.exec();
}
#include "main.moc"
