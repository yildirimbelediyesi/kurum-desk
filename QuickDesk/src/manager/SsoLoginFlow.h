// KURUM: browser half of the Keycloak sign-in (RFC 8252 loopback redirect + PKCE).
#ifndef QUICKDESK_MANAGER_SSOLOGINFLOW_H
#define QUICKDESK_MANAGER_SSOLOGINFLOW_H

#include <QObject>
#include <QString>
#include <QTcpServer>
#include <QTimer>
#include <QUrl>

class QTcpSocket;

namespace quickdesk {

/**
 * Opens a one-shot listener on 127.0.0.1 and waits for the browser to come
 * back with an authorization code. The password is typed on the Keycloak page
 * only; the code is redeemed by our server, so no Keycloak token ever reaches
 * this process.
 */
class SsoLoginFlow : public QObject {
    Q_OBJECT

public:
    explicit SsoLoginFlow(QObject* parent = nullptr);

    // Starts listening and returns the page to open in the browser. An empty
    // URL means the flow could not start. Any previous attempt is dropped.
    QUrl start(const QUrl& authorizationEndpoint, const QString& clientId, const QString& scope);
    void cancel();
    bool isActive() const { return m_server.isListening(); }
    void setTimeoutMs(int ms) { m_timeout.setInterval(ms); }

    // https only: the page receives the person's password.
    static bool isAcceptableEndpoint(const QUrl& url);

signals:
    void codeReceived(const QString& code, const QString& codeVerifier, const QString& redirectUri);
    void failed(const QString& errorCode);

private:
    void onReadyRead(QTcpSocket* socket);
    void reply(QTcpSocket* socket, int status, const QString& title, const QString& text);

    QTcpServer m_server;
    QTimer m_timeout;
    QString m_state;
    QString m_verifier;
    QString m_redirectUri;
};

} // namespace quickdesk

#endif // QUICKDESK_MANAGER_SSOLOGINFLOW_H
