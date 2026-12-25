// Needs the .qm files: run scripts/lrelease first.
#include <QFile>
#include <QRegularExpression>
#include <QtTest>

#include "language/markatranslator.h"

class MarkaTest : public QObject {
    Q_OBJECT
private slots:
    void brandReplacesPlaceholder_data()
    {
        QTest::addColumn<QString>("dil");
        QTest::newRow("tr") << "tr_TR";
        QTest::newRow("en") << "en_US";
    }
    void brandReplacesPlaceholder()
    {
        QFETCH(QString, dil);
        MarkaTranslator t;
        QVERIFY(t.load(QStringLiteral(CEVIRILER) + dil + ".qm"));
        QFile f(QStringLiteral(CEVIRILER) + dil + ".ts");
        QVERIFY(f.open(QIODevice::ReadOnly));
        const QString ts = QString::fromUtf8(f.readAll());
        int sayi = 0;
        static const QRegularExpression baglam("<context>.*?</context>", QRegularExpression::DotMatchesEverythingOption);
        static const QRegularExpression ad("<name>(.*?)</name>");
        static const QRegularExpression ileti("<source>([^<]*)</source>\\s*(?:<comment>[^<]*</comment>\\s*)?<translation>([^<]*\\{uygulama\\}[^<]*)</translation>");
        for (auto b = baglam.globalMatch(ts); b.hasNext();) {
            const QString blok = b.next().captured();
            const QByteArray ctx = ad.match(blok).captured(1).toUtf8();
            for (auto i = ileti.globalMatch(blok); i.hasNext();) {
                const auto m = i.next();
                const QByteArray kaynak = m.captured(1).replace("&apos;", "'").replace("&amp;", "&").toUtf8();
                const QString sonuc = t.translate(ctx.constData(), kaynak.constData(), nullptr, -1);
                QVERIFY2(sonuc.contains(QString::fromUtf8(core::kMarkaAd)), kaynak.constData());
                QVERIFY2(!sonuc.contains("{uygulama}"), kaynak.constData());
                ++sayi;
            }
        }
        QVERIFY(sayi >= 12);
    }
};

QTEST_GUILESS_MAIN(MarkaTest)
#include "marka_test.moc"
