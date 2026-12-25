#pragma once

#include <QTranslator>

#include "core/marka.h"

// Translations contain {uygulama} where the brand name goes (see marka/).
class MarkaTranslator : public QTranslator {
public:
    QString translate(const char* context, const char* sourceText, const char* disambiguation, int n) const override
    {
        QString text = QTranslator::translate(context, sourceText, disambiguation, n);
        if (text.contains(QLatin1String("{uygulama}"))) {
            text.replace(QLatin1String("{uygulama}"), QString::fromUtf8(core::kMarkaAd));
        }
        return text;
    }
};
