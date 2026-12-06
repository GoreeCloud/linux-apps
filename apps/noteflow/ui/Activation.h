#pragma once
#include <QObject>
#include <QVariant>
#include <QDebug>
#include <QLocalServer>
#include <QLocalSocket>
#include <QTimer>
#include <QFile>
#include <QFileInfo>
#include <QDir>
#include <QCryptographicHash>
#include <QElapsedTimer>
#include <QThread>
#include <functional>
#include <sys/stat.h>
#include <sys/file.h>
#include <fcntl.h>
#include <unistd.h>
#include <cerrno>

// Per-user, per-data-directory activation. No note data crosses the socket.
class Activation final : public QObject {
public:
    enum class Role { Primary, Secondary, Failed };
    ~Activation() override {
        server_.close();
        if (lockFd_ >= 0) ::close(lockFd_);
    }
    static QString storageIdentity() {
        QString base=qEnvironmentVariable("XDG_DATA_HOME");
        if (!QDir::isAbsolutePath(base)) {
            const auto home=qEnvironmentVariable("HOME");
            if (!QDir::isAbsolutePath(home)) return {};
            base=home+"/.local/share";
        }
        // Canonicalize the longest existing ancestor, including before the DB
        // is created. Keep final-directory checks in the Rust storage engine.
        QString path=QDir::cleanPath(base+"/noteflow"), suffix;
        while (!QFileInfo::exists(path)) {
            const QFileInfo info(path);
            suffix="/"+info.fileName()+suffix;
            const auto parent=info.absolutePath();
            if(parent==path)return {};
            path=parent;
        }
        const auto real=QFileInfo(path).canonicalFilePath();
        return real.isEmpty()?QString():QDir::cleanPath(real+suffix);
    }
    Role start(const QByteArray &intent, int &exitCode) {
        const auto runtime=qEnvironmentVariable("XDG_RUNTIME_DIR");
        const auto identity=storageIdentity();
        if (::geteuid()==0 || !QDir::isAbsolutePath(runtime) || QDir::cleanPath(runtime)!=runtime || identity.isEmpty() || !privateDir(runtime)) return Role::Failed;
        const auto dir=QDir::cleanPath(runtime)+"/noteflow";
        if (::mkdir(QFile::encodeName(dir).constData(),0700)!=0 && errno!=EEXIST) return Role::Failed;
        if (!privateDir(dir)) return Role::Failed;
        const auto key=QString::fromLatin1(QCryptographicHash::hash(identity.toUtf8(),QCryptographicHash::Sha256).toHex().left(32));
        socketPath_=dir+"/"+key+".sock";
        if(QFile::encodeName(socketPath_).size()>107)return Role::Failed;
        const auto lock=QFile::encodeName(dir+"/"+key+".lock");
        lockFd_=::open(lock.constData(),O_RDWR|O_CREAT|O_CLOEXEC|O_NOFOLLOW,0600);
        struct stat st{};
        if(lockFd_<0||::fstat(lockFd_,&st)!=0||!S_ISREG(st.st_mode)||st.st_uid!=::geteuid()||st.st_nlink!=1||(st.st_mode&0777)!=0600)return Role::Failed;
        if(::flock(lockFd_,LOCK_EX|LOCK_NB)!=0){
            if(errno!=EWOULDBLOCK&&errno!=EAGAIN)return Role::Failed;
            exitCode=forward(intent);
            return Role::Secondary;
        }
        // Only the current lock holder may unlink an abandoned owned socket.
        const auto raw=QFile::encodeName(socketPath_);
        if(::lstat(raw.constData(),&st)==0){
            if(!S_ISSOCK(st.st_mode)||st.st_uid!=::geteuid()||::unlink(raw.constData())!=0)return Role::Failed;
        }else if(errno!=ENOENT)return Role::Failed;
        server_.setSocketOptions(QLocalServer::UserAccessOption);
        server_.setMaxPendingConnections(8);
        if(!server_.listen(socketPath_))return Role::Failed;
        connect(&server_,&QLocalServer::newConnection,this,[this]{
            while(auto *peer=server_.nextPendingConnection()){
                if(peers_>=8){peer->abort();peer->deleteLater();continue;}
                ++peers_;
                peer->setReadBufferSize(16);
                connect(peer,&QObject::destroyed,this,[this]{--peers_;});
                connect(peer,&QLocalSocket::disconnected,peer,&QObject::deleteLater);
                if(peer->state()==QLocalSocket::UnconnectedState){peer->deleteLater();continue;}
                auto *timer=new QTimer(peer);
                timer->setSingleShot(true);
                connect(timer,&QTimer::timeout,peer,[peer]{peer->abort();peer->deleteLater();});
                timer->start(1500);
                const auto readFrame=[this,peer,timer]{
                    // Exactly one four-byte frame, then one fixed response.
                    if(peer->property("handled").toBool()||peer->bytesAvailable()<4)return;
                    peer->setProperty("handled",true);
                    const auto frame=peer->readAll();
                    timer->stop();
                    QByteArray result="ERR\n";
                    if(frame=="NF1W"||frame=="NF1T"||frame=="NF1C")
                        result=handler?handler(frame.right(1)):"BUSY\n";
                    peer->write(result);
                    peer->disconnectFromServer();
                };
                connect(peer,&QLocalSocket::readyRead,this,readFrame);
                if(peer->bytesAvailable())readFrame();
            }
        });
        return Role::Primary;
    }
    std::function<QByteArray(const QByteArray&)> handler;
private:
    static bool privateDir(const QString &p) {
        struct stat s{};
        return ::lstat(QFile::encodeName(p).constData(),&s)==0&&S_ISDIR(s.st_mode)&&s.st_uid==::geteuid()&&(s.st_mode&0777)==0700;
    }
    int forward(const QByteArray &intent) {
        QElapsedTimer deadline;deadline.start();
        while(deadline.elapsed()<1800){
            QLocalSocket peer;
            peer.connectToServer(socketPath_);
            if(!peer.waitForConnected(150)){
                QThread::msleep(35);
                continue;
            }
            if(peer.write("NF1"+intent)!=4)return 4;
            if(peer.bytesToWrite()&&!peer.waitForBytesWritten(500))return 4;
            QByteArray reply;
            while(reply.size()<16&&deadline.elapsed()<2300){
                if(!peer.bytesAvailable()&&!peer.waitForReadyRead(200)){
                    if(peer.state()==QLocalSocket::UnconnectedState)break;
                    continue;
                }
                reply+=peer.readAll();
                if(reply.contains('\n'))break;
            }
            if(reply=="OK\n")return 0;
            if(reply=="EXISTING\n"){qInfo("Noteflow: existing editor retained.");return 0;}
            if(reply=="BUSY\n"){qWarning("Noteflow is busy; finish the current operation and retry.");return 3;}
            return 4; // Never launch a competing editor after uncertain delivery.
        }
        return 4;
    }
    int peers_=0;
    int lockFd_=-1;
    QString socketPath_;
    QLocalServer server_;
};
