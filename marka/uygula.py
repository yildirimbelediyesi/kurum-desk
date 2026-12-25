#!/usr/bin/env python3
"""Kurum markasını (ad, sunucu, logo, renkler) kaynak ağacına uygular.

    python marka/uygula.py ornek             marka/ornek klasörünü uygular
    python marka/uygula.py C:/ozel/kurumum   başka yerdeki bir marka klasörünü uygular
    python marka/uygula.py ornek --denetle   dosyalar bu markayla aynı mı? Bir şey yazmaz.

Yalnızca Python 3.9+ gerekir. Üretilen dosyalar HEDEFLER içindedir; elle değiştirilmez.
"""
import re
import sys
from pathlib import Path

KOK = Path(__file__).resolve().parent.parent
UYARI = "marka/uygula.py üretti; elle değiştirmeyin."
BEYAZ, SIYAH = "#FFFFFF", "#111111"

ALANLAR = {
    "uygulama": {"ad", "kurum", "dosya_adi", "adres", "izleme_exe"},
    "": {"sunucu", "logo", "logo_png", "favicon", "simge", "tema"},
    "renkler": {"ana", "vurgu"},
}
ZORUNLU = [("uygulama", "ad"), ("uygulama", "kurum"), ("uygulama", "dosya_adi"), ("", "sunucu"),
           ("", "logo"), ("", "logo_png"), ("", "simge"), ("renkler", "ana"), ("renkler", "vurgu")]


class Hata(Exception):
    pass


# ---- marka.yaml ------------------------------------------------------------

def yaml_oku(metin):
    """YAML'ın burada kullanılan kısmı: `anahtar: değer` ve bir düzey girinti. Gerisi hatadır."""
    veri, bolum = {"": {}}, ""
    for no, ham in enumerate(metin.lstrip("\ufeff").splitlines(), 1):
        if not ham.strip() or ham.lstrip().startswith("#"):
            continue
        m = re.fullmatch(r"( *)([a-zA-Z_][a-zA-Z0-9_]*):(?:\s+(.*?))?\s*", ham)
        if not m or "\t" in ham:
            raise Hata(f"marka.yaml satır {no}: anlaşılmadı: {ham.strip()}")
        girinti, anahtar, deger = len(m[1]), m[2], m[3] or ""
        if deger[:1] in "\"'" and deger:
            t = re.fullmatch(r"([\"'])([^\"'\\]*)\1\s*(#.*)?", deger)
            if not t:
                raise Hata(f"marka.yaml satır {no}: tırnak hatalı")
            deger, tirnakli = t[2], True
        else:
            if deger.startswith("#"):
                if re.match(r"#[0-9A-Fa-f]{6}\b", deger):
                    raise Hata(f"marka.yaml satır {no}: renk tırnak içinde yazılmalı")
                deger = ""
            deger, tirnakli = re.sub(r"\s+#.*$", "", deger), False
        if girinti == 0 and not deger and not tirnakli:
            bolum = anahtar
            if bolum in veri:
                raise Hata(f"marka.yaml satır {no}: {bolum} iki kez yazılmış")
            veri[bolum] = {}
            continue
        if girinti == 0:
            bolum = ""
        elif not bolum:
            raise Hata(f"marka.yaml satır {no}: beklenmeyen girinti")
        if anahtar in veri[bolum]:
            raise Hata(f"marka.yaml satır {no}: {anahtar} iki kez yazılmış")
        veri[bolum][anahtar] = deger
    return veri


# ---- renkler ---------------------------------------------------------------

def rgb(h):
    return [int(h[i:i + 2], 16) for i in (1, 3, 5)]


def karistir(a, b, oran):
    """a renginden b'ye doğru `oran` kadar git."""
    return "#" + "".join(f"{round(x + (y - x) * oran):02X}" for x, y in zip(rgb(a), rgb(b)))


def karsitlik(a, b):
    def parlaklik(h):
        k = [v / 3294.6 if v <= 10.3 else ((v / 255 + .055) / 1.055) ** 2.4 for v in rgb(h)]
        return .2126 * k[0] + .7152 * k[1] + .0722 * k[2]
    x, y = sorted((parlaklik(a), parlaklik(b)), reverse=True)
    return (x + .05) / (y + .05)


def ustune(zemin):
    return max((BEYAZ, SIYAH), key=lambda y: karsitlik(y, zemin))


def acilt(renk, zemin, hedef):
    """Koyu zeminde okunana kadar açar."""
    for i in range(21):
        r = karistir(renk, BEYAZ, i / 20)
        if karsitlik(r, zemin) >= hedef:
            return r
    return BEYAZ


def acik_palet(ana, vurgu):
    murekkep = karistir(ana, "#0B1220", .75)
    return {
        "background": karistir(BEYAZ, ana, .05), "surface": BEYAZ,
        "surfaceVariant": karistir(BEYAZ, ana, .03), "surfaceHover": karistir(BEYAZ, ana, .10),
        "primary": ana, "primaryHover": karistir(ana, BEYAZ, .12), "primaryPressed": karistir(ana, "#000000", .24),
        "primaryDisabled": karistir(BEYAZ, murekkep, .24),
        "accent": vurgu, "accentLight": karistir(vurgu, BEYAZ, .35),
        "border": karistir(BEYAZ, murekkep, .16), "borderHover": karistir(BEYAZ, murekkep, .32), "borderFocus": ana,
        "text": murekkep, "textSecondary": karistir(murekkep, BEYAZ, .28), "textDisabled": karistir(murekkep, BEYAZ, .55),
        "textOnPrimary": ustune(ana),
        "success": "#0E8A66", "successHover": "#0B7255", "error": "#C62F3A", "errorHover": "#A82630",
        "warning": "#B96A06", "warningHover": "#9A5805", "info": ana, "infoHover": karistir(ana, "#000000", .24),
        "shadowLight": "#00000010", "shadowMedium": "#00000020", "shadowDark": "#00000030", "overlay": "#66000000",
    }


def koyu_palet(ana, vurgu):
    zemin = karistir("#0C111B", ana, .12)
    yuzey = karistir(zemin, BEYAZ, .05)
    parlak = acilt(ana, yuzey, 5)
    isaret = acilt(vurgu, yuzey, 5)
    return {
        "background": zemin, "surface": yuzey,
        "surfaceVariant": karistir(zemin, BEYAZ, .09), "surfaceHover": karistir(zemin, BEYAZ, .14),
        "primary": parlak, "primaryHover": karistir(parlak, BEYAZ, .16), "primaryPressed": karistir(parlak, "#000000", .16),
        "primaryDisabled": karistir(zemin, BEYAZ, .22),
        "accent": isaret, "accentLight": karistir(isaret, BEYAZ, .33),
        "border": karistir(zemin, BEYAZ, .17), "borderHover": karistir(zemin, BEYAZ, .28), "borderFocus": isaret,
        "text": "#F3F6FB", "textSecondary": "#B7C0CF", "textDisabled": "#74809A", "textOnPrimary": ustune(parlak),
        "success": "#2FBF92", "successHover": "#28A57E", "error": "#EF5B66", "errorHover": "#D94651",
        "warning": "#F2A93B", "warningHover": "#D99329", "info": parlak, "infoHover": karistir(parlak, "#000000", .16),
        "shadowLight": "#00000040", "shadowMedium": "#00000060", "shadowDark": "#00000080", "overlay": "#99000000",
    }


def panel_paleti(ana, vurgu, acik):
    menu = karistir(ana, "#0B1220", .55)
    return {
        "ink": acik["text"], "accent": ana,
        "accent_dark": karistir(ana, "#000000", .24), "accent_3": karistir(ana, BEYAZ, .26),
        "accent_5": karistir(ana, BEYAZ, .49), "accent_8": karistir(ana, BEYAZ, .80), "accent_9": karistir(ana, BEYAZ, .92),
        "nav": menu, "nav_hover": karistir(menu, BEYAZ, .10), "nav_selected": karistir(menu, ana, .75), "nav_mark": karistir(vurgu, BEYAZ, .35),
        "chart_2": karistir(vurgu, BEYAZ, .10), "chart_3": "#9266CF",
    }


def ince_ayar(palet, ayar, bolum):
    for k, v in ayar.items():
        if k not in palet:
            raise Hata(f"{bolum}.{k}: böyle bir renk yok. Olanlar: {', '.join(palet)}")
        if not re.fullmatch(r"#(?:[0-9A-Fa-f]{6}|[0-9A-Fa-f]{8})", v):
            raise Hata(f"{bolum}.{k}: renk \"#RRGGBB\" biçiminde olmalı")
        palet[k] = v
    return palet


# ---- denetim ---------------------------------------------------------------

def marka_oku(klasor):
    yol = klasor / "marka.yaml"
    if not yol.is_file():
        raise Hata(f"bulunamadı: {yol}")
    v = yaml_oku(yol.read_text(encoding="utf-8"))
    ince = {"ince_ayar_acik", "ince_ayar_koyu", "ince_ayar_panel"}
    for bolum, alanlar in v.items():
        if bolum in ince:
            continue
        if bolum not in ALANLAR:
            raise Hata(f"tanınmayan bölüm: {bolum}")
        for a in alanlar:
            if a not in ALANLAR[bolum]:
                raise Hata(f"tanınmayan alan: {(bolum + '.' if bolum else '') + a}")
    for bolum, a in ZORUNLU:
        if not v.get(bolum, {}).get(a):
            raise Hata(f"eksik alan: {(bolum + '.' if bolum else '') + a}")
    u, g, r = v["uygulama"], v[""], v["renkler"]
    # Bu değerler C++, Go, JS, HTML ve kurulum betiğine yazılır: özel karakter kabul edilmez.
    for a in ("ad", "kurum"):
        if not re.fullmatch(r"[^\W_][\w .\-]{0,58}[\w.]", u[a]):
            raise Hata(f"uygulama.{a}: 2-60 karakter; harf, rakam, boşluk, nokta ve tire kullanılabilir")
    if not re.fullmatch(r"[A-Za-z][A-Za-z0-9]{1,30}", u["dosya_adi"]):
        raise Hata("uygulama.dosya_adi: yalnızca İngilizce harf ve rakam, boşluksuz")
    u.setdefault("izleme_exe", "desk-izleme.exe")
    if not re.fullmatch(r"[a-z0-9\-]{1,40}\.exe", u["izleme_exe"]):
        raise Hata("uygulama.izleme_exe: küçük harf, rakam ve tire; .exe ile bitmeli")
    u.setdefault("adres", "https://github.com/barry-ran/QuickDesk")
    if not re.fullmatch(r"https://[A-Za-z0-9.\-/_]+", u["adres"]):
        raise Hata("uygulama.adres: https:// ile başlamalı")
    if not re.fullmatch(r"wss://[A-Za-z0-9.\-]+(:\d{1,5})?", g["sunucu"]):
        raise Hata("sunucu: wss://desk.ornek.com biçiminde olmalı (şifresiz ws:// kabul edilmez)")
    if g.setdefault("tema", "acik") not in ("acik", "koyu"):
        raise Hata("tema: acik ya da koyu olmalı")
    for a in ("ana", "vurgu"):
        if not re.fullmatch(r"#[0-9A-Fa-f]{6}", r[a]):
            raise Hata(f"renkler.{a}: \"#RRGGBB\" biçiminde olmalı")
        r[a] = r[a].upper()
    g.setdefault("favicon", g["logo"])
    imza = {"logo": None, "favicon": None, "logo_png": b"\x89PNG\r\n\x1a\n", "simge": b"\0\0\1\0"}
    dosya = {}
    for a, bas in imza.items():
        y = klasor / g[a]
        if Path(g[a]).name != g[a] or not y.is_file():
            raise Hata(f"{a}: dosya marka klasöründe olmalı: {g[a]}")
        b = y.read_bytes()
        if bas is None:
            if b"<svg" not in b[:2000]:
                raise Hata(f"{a}: SVG dosyası değil")
            if re.search(rb"<script|\son\w+\s*=|javascript:|<foreignObject|<!ENTITY|href\s*=\s*[\"'](?!#|data:image/)", b, re.I):
                raise Hata(f"{a}: SVG içinde betik ya da dış bağlantı olamaz")
        elif not b.startswith(bas):
            raise Hata(f"{a}: dosya türü yanlış ({'PNG' if a == 'logo_png' else 'ICO'} olmalı)")
        dosya[a] = b
    acik = ince_ayar(acik_palet(r["ana"], r["vurgu"]), v.get("ince_ayar_acik", {}), "ince_ayar_acik")
    koyu = ince_ayar(koyu_palet(r["ana"], r["vurgu"]), v.get("ince_ayar_koyu", {}), "ince_ayar_koyu")
    panel = ince_ayar(panel_paleti(r["ana"], r["vurgu"], acik), v.get("ince_ayar_panel", {}), "ince_ayar_panel")
    uyari = []
    for ad, on, arka, en_az in (
            ("açık temada yazı", acik["text"], acik["background"], 4.5),
            ("açık temada ikincil yazı", acik["textSecondary"], acik["background"], 4.5),
            ("koyu temada yazı", koyu["text"], koyu["background"], 4.5),
            ("koyu temada ikincil yazı", koyu["textSecondary"], koyu["background"], 4.5),
            ("açık temada düğme yazısı", acik["textOnPrimary"], acik["primary"], 4.5),
            ("koyu temada düğme yazısı", koyu["textOnPrimary"], koyu["primary"], 4.5),
            ("ana renk beyaz üzerinde (bağlantılar, panel düğmeleri)", acik["primary"], BEYAZ, 4.5),
            ("vurgu rengi beyaz üzerinde", acik["accent"], BEYAZ, 3),
            ("panel menüsünde seçili satır", BEYAZ, panel["nav_selected"], 4.5)):
        k = karsitlik(on[:7], arka[:7])
        if k < en_az:
            uyari.append(f"{ad} zor okunur: karşıtlık {k:.1f}, en az {en_az} olmalı")
    return dict(ad=u["ad"], kurum=u["kurum"], dosya=u["dosya_adi"], adres=u["adres"], izleme=u["izleme_exe"],
                sunucu=g["sunucu"], koyu_mu=g["tema"] == "koyu", acik=acik, koyu=koyu, panel=panel, d=dosya, uyari=uyari)


# ---- üretim ----------------------------------------------------------------

def uretilenler(m):
    def nesne(p):
        return "({\n" + ",\n".join(f'        {k}: "{v}"' for k, v in p.items()) + "\n    })"

    p = m["panel"]
    css = "\n".join(f"  --{k}: {v.lower()};" for k, v in (
        ("ink", p["ink"]), ("accent", p["accent"]), ("accent-tint", p["accent_9"]),
        ("el-color-primary-dark-2", p["accent_dark"]), ("el-color-primary-light-3", p["accent_3"]),
        ("el-color-primary-light-5", p["accent_5"]), ("el-color-primary-light-8", p["accent_8"]),
        ("el-color-primary-light-9", p["accent_9"]), ("nav-bg", p["nav"]), ("nav-hover", p["nav_hover"]),
        ("nav-selected", p["nav_selected"]), ("nav-mark", p["nav_mark"])))
    # Kaynak betiği (.rc) UTF-8 okumaz: ASCII dışı harfler kaçışla yazılır.
    rc = "".join(c if ord(c) < 128 else f"\\x{ord(c):04X}" for c in m["ad"])
    metin = {
        "QuickDesk/src/core/marka.h": f"""// {UYARI}
#pragma once

namespace core {{

inline constexpr char kMarkaAd[] = "{m['ad']}";
inline constexpr char kMarkaSunucu[] = "{m['sunucu']}";
inline constexpr int kMarkaKoyuTema = {int(m['koyu_mu'])};

}} // namespace core
""",
        "QuickDesk/res/marka.rc.h": f'// Generated by marka/uygula.py; do not edit.\n#define MARKA_AD L"{rc}"\n',
        "QuickDesk/qml/component/Marka.qml": f"""// {UYARI}
pragma Singleton
import QtQuick

QtObject {{
    readonly property string ad: "{m['ad']}"
    readonly property bool koyuTema: {str(m['koyu_mu']).lower()}
    readonly property var acik: {nesne(dict(name=m['ad'] + ' Light', **m['acik']))}
    readonly property var koyu: {nesne(dict(name=m['ad'] + ' Dark', **m['koyu']))}
}}
""",
        "SignalingServer/internal/service/marka.go": f"""// {UYARI}

package service

// MarkaAdi, panelde ve iki adımlı doğrulamada görünen varsayılan addır.
const MarkaAdi = "{m['ad']}"
""",
        "SignalingServer/web/src/marka.js": f"""// {UYARI}
export const MARKA_ADI = '{m['ad']}'
export const GRAFIK_RENKLERI = ['{p['accent'].lower()}', '{p['chart_2'].lower()}', '{p['chart_3'].lower()}']
""",
        "SignalingServer/web/src/marka.css": f"/* {UYARI} */\n:root {{\n{css}\n}}\n",
        "WebClient/js/marka.js": f"// {UYARI}\nexport const VARSAYILAN_SUNUCU = '{m['sunucu']}';\n",
        "izleme/hizmet/src/marka.rs": f"""// {UYARI}
pub const HIZMET: &str = "{m['dosya']}Izleme";
pub const GORUNEN: &str = "{m['ad']} İzleme";
pub const KLASOR: &str = "{m['dosya']}";
""",
        "scripts/installer/marka.iss": f"""; {UYARI}
#define MyAppName "{m['ad']}"
#define MyAppPublisher "{m['kurum']}"
#define MyAppURL "{m['adres']}"
#define MyDosyaAdi "{m['dosya']}"
#define MyIzlemeAd "{m['izleme']}"
""",
    }
    c = {k: v.encode("utf-8-sig" if k.endswith(".iss") else "utf-8") for k, v in metin.items()}
    c["SignalingServer/web/src/assets/logo.svg"] = m["d"]["logo"]
    c["SignalingServer/web/public/favicon.svg"] = m["d"]["favicon"]
    c["QuickDesk/res/image/tray/logo.png"] = m["d"]["logo_png"]
    c["QuickDesk/res/QuickDesk.ico"] = m["d"]["simge"]
    return c


def ayni(yol, b):
    if not yol.is_file():
        return False
    e = yol.read_bytes()
    # Git, metin dosyalarının satır sonunu değiştirebilir
    return e == b or (yol.suffix not in (".png", ".ico") and e.replace(b"\r\n", b"\n") == b.replace(b"\r\n", b"\n"))


def calistir(argv, kok=KOK):
    denetle = "--denetle" in argv
    ad = [a for a in argv if a != "--denetle"]
    if len(ad) != 1 or ad[0].startswith("-"):
        print(__doc__)
        return 2
    klasor = Path(ad[0])
    if not (klasor / "marka.yaml").is_file():
        klasor = KOK / "marka" / ad[0]
    try:
        m = marka_oku(klasor)
    except (Hata, UnicodeDecodeError) as e:
        print(f"HATA: {e}", file=sys.stderr)
        return 1
    for u in m["uyari"]:
        print(f"UYARI: {u}", file=sys.stderr)
    degisen = {y: b for y, b in uretilenler(m).items() if not ayni(kok / y, b)}
    if denetle:
        for y in degisen:
            print(f"farklı: {y}")
        return int(bool(degisen))
    for y, b in degisen.items():
        (kok / y).parent.mkdir(parents=True, exist_ok=True)
        (kok / y).write_bytes(b)
    print(f"{m['ad']} uygulandı ({len(degisen)} dosya değişti)")
    return 0


if __name__ == "__main__":
    for akis in (sys.stdout, sys.stderr):
        akis.reconfigure(encoding="utf-8")
    sys.exit(calistir(sys.argv[1:]))
