// marka/uygula.py üretti; elle değiştirmeyin.
pragma Singleton
import QtQuick

QtObject {
    readonly property string ad: "Örnek Desk"
    readonly property bool koyuTema: false
    readonly property var acik: ({
        name: "Örnek Desk Light",
        background: "#F5F6FB",
        surface: "#FFFFFF",
        surfaceVariant: "#F9FAFD",
        surfaceHover: "#EBEDF8",
        primary: "#3B4CB8",
        primaryHover: "#5361C1",
        primaryPressed: "#2D3A8C",
        primaryDisabled: "#C7C9D3",
        accent: "#B4530A",
        accentLight: "#CE8F60",
        border: "#DADBE1",
        borderHover: "#B5B8C4",
        borderFocus: "#3B4CB8",
        text: "#172046",
        textSecondary: "#585E7A",
        textDisabled: "#979BAC",
        textOnPrimary: "#FFFFFF",
        success: "#0E8A66",
        successHover: "#0B7255",
        error: "#C62F3A",
        errorHover: "#A82630",
        warning: "#B96A06",
        warningHover: "#9A5805",
        info: "#3B4CB8",
        infoHover: "#2D3A8C",
        shadowLight: "#00000010",
        shadowMedium: "#00000020",
        shadowDark: "#00000030",
        overlay: "#66000000"
    })
    readonly property var koyu: ({
        name: "Örnek Desk Dark",
        background: "#12182E",
        surface: "#1E2438",
        surfaceVariant: "#272D41",
        surfaceHover: "#33384B",
        primary: "#8994D4",
        primaryHover: "#9CA5DB",
        primaryPressed: "#737CB2",
        primaryDisabled: "#464B5C",
        accent: "#CA8754",
        accentLight: "#DBAF8C",
        border: "#3A3F52",
        borderHover: "#545969",
        borderFocus: "#CA8754",
        text: "#F3F6FB",
        textSecondary: "#B7C0CF",
        textDisabled: "#74809A",
        textOnPrimary: "#111111",
        success: "#2FBF92",
        successHover: "#28A57E",
        error: "#EF5B66",
        errorHover: "#D94651",
        warning: "#F2A93B",
        warningHover: "#D99329",
        info: "#8994D4",
        infoHover: "#737CB2",
        shadowLight: "#00000040",
        shadowMedium: "#00000060",
        shadowDark: "#00000080",
        overlay: "#99000000"
    })
}
