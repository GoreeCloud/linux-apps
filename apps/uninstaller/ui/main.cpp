// SPDX-License-Identifier: MIT
#include <QCoreApplication>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QProcess>
#include <QProcessEnvironment>
#include <QTimer>
#include <QFile>
#include <QFileInfo>
#include <QDir>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonArray>
#include <QRegularExpression>
#include <QVariantMap>
#include <QVariantList>
#include <QDebug>
#include <unistd.h>
#include <array>

// Linux /proc/self/exe identifies the running image, not the invocation alias.
static QString runningImageDirectory() {
    std::array<char,4096> path{};
    const auto n=::readlink("/proc/self/exe",path.data(),path.size());
    if(n<=0 || static_cast<size_t>(n)>=path.size()) return {};
    const auto image=QFile::decodeName(QByteArray(path.data(),n));
    const QFileInfo info(image);
    if(!info.isAbsolute() || !info.isFile() || info.isSymLink() || info.fileName()!="goreecloud-uninstaller") return {};
    return info.absolutePath();
}

class Backend final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    Q_PROPERTY(QString error READ error NOTIFY changed)
    Q_PROPERTY(QVariantList rows READ rows NOTIFY changed)
    Q_PROPERTY(QVariantList sources READ sources NOTIFY changed)
    Q_PROPERTY(QVariantMap preview READ preview NOTIFY changed)
    Q_PROPERTY(QVariantMap evidence READ evidence NOTIFY changed)
    Q_PROPERTY(QVariantMap dependencies READ dependencies NOTIFY changed)
    Q_PROPERTY(QVariantMap launchers READ launchers NOTIFY changed)
    Q_PROPERTY(QVariantMap services READ services NOTIFY changed)
public:
    Backend() {
        timer.setSingleShot(true);
        connect(&timer, &QTimer::timeout, this, [this] { failureReason="The local inspection timed out. Retry when the system is less busy."; failed=true; child.kill(); });
        connect(&child, &QProcess::readyReadStandardOutput, this, &Backend::drain);
        connect(&child, &QProcess::readyReadStandardError, this, [this]{ child.readAllStandardError(); });
        connect(&child, &QProcess::errorOccurred, this, [this](QProcess::ProcessError e) {
            if(e==QProcess::FailedToStart) { failureReason="The installed inspection engine could not start."; fail(); }
        });
        connect(&child, qOverload<int,QProcess::ExitStatus>(&QProcess::finished), this,
                [this](int code, QProcess::ExitStatus status) {
            timer.stop(); drain();
            if(failed || code!=0 || status!=QProcess::NormalExit) { if(failureReason.isEmpty()) failureReason="The local inspection engine refused the request or exited unexpectedly."; fail(); return; }
            QJsonParseError parse;
            const auto doc=QJsonDocument::fromJson(buffer,&parse);
            const auto o=doc.object();
            if(parse.error!=QJsonParseError::NoError || !doc.isObject()
                || o.value("schema_version").toInt()!=1 || o.value("kind").toString()!=expected) {
                fail(); return;
            }
            if(expected=="application_catalog") {
                if(!o.value("rows").isArray() || !o.value("sources").isArray() || o.value("complete_for_all_sources")!=QJsonValue(false) || o.value("execution_allowed")!=QJsonValue(false)) { fail(); return; }
                observations=o.value("sources").toArray().toVariantList();
                inventory=o.value("rows").toArray().toVariantList();
            } else if(expected=="system_service_evidence") {
                if(o.value("execution_allowed")!=QJsonValue(false) || o.value("control_allowed")!=QJsonValue(false) || o.value("complete_for_all_units")!=QJsonValue(false) || o.value("scope").toString()!="system" || !o.value("rows").isArray() || o.value("row_count").toInt(-1)!=o.value("rows").toArray().size()) { fail(); return; }
                for(const auto &key:QStringList{"unit_files_state","runtime_state","ownership_state"}) if(!QStringList{"observed","unavailable"}.contains(o.value(key).toString())) { fail(); return; }
                for(const auto &row:o.value("rows").toArray()) {
                    auto r=row.toObject();
                    if(!r.value("unit").isString() || r.value("control_allowed")!=QJsonValue(false) || r.value("effective_owner_verified")!=QJsonValue(false) || (!r.value("package_candidates").isNull() && !r.value("package_candidates").isArray())) { fail(); return; }
                }
                serviceEvidence=o.toVariantMap();
            } else if(expected=="system_launcher_evidence") {
                if(o.value("execution_allowed")!=QJsonValue(false) || o.value("launch_allowed")!=QJsonValue(false) || o.value("complete_for_all_launchers")!=QJsonValue(false) || o.value("user_directories_scanned")!=QJsonValue(false) || !o.value("rows").isArray() || o.value("row_count").toInt(-1)!=o.value("rows").toArray().size()) { fail(); return; }
                const auto ownership=o.value("ownership_state").toString();
                const int attempts=o.value("ownership_attempts").toInt(-1);
                if(!QStringList{"observed","timed_out","unavailable"}.contains(ownership) || attempts<1 || attempts>2 || (ownership=="timed_out" && attempts!=2)) { fail(); return; }
                int matched=0;
                for(const auto &row:o.value("rows").toArray()) {
                    auto r=row.toObject();
                    if(r.value("launch_allowed")!=QJsonValue(false) || !r.value("desktop_id").isString() || !r.value("name").isString() || !r.value("categories").isArray()) { fail(); return; }
                    if(r.value("ownership_record_matched")==QJsonValue(true)) {
                        static const QRegularExpression identity(QStringLiteral("\\A[a-z0-9][a-z0-9+.-]{1,254}:[a-z0-9][a-z0-9-]{0,63}\\z"));
                        if(ownership!="observed" || !r.value("package_id").isString() || !identity.match(r.value("package_id").toString()).hasMatch()) { fail(); return; }
                        ++matched;
                    } else if(r.value("ownership_record_matched")!=QJsonValue(false) || !r.value("package_id").isNull()) { fail(); return; }
                }
                if(o.value("matched_count").toInt(-1)!=matched) { fail(); return; }
                launcherEvidence=o.toVariantMap();
            } else if(expected=="package_dependency_evidence") {
                if(o.value("target").toObject().value("id").toString()!=target || o.value("execution_allowed")!=QJsonValue(false) || o.value("solver_verified")!=QJsonValue(false) || o.value("architecture_and_version_resolution")!=QJsonValue(false) || o.value("orphan_detection_supported")!=QJsonValue(false) || !o.value("direct").isArray() || !o.value("reverse").isArray() || o.value("direct_count").toInt(-1)!=o.value("direct").toArray().size() || o.value("reverse_count").toInt(-1)!=o.value("reverse").toArray().size()) { fail(); return; }
                for(const auto &key:QStringList{"direct","reverse"}) for(const auto &row:o.value(key).toArray()) {
                    auto r=row.toObject();
                    if(r.value("satisfaction_verified")!=QJsonValue(false) || !r.value("owner").isString() || !r.value("expression").isString() || !r.value("alternatives").isArray()) { fail(); return; }
                }
                dependencyEvidence=o.toVariantMap();
            } else if(expected=="package_file_evidence") {
                if(o.value("target").toObject().value("id").toString()!=target || o.value("execution_allowed")!=QJsonValue(false) || o.value("residual_scan_performed")!=QJsonValue(false) || o.value("personal_data_scanned")!=QJsonValue(false) || !o.value("rows").isArray() || !o.value("categories").isObject() || o.value("path_count").toInt(-1)!=o.value("rows").toArray().size()) { fail(); return; }
                for(const auto &row:o.value("rows").toArray()) {
                    auto r=row.toObject();
                    if(r.value("cleanup_allowed")!=QJsonValue(false) || r.value("exclusive_ownership_verified")!=QJsonValue(false) || !r.value("path").isString()) { fail(); return; }
                    if(o.value("system_metadata_requested")==QJsonValue(true)) {
                        auto m=r.value("filesystem_observation").toObject();
                        if(m.value("cleanup_allowed")!=QJsonValue(false) || !m.value("state").isString() || r.value("existence_verified")!=QJsonValue(m.value("state").toString()=="observed")) { fail(); return; }
                    } else if(o.value("system_metadata_requested")!=QJsonValue(false) || r.value("existence_verified")!=QJsonValue(false) || !r.value("filesystem_observation").isNull()) { fail(); return; }
                }
                fileEvidence=o.toVariantMap();
            } else {
                if(o.value("target").toObject().value("id").toString()!=target
                   || o.value("execution_allowed")!=QJsonValue(false)
                   || o.value("lock_bound")!=QJsonValue(false)
                   || o.value("solver_verified")!=QJsonValue(false)
                   || o.value("solver_observed")!=QJsonValue(true)
                   || o.value("preserve_personal_data")!=QJsonValue(true)
                   || o.value("preserve_configuration")!=QJsonValue(true)
                   || !o.value("affected").isArray()
                   || (o.value("state").toString()!="review_only" && o.value("state").toString()!="blocked")) {
                    fail(); return;
                }
                result=o.toVariantMap();
            }
            active=false; message.clear(); emit changed();
        });
    }
    ~Backend() override {
        if(child.state()!=QProcess::NotRunning){ child.kill(); child.waitForFinished(1000); }
    }
    bool busy() const { return active; }
    QString error() const { return message; }
    QVariantList rows() const { return inventory; }
    QVariantList sources() const { return observations; }
    QVariantMap preview() const { return result; }
    QVariantMap evidence() const { return fileEvidence; }
    QVariantMap dependencies() const { return dependencyEvidence; }
    QVariantMap launchers() const { return launcherEvidence; }
    QVariantMap services() const { return serviceEvidence; }
    Q_INVOKABLE void inspectServices() {
        if(active) return;
        serviceEvidence.clear();
        launch("system_service_evidence", {"services","list","--format","json"});
    }
    Q_INVOKABLE void inspectLaunchers() {
        if(active) return;
        launcherEvidence.clear();
        launch("system_launcher_evidence", {"apps","launchers","--format","json"});
    }
    Q_INVOKABLE void refresh() {
        if(active) return;
        inventory.clear(); observations.clear(); result.clear(); fileEvidence.clear(); dependencyEvidence.clear(); launcherEvidence.clear(); serviceEvidence.clear(); target.clear();
        launch("application_catalog", {"apps","catalog","--format","json"});
    }
    Q_INVOKABLE void clearPreview() {
        if(active) return;
        result.clear(); fileEvidence.clear(); dependencyEvidence.clear(); message.clear(); emit changed();
    }
    Q_INVOKABLE void inspectDependencies(const QString &id) {
        if(active) return;
        dependencyEvidence.clear();
        static const QRegularExpression identity(QStringLiteral("\\A[a-z0-9][a-z0-9+.-]{1,254}:[a-z0-9][a-z0-9-]{0,63}\\z"));
        bool allowed=false;
        if(identity.match(id).hasMatch()) for(const auto &row:inventory) {
            auto p=row.toMap();
            if(p.value("id").toString()==id && p.value("source").toString()=="dpkg") { allowed=true; break; }
        }
        if(!allowed) { message="Dependency inspection is available only for known dpkg packages."; emit changed(); return; }
        target=id;
        launch("package_dependency_evidence", {"dependencies",id,"--format","json"});
    }
    Q_INVOKABLE void scan(const QString &id, bool observeSystem=false) {
        if(active) return;
        fileEvidence.clear();
        static const QRegularExpression identity(QStringLiteral("\\A[a-z0-9][a-z0-9+.-]{1,254}:[a-z0-9][a-z0-9-]{0,63}\\z"));
        bool allowed=false;
        if(identity.match(id).hasMatch()) for(const auto &row:inventory) {
            auto p=row.toMap();
            if(p.value("id").toString()==id && p.value("source").toString()=="dpkg") { allowed=true; break; }
        }
        if(!allowed) { message="Package manifest inspection is available only for known dpkg packages."; emit changed(); return; }
        target=id;
        QStringList args{"scan",id};
        if(observeSystem) args << "--observe-system";
        args << "--format" << "json";
        launch("package_file_evidence", args);
    }
    Q_INVOKABLE void simulate(const QString &id) {
        if(active) return;
        result.clear();
        static const QRegularExpression identity(
            QStringLiteral("\\A[a-z0-9][a-z0-9+.-]{1,254}:[a-z0-9][a-z0-9-]{0,63}\\z"));
        bool allowed=false;
        if(identity.match(id).hasMatch()) {
            for(const auto &row: inventory) {
                const auto p=row.toMap();
                if(p.value("id").toString()==id && p.value("source").toString()=="dpkg" && p.value("protected_or_uncertain").isValid()
                    && !p.value("protected_or_uncertain").toBool()) { allowed=true; break; }
            }
        }
        if(!allowed) { message="Protected, uncertain or unknown package. Preview refused."; emit changed(); return; }
        target=id;
        launch("apt_removal_preview", {"remove",id,"--dry-run","--simulate-apt"});
    }
signals:
    void changed();
private:
    void drain() {
        const auto bytes=child.readAllStandardOutput();
        if(bytes.size()>limit-buffer.size()) { failureReason="The inspection output exceeded the safety limit."; failed=true; child.kill(); }
        else buffer+=bytes;
    }
    void fail() {
        timer.stop(); result.clear(); fileEvidence.clear(); dependencyEvidence.clear();
        if(expected=="application_catalog") { inventory.clear(); observations.clear(); launcherEvidence.clear(); }
        if(expected=="system_launcher_evidence") launcherEvidence.clear();
        if(expected=="system_service_evidence") serviceEvidence.clear();
        active=false; message=failureReason.isEmpty() ? "The inspection response did not meet the safety contract. Refresh and review again." : failureReason;
        emit changed();
    }
    void launch(const QString &kind,const QStringList &args) {
        expected=kind;
        failureReason.clear();
        const auto directory=runningImageDirectory();
        const auto executable=directory+"/gc-uninstaller";
        const QFileInfo info(executable);
        if(::geteuid()==0 || directory.isEmpty() || !info.isFile() || !info.isExecutable() || info.isSymLink()) {
            failureReason="The matching local inspection engine is missing or unsafe. Repair the development installation.";
            fail(); return;
        }
        failed=false; active=true; message.clear(); buffer.clear(); emit changed();
        QProcessEnvironment env;
        env.insert("PATH","/usr/bin:/bin"); env.insert("LC_ALL","C"); env.insert("HOME",QDir::homePath());
        child.setProcessEnvironment(env);
        child.setProgram(executable); child.setArguments(args);
        child.setWorkingDirectory(directory);
        timer.start(kind=="application_catalog"?30000:28000);
        child.start(QIODevice::ReadOnly);
    }
    static constexpr qsizetype limit=8*1024*1024;
    QProcess child;
    QTimer timer;
    QByteArray buffer;
    QVariantList inventory,observations;
    QVariantMap result,fileEvidence,dependencyEvidence,launcherEvidence,serviceEvidence;
    QString expected,target,message,failureReason;
    bool active=false,failed=false;
};

int main(int argc,char **argv) {
    if(::geteuid()==0) return 2;
    QGuiApplication app(argc,argv);
    QQuickStyle::setStyle("Basic");
    QFile tokens(":/tokens.json");
    if(!tokens.open(QIODevice::ReadOnly)) return 1;
    const auto design=QJsonDocument::fromJson(tokens.readAll()).object();
    if(design.isEmpty()) return 1;
    Backend backend;
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty("backend",&backend);
    engine.rootContext()->setContextProperty("designTokens",design.toVariantMap());
    engine.load(QUrl("qrc:/Main.qml"));
    if(engine.rootObjects().isEmpty()) return 1;
    // Diagnostic assertion mode only: normal subprocess and response checks are
    // unchanged. The test harness supplies a fixture companion in a private copy.
    if(app.arguments().contains("--self-test-launcher-fixture")) {
        const auto args=app.arguments();
        const int index=args.indexOf("--self-test-launcher-fixture");
        const auto scenario=args.value(index+1);
        if(!QStringList{"observed","timed_out","unavailable","stale","contradictory"}.contains(scenario)) return 2;
        auto *root=engine.rootObjects().first();
        int phase=0;
        QTimer poll;
        QObject::connect(&poll,&QTimer::timeout,&app,[&]{
            if(backend.busy()) return;
            if(phase==0) {
                if(!backend.error().isEmpty() || backend.rows().size()!=1) { qWarning("Fixture inventory failed"); app.exit(1); return; }
                phase=1;
                if(!QMetaObject::invokeMethod(root,"openApplications")) { app.exit(1); return; }
                return;
            }
            if(!root->property("applicationDialogVisible").toBool()) { app.exit(1); return; }
            const auto evidence=backend.launchers();
            if(scenario=="contradictory") {
                if(backend.error().isEmpty() || !evidence.isEmpty() || root->property("launcherCount").toInt()!=0) { qWarning("Contradictory ownership was not refused"); app.exit(1); return; }
            } else {
                const bool degraded=scenario=="timed_out" || scenario=="unavailable";
                const bool navigable=scenario=="observed";
                const auto expected=scenario=="stale" ? QString("observed") : scenario;
                if(!backend.error().isEmpty() || evidence.value("ownership_state").toString()!=expected
                   || root->property("launcherCount").toInt()!=1 || root->property("filteredLauncherCount").toInt()!=1
                   || root->property("launcherWarningVisible").toBool()!=degraded
                   || root->property("navigableLauncherCount").toInt()!=(navigable?1:0)) {
                    qWarning("Fixture launcher state failed: %s",qPrintable(scenario)); app.exit(1); return;
                }
                QVariant enabled;
                if(!QMetaObject::invokeMethod(root,"firstLauncherEnabled",Q_RETURN_ARG(QVariant,enabled))) { app.exit(1); return; }
                if(!enabled.isValid() || enabled.isNull()) return; // wait for actual delegate creation
                if(enabled.toBool()!=navigable) { qWarning("Fixture delegate navigation mismatch"); app.exit(1); return; }
            }
            qInfo("Launcher fixture passed: %s",qPrintable(scenario));
            poll.stop();
            app.exit(0);
        });
        QTimer::singleShot(10000,&app,[&]{ qWarning("Launcher fixture deadline"); app.exit(1); });
        poll.start(50);
        return app.exec();
    }
    if(app.arguments().contains("--self-test")) {
        auto *root=engine.rootObjects().first();
        int phase=0;
        QString selected;
        QTimer poll;
        QObject::connect(&poll,&QTimer::timeout,&app,[&]{
            if(backend.busy()) return;
            if(phase==0) {
                if(!backend.error().isEmpty() || backend.rows().isEmpty() || backend.sources().size()!=6) { app.exit(1); return; }
                const int total=root->property("visibleCount").toInt();
                root->setProperty("query","zz_gc_no_match_7c1a");
                if(total<1 || root->property("visibleCount").toInt()!=0) { app.exit(1); return; }
                root->setProperty("query","");
                if(root->property("visibleCount").toInt()!=total) { app.exit(1); return; }
                for(int i=1;i<=5;i++) {
                    int count=0;
                    const QString source=QStringList{"","dpkg","flatpak","snap","rpm","pacman"}.at(i);
                    for(const auto &r:backend.rows()) if(r.toMap().value("source").toString()==source) count++;
                    root->setProperty("sourceIndex",i);
                    if(root->property("visibleCount").toInt()!=count) { app.exit(1); return; }
                }
                root->setProperty("sourceIndex",0);
                for(const auto &r:backend.rows()) {
                    const auto p=r.toMap();
                    if(p.value("source").toString()!="dpkg") {
                        backend.simulate(p.value("id").toString());
                        if(backend.error().isEmpty() || backend.busy()) { app.exit(1); return; }
                        backend.clearPreview(); break;
                    }
                }
                root->setProperty("darkMode",true);
                root->setProperty("width",760);
                backend.simulate("apt:amd64");
                if(backend.error().isEmpty() || backend.busy()) { app.exit(1); return; }
                backend.clearPreview();
                for(const auto &r:backend.rows()) {
                    auto p=r.toMap();
                    if(p.value("source").toString()=="dpkg" && QStringList{"jq","tree","zip","unzip"}.contains(p.value("name").toString())
                       && !p.value("protected_or_uncertain").toBool()) {
                        selected=p.value("id").toString(); break;
                    }
                }
                if(selected.isEmpty()) { app.exit(1); return; }
                root->setProperty("selectedId",selected);
                phase=1; backend.scan(selected,true);
            } else if(phase==1) {
                const auto r=backend.evidence();
                if(!backend.error().isEmpty() || r.isEmpty() || r.value("execution_allowed").toBool() || r.value("personal_data_scanned").toBool() || r.value("target").toMap().value("id").toString()!=selected || r.value("rows").toList().isEmpty()) { app.exit(1); return; }
                if(!r.value("system_metadata_requested").toBool() || root->property("fileEvidenceCount").toInt()!=r.value("rows").toList().size()) { app.exit(1); return; }
                phase=2; backend.inspectDependencies(selected);
            } else if(phase==2) {
                const auto r=backend.dependencies();
                if(!backend.error().isEmpty() || r.isEmpty() || r.value("execution_allowed").toBool() || r.value("solver_verified").toBool() || r.value("target").toMap().value("id").toString()!=selected || r.value("direct").toList().isEmpty()) { app.exit(1); return; }
                if(root->property("directDependencyCount").toInt()!=r.value("direct").toList().size() || root->property("reverseDependencyCount").toInt()!=r.value("reverse").toList().size()) { app.exit(1); return; }
                phase=3; backend.simulate(selected);
            } else if(phase==3) {
                const auto r=backend.preview();
                if(!backend.error().isEmpty() || r.isEmpty() || r.value("execution_allowed").toBool()
                   || r.value("target").toMap().value("id").toString()!=selected
                   || r.value("affected").toList().isEmpty()) { app.exit(1); return; }
                phase=4;
                if(!QMetaObject::invokeMethod(root,"openApplications")) { qWarning("Application dialog invocation failed"); app.exit(1); return; }
            } else if(phase==4) {
                const auto apps=backend.launchers();
                const bool expectRefusal=app.arguments().contains("--expect-launcher-refusal");
                if(expectRefusal) {
                    if(backend.error().isEmpty() || !apps.isEmpty() || root->property("launcherCount").toInt()!=0) { qWarning("Expected unsafe launcher refusal"); app.exit(1); return; }
                    qInfo("Unsafe launcher environment refusal passed");
                } else if(!backend.error().isEmpty() || apps.isEmpty() || apps.value("execution_allowed").toBool() || apps.value("row_count").toInt()!=root->property("launcherCount").toInt() || apps.value("matched_count").toInt()<1 || apps.value("ownership_state").toString()!="observed") { qWarning("Launcher evidence qualification failed: %s; rows=%d matched=%d ui=%d ownership=%s attempts=%d",qPrintable(backend.error()),apps.value("row_count").toInt(),apps.value("matched_count").toInt(),root->property("launcherCount").toInt(),qPrintable(apps.value("ownership_state").toString()),apps.value("ownership_attempts").toInt()); app.exit(1); return; }
                if(!root->property("applicationDialogVisible").toBool()) { qWarning("Application dialog not visible"); app.exit(1); return; }
                if(!expectRefusal) {
                    const int visible=root->property("filteredLauncherCount").toInt();
                    root->setProperty("launcherQuery","zz_gc_no_match_7c1a");
                    if(root->property("filteredLauncherCount").toInt()!=0) { app.exit(1); return; }
                    root->setProperty("launcherQuery","");
                    if(root->property("filteredLauncherCount").toInt()!=visible) { app.exit(1); return; }
                    qInfo("Application dialog: %d records, %d default candidates",apps.value("row_count").toInt(),visible);
                }
                QMetaObject::invokeMethod(root,"closeApplications");
                phase=5;
                if(!QMetaObject::invokeMethod(root,"openServices")) { qWarning("Service dialog invocation failed"); app.exit(1); return; }
            } else {
                const auto services=backend.services();
                if(!backend.error().isEmpty() || services.isEmpty() || services.value("control_allowed").toBool() || services.value("row_count").toInt()!=root->property("serviceCount").toInt()) { qWarning("Service evidence qualification failed"); app.exit(1); return; }
                if(services.value("unit_files_state").toString()=="observed" && services.value("row_count").toInt()>0) {
                    root->setProperty("serviceQuery","zz_gc_no_match_7c1a");
                    if(root->property("filteredServiceCount").toInt()!=0) { app.exit(1); return; }
                    root->setProperty("serviceQuery","");
                }
                if(!root->property("serviceDialogVisible").toBool()) { qWarning("Service dialog not visible"); app.exit(1); return; }
                qInfo("Service dialog: %d records",services.value("row_count").toInt());
                qInfo("Inventory: %lld entries",static_cast<long long>(backend.rows().size()));
                QMetaObject::invokeMethod(root,"closeServices");
                poll.stop();
                qInfo("Desktop self-test passed: catalog, search, source filters, compact dark layout, filesystem metadata, dependency evidence, launcher qualification, service evidence, protected refusal and APT preview");
                app.exit(0);
            }
        });
        QTimer::singleShot(85000,&app,[&]{ qWarning("Desktop self-test deadline, phase %d",phase); app.exit(1); });
        poll.start(100);
        return app.exec();
    }
    return app.exec();
}
#include "main.moc"
