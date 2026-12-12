# Dynamic Island — Değişiklik Özeti

```mermaid
flowchart LR
    A["Liquid Glass + HSV Renk Seçici\n+ Medya Filtresi + Şehir Dropdown"] --> B["7 Günlük Maç Fikstürü Eklentisi\n(Süper Lig · UCL · UEL + Logolar)"]
    B --> C["Ayarlar → Eklentiler\nTek Kart Birleştirmesi"]
    C --> D["Yerleşik Eklentilerin\n.exe İçine Gömülmesi"]
```

| Kategori | Özet | Durum |
| :--- | :--- | :---: |
| **Görünüm & Tema** | iOS Liquid Glass kontrast düzeltmesi + özel Direct2D HSV renk seçici | Tamamlandı |
| **Medya & İkonlar** | Tarayıcı sosyal medya/kısa video filtresi + gerçek Discord/WhatsApp vektör logoları | Tamamlandı |
| **Hava Durumu** | 81 il + dünya şehirleri kaydırılabilir dropdown seçici | Tamamlandı |
| **Yeni Eklenti** | 7 günlük **Maç Fikstürü** (`match-fixtures`) + gerçek kulüp logoları + dikey scroll | Tamamlandı |
| **Ayarlar UI** | Çift görünen pil takibi ekranının tek eklenti kartında birleştirilmesi | Tamamlandı |
| **Dağıtım** | `battery-devices` ve `match-fixtures` eklentilerinin `.exe` içine gömülmesi | Tamamlandı |

---

## 1. Tema, Renk Seçici, Medya Filtresi ve Şehir Seçici 

### 1.1 iOS Liquid Glass Tema Kontrast Düzeltmesi
- **Sorun:** `LiquidGlass` temasında kart yüzeyleri ve yazılar beyaz/yarı saydam üst üste bindiği için okunabilirlik düşüyordu.
- **Çözüm ([theme.rs](file:///d:/Projects/dynamicisland/src/config/theme.rs), [island_view.rs](file:///d:/Projects/dynamicisland/src/ui/island_view.rs)):**
  - `ThemePreset::LiquidGlass` için koyu/açık modlara özel yüksek kontrastlı cam yüzey tonları (`surface`, `surface_hover`, `border`) tanımlandı.
  - Panel solma animasyonlarında mevcut yüzey şeffaflığını bozmayacak şekilde çarpımsal alfa (`c.with_alpha(c.a * alpha)`) kullanımına geçildi.

### 1.2 Özel Direct2D HSV Renk Seçici
- **Değişiklik ([window.rs](file:///d:/Projects/dynamicisland/src/settings/window.rs)):**
  - Eski Windows `ChooseColorW` penceresi yerine tamamen native Direct2D ile çizilen, GPU önbellekli (`sv_bmp` + `hue_bmp`) **özel HSV renk seçici** eklendi.
  - Saturation/Value 2D alanı, Hue şeridi ve hex metin kutusu anlık çift yönlü senkronize çalışır.
  - `hsv_rgb_roundtrip` birim testi eklendi.

### 1.3 Akıllı Tarayıcı Medya Filtresi ve Kapak Stabilizasyonu
- **Sorun:** Tarayıcıda X/Twitter gibi sitelerde geçen kısa videolar mevcut müzik oynatıcının kapağını ve başlığını bozuyordu.
- **Çözüm ([media.rs](file:///d:/Projects/dynamicisland/src/providers/media.rs), [mod.rs](file:///d:/Projects/dynamicisland/src/config/mod.rs), [tr.json](file:///d:/Projects/dynamicisland/locales/tr.json), [en.json](file:///d:/Projects/dynamicisland/locales/en.json)):**
  - SMTC oturum taraması `GetSessions()` üzerinden tüm aktif oturumları değerlendirecek şekilde güncellendi.
  - Sosyal medya kaynaklarını ve `< 20 sn` kısa tarayıcı kliplerini filtreleyen **`media_filter_social`** (varsayılan açık) ve tüm tarayıcıları yoksayma (**`media_ignore_browsers`**) ayarları eklendi.
  - FNV-1a kapak hash karşılaştırmasıyla gereksiz thumbnail yeniden decode/titreme önlendi.

### 1.4 Gerçek Uygulama Logoları & Şehir Dropdown'ı
- **İkonlar ([icons.rs](file:///d:/Projects/dynamicisland/src/ui/icons.rs)):** Bildirimlerde harf kutusu yerine gerçek **Discord (Clyde)** ve **WhatsApp** Direct2D vektör logoları eklendi.
- **Hava Durumu ([window.rs](file:///d:/Projects/dynamicisland/src/settings/window.rs)):** Elle şehir yazma alanı kaldırılarak **Türkiye'nin 81 ili + büyük dünya şehirlerini** içeren kaydırılabilir dropdown seçici eklendi.

---

## 2. 7 Günlük Maç Fikstürü Eklentisi 

### 2.1 Arka Plan Fikstür Sağlayıcısı ve ESPN API Entegrasyonu
- **Yeni Dosya:** [fixtures.rs](file:///d:/Projects/dynamicisland/src/providers/fixtures.rs) (kayıt: [providers/mod.rs](file:///d:/Projects/dynamicisland/src/providers/mod.rs))
- **Kapsanan Ligler:**
  - **Trendyol Süper Lig** (`tur.1`)
  - **UEFA Şampiyonlar Ligi** (`uefa.champions`)
  - **UEFA Avrupa Ligi** (`uefa.europa`)
- **API Düzeltmesi (`400 Bad Request`):**
  - ESPN futbol endpoint'inin `?dates=YYYYMMDD-YYYYMMDD` tarih aralığına `400 Bad Request` döndüğü tespit edildi.
  - Her ligin `/scoreboard` yanıtındaki `leagues[0].calendar` dizisi okunarak yalnızca **bugün ile +7 gün** arasında maç bulunan günler `?dates=YYYYMMDD` ile tekil sorgulanıyor, pencere dışı eski maçlar elenip tekilleştiriliyor.
- **Yerel Saat & Sıralama:**
  - UTC maç saatleri `chrono::Local` ile yerel saate çevrilir (`Bugün 20:00`, `Yarın 22:00`, `15 Ara · 19:00`).
  - Canlı maçlar (`in`) en üstte, ardından yaklaşan (`pre`) ve bitmiş (`post`) maçlar kronolojik sırayla listelenir.

### 2.2 Gerçek Kulüp Logoları
- ESPN yanıtındaki `team.logo` PNG URL'leri arka plan iş parçacığında indirilerek bellek içi önbelleğe (`HashMap<String, Vec<u8>>`) alınır.
- Yeni logolar indikçe `WM_APP_FIXTURES_READY` mesajıyla UI thread'e bildirilir ve `ID2D1Bitmap1` olarak decode edilip her maç satırında **24×24 gerçek takım arması** olarak çizilir ([main.rs](file:///d:/Projects/dynamicisland/src/main.rs), [island_view.rs](file:///d:/Projects/dynamicisland/src/ui/island_view.rs)).
- Logo henüz inerken veya eksikse takımın gerçek hex renginden oluşturulan kısaltma rozeti geçici yedek (fallback) olarak görünür.

### 2.3 Alt Alta Tek Satırlı Broadcast Kart Düzeni & Scroll
- **Rhai Eklentisi:** [manifest.json](file:///d:/Projects/dynamicisland/plugins/match-fixtures/manifest.json), [main.rhai](file:///d:/Projects/dynamicisland/plugins/match-fixtures/main.rhai)
- **Host & UI Düğümü:** [plugins/mod.rs](file:///d:/Projects/dynamicisland/src/plugins/mod.rs) (`fixtures_status`, `fixtures_refresh`), [plugins/ui.rs](file:///d:/Projects/dynamicisland/src/plugins/ui.rs) (`PluginNode::MatchCards`)
- **Görünüm ([island_view.rs](file:///d:/Projects/dynamicisland/src/ui/island_view.rs)):**
  - Üst çubuk: `Tümü | Süper Lig | UCL | UEL` filtre çipleri + sağda `1-3 / N` sayacı ve `▲ / ▼` gezinme butonları.
  - İçerik: Tam genişlikte **alt alta 3 maç kartı** (`Lig · Ev Sahibi [Logo]  Saat / Skor  [Logo] Deplasman · Tarih / Canlı dk`).
  - Fare tekerleği (`WM_MOUSEWHEEL`) ile liste üzerinde **1'er satır** akıcı aşağı/yukarı kaydırma desteği eklendi ([main.rs](file:///d:/Projects/dynamicisland/src/main.rs)).

---

## 3. Ayarlar → Eklentiler Ekranının Tekilleştirilmesi 

- **Sorun:** Ayarlar → Eklentiler sekmesinde üstte ayrı bir **"Cihaz pil takibi (BatteryTray)"** anahtarı + alt kutusu, aşağıda ise ikinci bir **"Cihaz Pilleri v1.0.0"** kartı görünüyordu.
- **Çözüm ([window.rs](file:///d:/Projects/dynamicisland/src/settings/window.rs)):**
  - Üstteki mükerrer blok kaldırıldı; `Klasörü Aç` ve `Yenile` butonları doğrudan üst aksiyon çubuğuna taşındı.
  - **Cihaz Pilleri v1.0.0** tek bir eklenti kartında birleştirildi: ana anahtar açıkken kart içinde ince bir ayırıcı çizginin altında **Mouse**, **Kulaklık** ve **Klavye** alt anahtarları açılıyor; ana anahtar kapatılınca kart daralıyor ve arka plan HID izlemesi de kapanıyor.

---

## 4. Yerleşik Eklentilerin `.exe` İçine Gömülmesi 

- **Sorun:** `dynamic-island.exe` tek başına başka bir bilgisayara taşındığında `%APPDATA%\DynamicIsland\plugins` klasörü boş olduğu için yerleşik eklentiler görünmüyordu.
- **Çözüm ([plugins/mod.rs](file:///d:/Projects/dynamicisland/src/plugins/mod.rs)):**
  - `battery-devices` ve `match-fixtures` eklentilerinin `manifest.json` ve `main.rhai` dosyaları `include_str!` ile doğrudan çalıştırılabilir dosyaya gömüldü.
  - `PluginManager::reload` başlangıcında çalışan `ensure_builtin_plugins()` fonksiyonu, eksik yerleşik eklentileri ilk açılışta `%APPDATA%\DynamicIsland\plugins\` altına otomatik oluşturur (kullanıcının mevcut düzenlemelerini ezmez).

---

## 5. Değiştirilen ve Eklenen Dosyalar

| Dosya | İşlem | Açıklama |
| :--- | :---: | :--- |
| [src/providers/fixtures.rs](file:///d:/Projects/dynamicisland/src/providers/fixtures.rs) | Yeni | ESPN 7 günlük fikstür çekici, takvim filtresi, logo önbelleği |
| [plugins/match-fixtures/manifest.json](file:///d:/Projects/dynamicisland/plugins/match-fixtures/manifest.json) | Yeni | `match-fixtures` eklenti manifest dosyası |
| [plugins/match-fixtures/main.rhai](file:///d:/Projects/dynamicisland/plugins/match-fixtures/main.rhai) | Yeni | Lig filtresi ve 3'lü dikey kaydırma mantığı |
| [src/providers/mod.rs](file:///d:/Projects/dynamicisland/src/providers/mod.rs) | Düzenlendi | `fixtures` modülünün dışa aktarılması |
| [src/plugins/mod.rs](file:///d:/Projects/dynamicisland/src/plugins/mod.rs) | Düzenlendi | `fixtures_status`/`fixtures_refresh` API'si + gömülü eklenti çıkarıcı |
| [src/plugins/ui.rs](file:///d:/Projects/dynamicisland/src/plugins/ui.rs) | Düzenlendi | `PluginNode::MatchCards`, `PluginMatchCard`, `PluginFilterChip` |
| [src/ui/island_view.rs](file:///d:/Projects/dynamicisland/src/ui/island_view.rs) | Düzenlendi | Alt alta maç kartları, gerçek takım logoları, Liquid Glass alfa düzeltmesi |
| [src/main.rs](file:///d:/Projects/dynamicisland/src/main.rs) | Düzenlendi | `FixturesHandle`, `WM_APP_FIXTURES_READY`, logo bitmap önbelleği, tekerlek kaydırma |
| [src/settings/window.rs](file:///d:/Projects/dynamicisland/src/settings/window.rs) | Düzenlendi | HSV renk seçici, şehir dropdown'ı, birleştirilmiş Eklentiler kartı |
| [src/config/theme.rs](file:///d:/Projects/dynamicisland/src/config/theme.rs) | Düzenlendi | Yüksek kontrastlı iOS Liquid Glass paleti |
| [src/config/mod.rs](file:///d:/Projects/dynamicisland/src/config/mod.rs) | Düzenlendi | Tarayıcı medya filtresi ayar alanları |
| [src/providers/media.rs](file:///d:/Projects/dynamicisland/src/providers/media.rs) | Düzenlendi | Çoklu SMTC oturum filtresi ve thumbnail hash stabilizasyonu |
| [src/ui/icons.rs](file:///d:/Projects/dynamicisland/src/ui/icons.rs) | Düzenlendi | Gerçek Discord ve WhatsApp vektör logoları |
| [locales/tr.json](file:///d:/Projects/dynamicisland/locales/tr.json) / [locales/en.json](file:///d:/Projects/dynamicisland/locales/en.json) | Düzenlendi | Yeni ayar metinleri (TR/EN) |

---

## 6. Doğrulama Sonuçları

> [!TIP]
> Tüm değişiklikler birim testleri ve release derlemesi ile doğrulandı.

- **Birim Testleri (`cargo test`):** **21 / 21 geçti** (`parse_espn_scoreboard_extracts_upcoming_and_live_matches`, `rhai_plugin_sandbox_and_render`, `liquid_glass_has_strong_text_surface_contrast`, `hsv_rgb_roundtrip`, `media_filter_blocks_twitter_and_short_browser_clips` dahil).
- **Release Derlemesi (`cargo build --release`):** Hatasız tamamlandı — [dynamic-island.exe](file:///d:/Projects/dynamicisland/target/release/dynamic-island.exe).
