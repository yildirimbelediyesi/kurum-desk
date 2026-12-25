#include "languagemanage.h"

#ifdef Q_OS_WIN32
#include <Windows.h>
#endif

#include <QGuiApplication>

#include "core/localconfigcenter.h"
#include "language/markatranslator.h"

static QString kLanguagePath = ":/i18n/";

LanguageManage::LanguageManage(QObject* parent)
    : QObject(parent)
{
}

LanguageManage::~LanguageManage()
{
}

void LanguageManage::init()
{
    installLanguage();
}

QStringList LanguageManage::getSupportLanguages()
{
    QStringList languages;
    languages << "Auto" << "tr_TR" << "en_US" << "zh_CN";
    return languages;
}

void LanguageManage::setCurrentLanguage(const QString& language)
{
    core::LocalConfigCenter::instance().setLanguage(language);
    installLanguage();
}

QString LanguageManage::getCurrentLanguage()
{
    return core::LocalConfigCenter::instance().language();
}

QString LanguageManage::getCurrentRealLanguage()
{
    QString language = getCurrentLanguage();
    if (language == "Auto") {
        QLocale::Language systemLanguage = getSystemLanguage();
        if (systemLanguage == QLocale::Chinese) {
            language = "zh_CN";
        } else if (systemLanguage == QLocale::Turkish) {
            language = "tr_TR";
        } else if (systemLanguage == QLocale::English) {
            language = "en_US";
        }
    }
    return language;
}

QString LanguageManage::getLanguageName(const QString& language)
{
    if (language == "tr_TR") {
        return QStringLiteral("Türkçe");
    }
    if (language == "zh_CN") {
        return u8"简体中文";
    }
    if (language == "en_US") {
        return "English";
    }
    return tr("Auto");
}

void LanguageManage::installLanguage()
{
    auto configLanguage = core::LocalConfigCenter::instance().language();
    QLocale::Language language = getSystemLanguage();
    if (configLanguage == "zh_CN") {
        language = QLocale::Chinese;
    }
    if (configLanguage == "en_US") {
        language = QLocale::English;
    }
    if (configLanguage == "tr_TR") {
        language = QLocale::Turkish;
    }

    installTranslator(language);
}

QLocale::Language LanguageManage::getSystemLanguage()
{
    QLocale locale;
    QLocale::Language language = locale.language();

#ifdef Q_OS_WIN32
    LANGID languageId = ::GetUserDefaultUILanguage() & 0x03FF;
    if (LANG_CHINESE_SIMPLIFIED == languageId || LANG_CHINESE_TRADITIONAL == languageId) {
        language = QLocale::Chinese;
    } else if (LANG_TURKISH == languageId) {
        language = QLocale::Turkish;
    }
#endif

    return language;
}

void LanguageManage::installTranslator(const QLocale::Language& language)
{
    static MarkaTranslator zhCnTranslator;
    static MarkaTranslator enUsTranslator;
    static MarkaTranslator trTrTranslator;
    QTranslator* translator = nullptr;
    if (language == QLocale::Chinese) {
        if (zhCnTranslator.isEmpty()) {
            (void)zhCnTranslator.load(kLanguagePath + "zh_CN.qm");
        }
        translator = &zhCnTranslator;
    } else if (language == QLocale::Turkish) {
        if (trTrTranslator.isEmpty()) {
            (void)trTrTranslator.load(kLanguagePath + "tr_TR.qm");
        }
        translator = &trTrTranslator;
    } else {
        if (enUsTranslator.isEmpty()) {
            (void)enUsTranslator.load(kLanguagePath + "en_US.qm");
        }
        translator = &enUsTranslator;
    }

    qApp->installTranslator(translator);
}
