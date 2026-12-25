#include "SsoLoginFlow.h"

#include <QCryptographicHash>
#include <QHostAddress>
#include <QNetworkInterface>
#include <QSignalSpy>
#include <QTcpSocket>
#include <QTest>
#include <QUrlQuery>

using quickdesk::SsoLoginFlow;

class SsoTest : public QObject {
    Q_OBJECT

    const QUrl endpoint{"https://sso.example/realms/t/protocol/openid-connect/auth"};

    QUrl begin(SsoLoginFlow& flow) { return flow.start(endpoint, "desk", "openid offline_access"); }
    static QString item(const QUrl& url, const char* key)
    {
        return QUrlQuery(url).queryItemValue(key, QUrl::FullyDecoded);
    }
    static quint16 port(const QUrl& url) { return quint16(QUrl(item(url, "redirect_uri")).port()); }

    // Sends the bytes in the given pieces and returns the whole reply.
    static QByteArray send(quint16 port, const QList<QByteArray>& pieces)
    {
        QTcpSocket socket;
        QByteArray out;
        connect(&socket, &QTcpSocket::readyRead, &socket, [&]() { out += socket.readAll(); });
        socket.connectToHost(QHostAddress::LocalHost, port);
        if (!QTest::qWaitFor([&]() { return socket.state() == QAbstractSocket::ConnectedState; }, 3000)) return "no connection";
        for (const auto& piece : pieces) {
            socket.write(piece);
            QTest::qWait(30);
        }
        (void)QTest::qWaitFor([&]() { return socket.state() == QAbstractSocket::UnconnectedState; }, 3000);
        return out + socket.readAll();
    }
    static QByteArray get(quint16 port, const QByteArray& target)
    {
        return send(port, {"GET " + target + " HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"});
    }

private slots:
    void authorizationUrl()
    {
        SsoLoginFlow flow;
        const QUrl a = begin(flow);
        QCOMPARE(a.host(), "sso.example");
        QCOMPARE(item(a, "client_id"), "desk");
        QCOMPARE(item(a, "scope"), "openid offline_access");
        QCOMPARE(item(a, "prompt"), "login");
        QCOMPARE(item(a, "code_challenge_method"), "S256");
        QVERIFY(QUrl(item(a, "redirect_uri")).path() == "/callback" && port(a) > 0);
        const QUrl b = begin(flow);
        QVERIFY(item(a, "state") != item(b, "state") && item(a, "code_challenge") != item(b, "code_challenge"));
    }

    void refusesUnsafeEndpoints()
    {
        SsoLoginFlow flow;
        for (const char* url : {"http://sso.example/auth", "file:///c:/windows/system32/calc.exe", "ms-settings:",
                                "https://", "https://user@evil.example/auth", ""}) {
            QVERIFY2(flow.start(QUrl(url), "desk", "openid").isEmpty(), url);
            QVERIFY(!flow.isActive());
        }
    }

    void deliversCodeOnceWithMatchingVerifier()
    {
        SsoLoginFlow flow;
        QSignalSpy codes(&flow, &SsoLoginFlow::codeReceived), failures(&flow, &SsoLoginFlow::failed);
        const QUrl url = begin(flow);
        const QByteArray target = "/callback?state=" + item(url, "state").toLatin1() + "&session_state=x&code=a%2Bb.c";
        const QByteArray whole = "GET " + target + " HTTP/1.1\r\nHost: x\r\n\r\n";
        const QByteArray page = send(port(url), {whole.left(20), whole.mid(20)});
        QVERIFY(page.startsWith("HTTP/1.1 200"));
        QVERIFY(!page.contains("a+b.c") && !page.contains("a%2Bb.c"));
        QCOMPARE(codes.size(), 1);
        QCOMPARE(codes[0][0].toString(), "a+b.c");
        QCOMPARE(QString::fromLatin1(QCryptographicHash::hash(codes[0][1].toByteArray(), QCryptographicHash::Sha256)
                                         .toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals)),
                 item(url, "code_challenge"));
        QCOMPARE(codes[0][2].toString(), item(url, "redirect_uri"));
        QVERIFY(!flow.isActive() && failures.isEmpty());
        QCOMPARE(get(port(url), target), QByteArray("no connection"));
    }

    void strangersCannotEndOrFinishTheAttempt()
    {
        SsoLoginFlow flow;
        QSignalSpy codes(&flow, &SsoLoginFlow::codeReceived), failures(&flow, &SsoLoginFlow::failed);
        const QUrl url = begin(flow);
        const QByteArray state = item(url, "state").toLatin1();
        QVERIFY(get(port(url), "/callback?code=evil&state=wrong").startsWith("HTTP/1.1 400"));
        QVERIFY(get(port(url), "/callback?code=evil").startsWith("HTTP/1.1 400"));
        QVERIFY(get(port(url), "/callback?error=access_denied&state=wrong").startsWith("HTTP/1.1 400"));
        QVERIFY(get(port(url), "/favicon.ico").startsWith("HTTP/1.1 404"));
        QVERIFY(send(port(url), {"POST /callback?code=x&state=" + state + " HTTP/1.1\r\n\r\n"}).startsWith("HTTP/1.1 404"));
        send(port(url), {QByteArray(20000, 'a')});
        QVERIFY(codes.isEmpty() && failures.isEmpty() && flow.isActive());
        get(port(url), "/callback?code=good&state=" + state);
        QCOMPARE(codes.size(), 1);
    }

    void reportsRefusalTimeoutAndCancel()
    {
        SsoLoginFlow flow;
        QSignalSpy codes(&flow, &SsoLoginFlow::codeReceived), failures(&flow, &SsoLoginFlow::failed);
        QUrl url = begin(flow);
        get(port(url), "/callback?error=access_denied&state=" + item(url, "state").toLatin1());
        QCOMPARE(failures.takeFirst()[0].toString(), "SSO_CANCELLED");
        url = begin(flow);
        get(port(url), "/callback?error=server_error&state=" + item(url, "state").toLatin1());
        QCOMPARE(failures.takeFirst()[0].toString(), "SSO_REJECTED");
        begin(flow);
        flow.cancel();
        QVERIFY(!flow.isActive() && failures.isEmpty());
        flow.setTimeoutMs(50);
        begin(flow);
        QTRY_COMPARE(failures.size(), 1);
        QCOMPARE(failures[0][0].toString(), "SSO_TIMEOUT");
        QVERIFY(!flow.isActive() && codes.isEmpty());
    }

    void listensOnLoopbackOnly()
    {
        SsoLoginFlow flow;
        const QUrl url = begin(flow);
        for (const auto& address : QNetworkInterface::allAddresses()) {
            if (address.isLoopback() || address.protocol() != QAbstractSocket::IPv4Protocol) continue;
            QTcpSocket socket;
            socket.connectToHost(address, port(url));
            QVERIFY(!socket.waitForConnected(300));
        }
    }
};

QTEST_GUILESS_MAIN(SsoTest)
#include "sso_test.moc"
