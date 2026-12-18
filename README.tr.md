<a id="readme-top"></a>

[![Contributors][contributors-shield]][contributors-url]
[![Forks][forks-shield]][forks-url]
[![Stargazers][stars-shield]][stars-url]
[![Issues][issues-shield]][issues-url]
[![License][license-shield]][license-url]

<br />
<div align="center">
  <a href="https://github.com/akiciemir/notify">
    <img src="assets/logo.svg" alt="Logo" width="80" height="80">
  </a>

  <h3 align="center">Notify</h3>

  <p align="center">
    Windows 11 için aranabilir bildirim merkezi: betikleriniz ve araçlarınız bildirim gönderir, Notify saklar, süzer ve gösterir.
    <br />
    <a href="#kullanım"><strong>Belgeleri incele »</strong></a>
    <br />
    <br />
    <a href="https://github.com/akiciemir/notify/releases">İndir</a>
    &middot;
    <a href="https://github.com/akiciemir/notify/issues/new?labels=bug">Hata Bildir</a>
    &middot;
    <a href="https://github.com/akiciemir/notify/issues/new?labels=enhancement">Özellik İste</a>
    <br />
    <a href="README.md">English</a> | Türkçe
  </p>
</div>

<details>
  <summary>İçindekiler</summary>
  <ol>
    <li><a href="#proje-hakkında">Proje Hakkında</a><ul><li><a href="#kullanılanlar">Kullanılanlar</a></li></ul></li>
    <li><a href="#başlarken">Başlarken</a><ul><li><a href="#gereksinimler">Gereksinimler</a></li><li><a href="#kurulum">Kurulum</a></li></ul></li>
    <li><a href="#kullanım">Kullanım</a><ul><li><a href="#gönderme">Gönderme</a></li><li><a href="#pipe-protokolü">Pipe protokolü</a></li><li><a href="#yapılandırma">Yapılandırma</a></li><li><a href="#bilinen-sınırlar">Bilinen sınırlar</a></li></ul></li>
    <li><a href="#yol-haritası">Yol Haritası</a></li>
    <li><a href="#katkıda-bulunma">Katkıda Bulunma</a></li>
    <li><a href="#lisans">Lisans</a></li>
    <li><a href="#iletişim">İletişim</a></li>
    <li><a href="#teşekkürler">Teşekkürler</a></li>
  </ol>
</details>

<a id="proje-hakkında"></a>

## Proje Hakkında

Windows bildirimleri kaybolup gider, kendi betiklerinizden gelenler de diğerlerine karışır. Notify önemsediğiniz bildirimler için ayrı bir kanaldır:

- Herhangi bir betikten `notify send --title "Derleme başarısız"`, herhangi bir programdan named pipe üzerinden tek satır JSON.
- Her bildirim, açılır pencere çıksın ya da çıkmasın, tam metin aramalı yerel bir SQLite geçmişine yazılır.
- Kurallar neyin açılacağına, neyin yalnız saklanacağına (`silent`) ve neyin atılacağına karar verir; bir kaydı sabitleyebilir.
- Sessiz saatler (gece yarısını aşabilir), tepside elle sessiz anahtarı ve "1 saat sustur". İsterseniz `urgent` yine geçer.
- Kartlar ekran köşesinde odağı çalmadan çıkar; tam ekran oyun, video ya da sunumun üstüne hiç çıkmaz.
- `Win+Alt+N` merkezi açar: günlere göre gruplu, arama, süzgeçler, sabitle, sil, okundu işaretle.
- Her şey Notify çalışırken yeniden yüklenen tek bir `config.json`'da.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="kullanılanlar"></a>

### Kullanılanlar

* [![Rust][Rust-badge]][Rust-url]
* FTS5 ile [SQLite](https://sqlite.org), [rusqlite](https://github.com/rusqlite/rusqlite) üzerinden
* Merkez penceresi için [egui / eframe](https://github.com/emilk/egui)
* [tray-icon](https://github.com/tauri-apps/tray-icon)

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="başlarken"></a>

## Başlarken

<a id="gereksinimler"></a>

### Gereksinimler

* Windows 11 x64

<a id="kurulum"></a>

### Kurulum

```powershell
irm https://raw.githubusercontent.com/akiciemir/notify/main/install.ps1 | iex
```

Bu, `notify.exe`'yi `%LOCALAPPDATA%\notify` klasörüne koyar, oturum açılışında başlatır ve Başlat menüsüne ekler. `notify`'ı her terminalden çağırmak için bu klasörü `PATH`'e ekleyin.

Kaldırmak için:

```powershell
irm https://raw.githubusercontent.com/akiciemir/notify/main/uninstall.ps1 | iex
```

Bu, geçmişinizi ve config'inizi `%USERPROFILE%\.config\aea\.notify\` içinde bırakır. Onları da silmek için bu deponun bir kopyasından `uninstall.ps1 -Purge` çalıştırın.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="kullanım"></a>

## Kullanım

| Komut | Ne yapar |
|---|---|
| `notify` | Notify'ı başlatır (tepsi ikonu). Zaten çalışıyorsa merkezi açar. |
| `notify send --title …` | Bildirim gönderir; aşağıya bakın. |
| `notify open` | Merkezi açar (gerekirse önce Notify'ı başlatır). |
| `notify --quit` | Notify'ı kapatır. |
| `notify --version` | Sürümü yazar. |

`Win+Alt+N` ya da tepsi ikonuna sol tık merkezi açar. Tepsi menüsünde Aç, Sessiz, 1 saat sustur ve Çıkış var. İkondaki nokta okunmamış bildirim olduğunu gösterir.

Merkezde bir kayda tıklamak tam metnini açar (ve okundu yapar); sağ tık ile sabitler, siler, bağlantısını açar ya da okundu/okunmadı yaparsınız.

<a id="gönderme"></a>

### Gönderme

```text
notify send --title <metin> [--body <metin> | --body -] [--app <ad>]
            [--priority low|normal|high|urgent] [--url <url ya da yol>]
            [--icon <png ya da ico>] [--tag <etiket>]...
```

`--body -` gövdeyi standart girdiden okur. Çıkış kodları: `0` kaydedildi, `1` hatalı argüman, `2` Notify'a ulaşılamadı ya da başlatılamadı, `3` Notify reddetti (mesaj nedenini söyler).

Bir PowerShell betiği:

```powershell
$ok = Test-Connection backup-nas -Count 1 -Quiet
if (-not $ok) { notify send --title "NAS kapalı" --app backup --priority high }
```

Uzun bir komuttan sonra:

```powershell
cargo build --release; notify send --title "Derleme bitti" --body "çıkış $LASTEXITCODE" --app cargo
```

Çıktıyı gövdeye aktarmak:

```powershell
git log -5 --oneline | notify send --title "Son commit'ler" --body - --app git
```

GitHub Actions'ı sizin yerinize izleyen yerel bir betik:

```powershell
gh run watch; notify send --title "CI bitti" --url "https://github.com/OWNER/REPO/actions" --tag ci
```

Desklet widget'ları, Spaces ya da herhangi bir program da `notify send` çalıştırabilir ya da doğrudan pipe'a yazabilir.

<a id="pipe-protokolü"></a>

### Pipe protokolü

Pipe: `\\.\pipe\aea-notify-<kullanıcı SID'iniz>`. Yalnız sizin kullanıcınız bağlanabilir; uzak istemciler reddedilir. Tek satır JSON yazın, tek satır JSON okuyun:

```json
{"v":1,"op":"send","title":"Yedek tamam","body":"42 GB","app":"backup","priority":"normal","tags":["nas"],"url":"https://example.com"}
```

```json
{"ok":true,"id":123}
```

Diğer işlemler: `{"v":1,"op":"open"}`, `{"v":1,"op":"quit"}`, `{"v":1,"op":"ping"}`. Hata `{"ok":false,"error":"…"}` döner. Bir kuralla atılan bildirim `id`'siz `{"ok":true}` döner. `app` verilmezse bağlanan programın adı kullanılır. Satırlar en çok 64 KiB.

<a id="yapılandırma"></a>

### Yapılandırma

`%USERPROFILE%\.config\aea\.notify\config.json`. Her anahtar isteğe bağlı; Notify dosya değişince yeniden yükler. Dosya geçerli JSON değilse son geçerli config sürer ve Notify size haber verir; tek bir hatalı kural ya da sessiz aralık atlanır, diğerleri çalışır.

```json
{
  "hotkey": "win+alt+n",
  "popup": { "max_visible": 3, "timeout_ms": 6000, "corner": "bottom-right" },
  "quiet": {
    "allow_urgent": true,
    "schedule": [ { "days": ["mon","tue","wed","thu","fri"], "from": "23:00", "to": "08:00" } ]
  },
  "retention": { "days": 180, "max_entries": 50000 },
  "rules": [
    { "match": { "app": "ci", "title": "(?i)failed" }, "action": "popup", "pin": true },
    { "match": { "priority": "low" }, "action": "silent" }
  ],
  "theme": { "accent": "#7aa2f7" }
}
```

| Anahtar | Varsayılan | Anlamı |
|---|---|---|
| `hotkey` | `win+alt+n` | Merkezi açar. `win`, `alt`, `ctrl`, `shift` değiştiricileri ve tek tuş: `a`–`z`, `0`–`9` ya da `f1`–`f24`. Kaydedilemezse Notify söyler, tepsi yine çalışır. Değişiklik yeniden başlatınca geçerli olur. |
| `popup.max_visible` | `3` | Ekranda aynı anda kaç kart; fazlası sırasını bekler. |
| `popup.timeout_ms` | `6000` | Kartın ekranda kalma süresi. Fare kartın üstündeyken süre durur. `urgent` kartlar kapatılana kadar kalır. |
| `popup.corner` | `bottom-right` | Birincil ekranın `bottom-right`, `bottom-left`, `top-right` ya da `top-left` köşesi, görev çubuğunun üstünde. |
| `quiet.allow_urgent` | `true` | Sessiz saatte de `urgent` bildirimler açılır. |
| `quiet.schedule` | `[]` | Sessiz aralıklar. `days`: `mon` … `sun`. `from`/`to`: `HH:MM`. `23:00`–`08:00` gece yarısını aşar ve başladığı güne sayılır. Eşit saatler tüm gün demektir. |
| `retention.days` | `180` | Bundan eski kayıtlar silinir (sabitliler kalır). |
| `retention.max_entries` | `50000` | Bunu aşan en eski sabitsiz kayıtlar silinir. |
| `rules` | `[]` | Sırayla bakılır; ilk eşleşen karar verir. Eşleşen kural yoksa `low` `silent`, diğerleri `popup` olur. |
| `rules[].match.app` | – | Uygulama adı, `*` ve `?` jokerleri, büyük/küçük harf duyarsız. |
| `rules[].match.title`, `.body` | – | Düzenli ifadeler (büyük/küçük harf duyarsız için `(?i)`). |
| `rules[].match.priority` | – | `low`, `normal`, `high` ya da `urgent`. |
| `rules[].match.source` | – | `cli` (`notify send`) ya da `pipe` (diğer programlar). |
| `rules[].match.tag` | – | Bildirimde bu etiket varsa eşleşir. |
| `rules[].action` | – | `popup`, `silent` (yalnız geçmişte saklanır) ya da `drop` (hiç saklanmaz). |
| `rules[].pin` | `false` | Kaydı sabitler: en üstte durur, saklama süresiyle silinmez. |
| `theme.accent` | `#7aa2f7` | Kartların ve merkezin vurgu rengi. |

Notify aynı klasöre `notify.log` ve `notify.db` yazar.

<a id="bilinen-sınırlar"></a>

### Bilinen sınırlar

- Notify henüz diğer Windows uygulamalarının bildirimlerini okumuyor; bu v0.2 için planlı.
- Windows "Rahatsız etme" ayarını değiştirmez; bunun resmi bir API'si yok.
- `--url`'deki yerel yol yalnız Explorer'da gösterilir, asla çalıştırılmaz.
- Başlık 256 karakterde, gövde 8 KiB'da, etiketler 16'da kesilir; kayıt kesildi olarak işaretlenir.
- Ses yok.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="yol-haritası"></a>

## Yol Haritası

- [x] Komut satırı ve pipe ile gönderme, aramalı geçmiş, kurallar, sessiz saatler, açılır kartlar, merkez
- [ ] Diğer Windows uygulamalarının bildirimlerini okuma (v0.2)

Önerilen özelliklerin (ve bilinen sorunların) tam listesi için [açık issue'lara](https://github.com/akiciemir/notify/issues) bakın.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="katkıda-bulunma"></a>

## Katkıda Bulunma

Katkılar memnuniyetle karşılanır. Bkz. [CONTRIBUTING.md](CONTRIBUTING.md).

1. Projeyi fork'layın
2. Özellik dalınızı oluşturun (`git checkout -b feature/AmazingFeature`)
3. Değişikliklerinizi commit'leyin (`git commit -m 'feat: add AmazingFeature'`)
4. Dalı push'layın (`git push origin feature/AmazingFeature`)
5. Bir Pull Request açın

### En çok katkı verenler:

<a href="https://github.com/akiciemir/notify/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=akiciemir/notify" alt="contrib.rocks image" />
</a>

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="lisans"></a>

## Lisans

GPL-3.0 Lisansı ile dağıtılır. Ayrıntılar için [`LICENSE.md`](LICENSE.md) dosyasına bakın.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="iletişim"></a>

## İletişim

Emir Akıcı - [akici.is-a.dev](https://akici.is-a.dev) - [@akiciemir](https://github.com/akiciemir)

Proje Bağlantısı: [https://github.com/akiciemir/notify](https://github.com/akiciemir/notify)

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="teşekkürler"></a>

## Teşekkürler

* [SQLite FTS5](https://sqlite.org/fts5.html)
* [egui](https://github.com/emilk/egui)
* [Best-README-Template](https://github.com/othneildrew/Best-README-Template)
* [Img Shields](https://shields.io)

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

[contributors-shield]: https://img.shields.io/github/contributors/akiciemir/notify.svg?style=for-the-badge
[contributors-url]: https://github.com/akiciemir/notify/graphs/contributors
[forks-shield]: https://img.shields.io/github/forks/akiciemir/notify.svg?style=for-the-badge
[forks-url]: https://github.com/akiciemir/notify/network/members
[stars-shield]: https://img.shields.io/github/stars/akiciemir/notify.svg?style=for-the-badge
[stars-url]: https://github.com/akiciemir/notify/stargazers
[issues-shield]: https://img.shields.io/github/issues/akiciemir/notify.svg?style=for-the-badge
[issues-url]: https://github.com/akiciemir/notify/issues
[license-shield]: https://img.shields.io/github/license/akiciemir/notify.svg?style=for-the-badge
[license-url]: https://github.com/akiciemir/notify/blob/main/LICENSE.md
[Rust-badge]: https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white
[Rust-url]: https://www.rust-lang.org/
