<div align="center">

<img src="assets/logo.png" alt="Dynamic Island Logo" width="88" />

# Dynamic Island for Windows

**Ultra-hafif, native Rust · Direct2D · DirectComposition · WinRT Dinamik Ada**

[![Version](https://img.shields.io/badge/version-v0.2-38A9E8?style=flat-square)](https://github.com/efetemel)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?style=flat-square&logo=windows&logoColor=white)](https://github.com/efetemel)
[![Rust](https://img.shields.io/badge/Rust-2021-DEA584?style=flat-square&logo=rust&logoColor=black)](https://www.rust-lang.org/)
[![Renderer](https://img.shields.io/badge/Direct2D%20%2B%20DirectComposition-VSync-4AC986?style=flat-square)](https://learn.microsoft.com/en-us/windows/win32/direct2d/direct2d-portal)
[![Languages](https://img.shields.io/badge/i18n-TR%20%7C%20EN-E8AE44?style=flat-square)](locales/tr.json)

*Electron yok · WebView yok · Boşta %0 GPU · 60 / 120 / 144 Hz DWM VSync akıcılığı*

</div>

---

## ✨ Öne Çıkan Özellikler

| Modül | Özellikler |
| :--- | :--- |
| 🎵 **Medya & Spotify Tarzı Sözler** | Windows SMTC entegrasyonu, **kapak görselinden otomatik baskın renk çıkarma**, tek ikonla açılan **Spotify tarzı kayan sözler (`LRCLIB`)** ve **YouTube Türkçe altyazı (`YouTube TR`)**, satıra tıklayınca anlık sarma, kompakt medya şeridi ve yay animasyonlu geçiş. |
| 📸 **Tam Teşekküllü Ekran Görüntüsü** | **Tam Ekran** ve çoklu monitör destekli interaktif **Alan (Kare) Seçimi**, `Anlık / 3s / 5s` gecikme, `Pictures\Screenshots` klasörüne otomatik PNG kayıt, `CF_DIB` panoya otomatik kopyalama ve Ada içinde canlı önizleme. |
| 🔋 **Native BatteryTray Cihaz Pilleri** | Harici uygulama gerektirmeden arka planda **AJAZZ AJ159 Pro**, **Razer BlackShark V2 Pro** ve **Rampage Loyal Pro** pil/şarj takibi; ürün görselli 3'lü kart görünümü ve Ayarlar'dan tek tek cihaz açıp kapatma. |
| 📊 **Sistem & Ağ İzleme** | Gerçek zamanlı CPU, RAM ve İndirme/Yükleme hızı + sparkline grafikler; titreme yapmayan yumuşak cross-fade metin geçişleri ve akıcı RAM çubuğu. |
| 🌤️ **Hava Durumu & Takvim** | Open-Meteo üzerinden saatlik/günlük hava durumu (`°C / °F`), İsviçre ızgaralı aylık takvim ve tek tıkla "Bugün" dönüşü. |
| 🔔 **Bildirim Önizleme** | Kompakt adada gelen bildirimler için zengin 2 satırlı peek kartı ve özelleştirilebilir görünme süresi. |
| 🧩 **Rhai Eklenti Sistemi** | Sandbox içinde çalışan `plugins/<id>/main.rhai` eklentileri; dahili **Cihaz Pilleri**, **Odak Zamanlayıcı (Pomodoro)** ve **Günlük Hedef Sayacı**. |
| ⚙️ **Native Direct2D Ayarlar** | Ekran ortasında sabit boyutlu pencere, karanlık/aydınlık Windows başlık çubuğu, sürüklenebilir slider'lar, 4 hazır tema + özel `#RRGGBB` vurgu rengi, canlı ada önizlemesi, menü sıralama ve **akıllı başlangıç sekmesi** *(medya varsa Medya, yoksa Genel)*. |

---

## 🔋 Native BatteryTray Entegrasyonu

`BatteryTray` cihaz okuma protokolleri doğrudan native Rust olarak entegre edilmiştir (kapalı olan cihazlar arka planda hiç sorgulanmaz):

<div align="center">

| <img src="assets/devices/aj159pro.png" width="76" /> | <img src="assets/devices/blackshark_v2_pro.png" width="76" /> | <img src="assets/devices/rampage_loyal_pro.png" width="76" /> |
| :---: | :---: | :---: |
| **AJAZZ AJ159 Pro** | **Razer BlackShark V2 Pro** | **Rampage Loyal Pro** |
| `iot_driver` gRPC-web · 2.4G / BT / USB + `0x83` şarj | Direct HID (`VID_1532`) · 2.4G `"PA"/"PI"` | Direct HID (`VID_258A`) · 2.4G & USB Feature |

</div>

---

## 🏗️ Mimari

```mermaid
flowchart TB
    MAIN["src/main.rs\n(Win32 + DWM VSync Event Loop)"]
    D2D["src/ui/d2d.rs & island_view.rs\n(Direct2D · DirectComposition · Vektör İkonlar)"]
    ANIM["src/ui/animation.rs\n(Yay Fiziği · Cross-Fade · Lyrics Scroll/Morph)"]
    SET["src/settings/window.rs\n(Native Direct2D Ayarlar Penceresi)"]

    subgraph PROV["src/providers/ (Arka Plan İşçileri)"]
        M["media.rs (WinRT SMTC)"]
        L["lyrics.rs (LRCLIB + YouTube TR)"]
        S["screenshot.rs (GDI + WIC PNG + CF_DIB)"]
        P["peripherals.rs (HID + gRPC-web)"]
        W["weather.rs · system.rs · notifications.rs"]
    end

    subgraph PLUG["src/plugins/ (Rhai Sandbox)"]
        PM["PluginManager + Host API"]
        RH["plugins/battery-devices · pomodoro · daily-counter"]
    end

    MAIN --> D2D
    MAIN --> ANIM
    MAIN --> SET
    MAIN --> PROV
    MAIN --> PM
    PM --> RH
    P --> PM
```

---

## 🚀 Kurulum ve Derleme

### Gereksinimler
- **Windows 10 / 11** (x64)
- **Rust toolchain** (`stable-x86_64-pc-windows-msvc`)
- **Visual Studio Build Tools (C++ / Windows SDK)** — ikon kaynağı (`rc.exe`) ve bağlayıcı (`link.exe`) için

### Derleme ve Çalıştırma

```powershell
# Depoyu klonla
git clone https://github.com/efetemel/dynamicisland.git
cd dynamicisland

# Birim testlerini çalıştır (17 test)
cargo test

# Release derlemesi al (LTO + boyut optimizasyonlu, gömülü uygulama ikonu)
cargo build --release

# Çalıştır
.\target\release\dynamic-island.exe
```

> [!TIP]
> Tüm yapılandırmalar otomatik olarak `%APPDATA%\DynamicIsland\config.toml` dosyasına kaydedilir. Ayarlar penceresinden **config.toml Aç** kısayoluyla doğrudan düzenleyebilirsin.

---

## 🖱️ Kullanım İpuçları

- **Aç / Kapat:** Ekranın üst-ortasındaki adanın üzerine fareyle gel veya tıkla *(Otomatik Gizle veya tam ekran pencere arkasında üst kenarın en üst 2 px'ine değdir)*.
- **Sekmeler Arası Hızlı Geçiş:** Ada açıkken fare tekerleğini çevir.
- **Sözler / Türkçe Altyazı:** Medya sekmesinde sağ üstteki **mikrofon ikonuna** tıkla; herhangi bir söz satırına tıklayarak şarkıyı/videoyu o saniyeye sar.
- **Sistem Tepsisi:** Tepsi ikonuna sol tık → **Ayarlar**, sağ tık → **Göster/Gizle · Eklentileri Yenile · Çıkış**.

---

## 🧩 Kendi Eklentini Yaz (Rhai)

`%APPDATA%\DynamicIsland\plugins\<eklenti-adi>\` klasörüne bir `manifest.json` ve `main.rhai` dosyası ekleyip **Yenile**'ye basman yeterli:

```rhai
fn init(state) { state["count"] = 0; state }
fn tick(state) { state }
fn on_action(state, action) {
    if action == "inc" { state["count"] += 1; }
    state
}
fn render(state) {
    [
        #{ kind: "metric", label: "Sayaç", value: `${state["count"]}` },
        #{ kind: "buttons", items: [#{ id: "inc", label: "+1 Artır", primary: true }] }
    ]
}
```

Desteklenen düğüm türleri: `heading`, `label`, `metric`, `progress`, `gauge_row`, `device_cards`, `buttons`, `pill`.

---

## 📁 Proje Yapısı

```text
dynamicisland/
├── assets/
│   ├── app.ico                  # Gömülü uygulama & sistem tepsisi ikonu
│   ├── logo.png                 # README logosu
│   └── devices/                 # AJ159 Pro, BlackShark V2 Pro, Loyal Pro PNG'leri
├── locales/
│   ├── tr.json                  # Türkçe arayüz metinleri
│   └── en.json                  # İngilizce arayüz metinleri
├── plugins/
│   ├── battery-devices/         # Native BatteryTray cihaz pilleri eklentisi
│   ├── pomodoro/                # Odak zamanlayıcı eklentisi
│   └── daily-counter/           # Günlük hedef sayacı eklentisi
├── src/
│   ├── config/                  # AppConfig, temalar, i18n
│   ├── plugins/                 # Rhai sandbox motoru & UI ayrıştırıcı
│   ├── providers/               # SMTC, LRCLIB/YouTube TR, Screenshot, Peripherals, Sistem, Hava
│   ├── settings/                # Native Direct2D ayarlar penceresi
│   └── ui/                      # Direct2D renderer, yay animasyonları, vektör ikonlar, tray
├── app.rc & build.rs            # Windows .exe ikon kaynağı derleyicisi
└── Cargo.toml
```

---

<div align="center">

Geliştirici: **[Efe Temel](https://github.com/efetemel)** · `v0.2`

</div>
