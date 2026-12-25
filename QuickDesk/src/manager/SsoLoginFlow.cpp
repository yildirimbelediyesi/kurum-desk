// KURUM: see SsoLoginFlow.h
#include "SsoLoginFlow.h"

#include <QCryptographicHash>
#include <QHostAddress>
#include <QRandomGenerator>
#include <QTcpSocket>
#include <QUrlQuery>

#include <array>

namespace quickdesk {

namespace {
constexpr int kLoginTimeoutMs = 5 * 60 * 1000;
constexpr int kMaxRequestBytes = 16 * 1024;
constexpr int kSocketTimeoutMs = 10 * 1000;

QString randomToken()
{
    std::array<quint32, 8> words;
    QRandomGenerator::system()->fillRange(words.data(), words.size());
    return QString::fromLatin1(QByteArray(reinterpret_cast<const char*>(words.data()), sizeof(words))
                                   .toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals));
}
}

SsoLoginFlow::SsoLoginFlow(QObject* parent)
    : QObject(parent)
{
    m_timeout.setSingleShot(true);
    m_timeout.setInterval(kLoginTimeoutMs);
    connect(&m_timeout, &QTimer::timeout, this, [this]() {
        cancel();
        emit failed(QStringLiteral("SSO_TIMEOUT"));
    });
    connect(&m_server, &QTcpServer::newConnection, this, [this]() {
        while (QTcpSocket* socket = m_server.nextPendingConnection()) {
            // Outlive the listener: the browser must still get its page after
            // the flow has finished.
            socket->setParent(this);
            connect(socket, &QTcpSocket::disconnected, socket, &QObject::deleteLater);
            connect(socket, &QTcpSocket::readyRead, this, [this, socket]() { onReadyRead(socket); });
            QTimer::singleShot(kSocketTimeoutMs, socket, [socket]() { socket->abort(); });
        }
    });
}

bool SsoLoginFlow::isAcceptableEndpoint(const QUrl& url)
{
    return url.isValid() && url.scheme() == QLatin1String("https") && !url.host().isEmpty()
        && url.userInfo().isEmpty();
}

QUrl SsoLoginFlow::start(const QUrl& authorizationEndpoint, const QString& clientId, const QString& scope)
{
    cancel();
    if (!isAcceptableEndpoint(authorizationEndpoint) || clientId.isEmpty()
        || !m_server.listen(QHostAddress::LocalHost, 0)) {
        return {};
    }
    m_state = randomToken();
    m_verifier = randomToken();
    m_redirectUri = QStringLiteral("http://127.0.0.1:%1/callback").arg(m_server.serverPort());

    const QByteArray challenge = QCryptographicHash::hash(m_verifier.toLatin1(), QCryptographicHash::Sha256)
                                     .toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals);
    auto encode = [](const QString& value) { return QString::fromLatin1(QUrl::toPercentEncoding(value)); };
    QUrlQuery query;
    query.addQueryItem("response_type", "code");
    query.addQueryItem("client_id", encode(clientId));
    query.addQueryItem("redirect_uri", encode(m_redirectUri));
    query.addQueryItem("scope", encode(scope));
    query.addQueryItem("state", m_state);
    query.addQueryItem("code_challenge", QString::fromLatin1(challenge));
    query.addQueryItem("code_challenge_method", "S256");
    // Always ask for the password. A browser on a shared PC may still hold the
    // previous technician's Keycloak session.
    query.addQueryItem("prompt", "login");
    QUrl url(authorizationEndpoint);
    url.setQuery(query);
    m_timeout.start();
    return url;
}

void SsoLoginFlow::cancel()
{
    m_timeout.stop();
    m_server.close();
    m_state.clear();
    m_verifier.clear();
    m_redirectUri.clear();
}

void SsoLoginFlow::onReadyRead(QTcpSocket* socket)
{
    const QByteArray head = socket->peek(kMaxRequestBytes);
    if (!head.contains("\r\n\r\n")) {
        if (head.size() >= kMaxRequestBytes) {
            socket->abort();
        }
        return;
    }
    socket->readAll();
    disconnect(socket, &QTcpSocket::readyRead, this, nullptr);

    const QList<QByteArray> request = head.left(head.indexOf("\r\n")).split(' ');
    const QUrl target = request.size() == 3 && request[0] == "GET"
        ? QUrl::fromEncoded("http://127.0.0.1" + request[1]) : QUrl();
    if (target.path() != QLatin1String("/callback")) {
        reply(socket, 404, tr("Page not found"), {});
        return;
    }
    const QUrlQuery query(target);
    // Any local page can reach this port, so a wrong state is ignored rather
    // than allowed to end the attempt.
    if (m_state.isEmpty() || query.queryItemValue("state") != m_state) {
        reply(socket, 400, tr("This sign-in link is not valid"), tr("Start again from the application."));
        return;
    }
    const QString code = query.queryItemValue("code", QUrl::FullyDecoded);
    if (code.isEmpty()) {
        const bool denied = query.queryItemValue("error") == QLatin1String("access_denied");
        reply(socket, 200, tr("Sign-in was not completed"), tr("You can close this page and try again from the application."));
        cancel();
        emit failed(denied ? QStringLiteral("SSO_CANCELLED") : QStringLiteral("SSO_REJECTED"));
        return;
    }
    reply(socket, 200, tr("You can return to the application"), tr("Your account is being checked. You can close this page."));
    const QString verifier = m_verifier;
    const QString redirectUri = m_redirectUri;
    cancel();
    emit codeReceived(code, verifier, redirectUri);
}

void SsoLoginFlow::reply(QTcpSocket* socket, int status, const QString& title, const QString& text)
{
    // Fixed texts only; nothing from the request is echoed.
    const QByteArray body = QStringLiteral(
        "<!doctype html><meta charset=utf-8><title>%1</title>"
        "<body style=\"font:18px system-ui,sans-serif;max-width:32em;margin:20vh auto;padding:0 1em\">"
        "<h1 style=\"font-size:1.5em\">%1</h1><p>%2</p>")
        .arg(title.toHtmlEscaped(), text.toHtmlEscaped()).toUtf8();
    socket->write("HTTP/1.1 " + QByteArray::number(status) + (status == 200 ? " OK" : " Error")
                  + "\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\n"
                    "Referrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n"
                    "Connection: close\r\nContent-Length: " + QByteArray::number(body.size()) + "\r\n\r\n" + body);
    socket->disconnectFromHost();
}

} // namespace quickdesk
