# Önizlemeler

Bir önizleme, tek bir oluşturulabilir işlevi, verdiğiniz boyut, tema, yazı ölçeği ve yerel ayarla, bütün uygulamayı çalıştırmadan tek başına gösterir. Rust'ta `#[preview]` ve Kotlin yazımında `@Preview`, Compose'un `@Preview`'üdür:

```kotlin
@Preview(name = "Dark", uiMode = Configuration.UI_MODE_NIGHT_YES, showBackground = true)
@Preview(widthDp = 200, fontScale = 1.5f, locale = "tr")
@Kompozable
fun CounterPreview() {
    Counter()
}
```

```rust
#[preview(name = "Dark", ui_mode = Configuration::UI_MODE_NIGHT_YES, show_background = true)]
#[preview(width_dp = 200, font_scale = 1.5, locale = "tr")]
#[kompozable]
fn CounterPreview() {
    Counter();
}
```

Önizleme, hiçbir şey almayan (ya da yalnızca varsayılanı olan parametreler alan, değerlerini bir sağlayıcının verdiği bir parametre dışında: aşağıda) ve genel olmayan oluşturulabilir bir işlevdir. Kotlin'de başka bir işlevin üstündeki `@Preview`, Kotlin derleyicisinin yaptığı gibi yok sayılır; Rust'ta bir hatadır.

## Bir sağlayıcının değerleri

Compose'un `@PreviewParameter`'ı: bir önizlemenin bir parametresi değerlerini bir `PreviewParameterProvider`'dan alır ve her değer ayrı bir önizlemedir.

```kotlin
class UserProvider : PreviewParameterProvider<User> {
    override val values = listOf(User("Ada"), User("Linus"), User("Grace"))
    override fun getDisplayName(index: Int): String? = if (index == 0) "First" else null
}

@Preview
@Kompozable
fun UserPreview(@PreviewParameter(UserProvider::class, limit = 2) user: User) {
    UserCard(user)
}
```

```rust
#[derive(Default)]
struct UserProvider;

impl PreviewParameterProvider<User> for UserProvider {
    fn values(&self) -> Vec<User> {
        vec![User::new("Ada"), User::new("Linus"), User::new("Grace")]
    }

    fn get_display_name(&self, index: i32) -> Option<String> {
        (index == 0).then(|| "First".to_string())
    }
}

#[preview]
#[kompozable]
fn UserPreview(#[preview_parameter(UserProvider, limit = 2)] user: User) {
    UserCard(user);
}
```

- Sağlayıcı, Compose'un yaptığı gibi bağımsız değişkensiz yapılır: Rust'ta `Default` ile (başka türlü yapılan biri için `constructor = ifade`), Kotlin'de kurucusuyla (bir `object` olduğu gibi). `values` KompozR'de bir `List`'tir (Kotlin'inki bir `Sequence`).
- `limit` yalnızca ilk değerleri gösterir. Hiç değeri olmayan bir sağlayıcı hiç önizleme vermez.
- Her değerin önizlemesi Android Studio'nun adlandırdığı gibi adlandırılır: önizlemenin adı ve parantez içinde sağlayıcının `getDisplayName(index)`'i (`UserPreview (First)`), o yoksa parametrenin adı ve sıra numarası (`UserPreview (user 1)`, basamakları son sıra numarasınınki kadar). Kimliği, önizlemeninki ve sıra numarasıdır: `modül::UserPreview[1]`, bir işlevin ikinci önizlemesi için `modül::UserPreview#1[0]`; PNG'si `modül.UserPreview.0.1.png`.
- Yalnızca bir parametrede olabilir; işlevin öteki parametrelerinin varsayılanı olmalıdır. Bir işlevin her önizlemesi (tekrarlanan `@Preview`, bir çoklu önizleme) her değer için gösterilir.

## Parametreler

| Rust | Kotlin | |
| --- | --- | --- |
| `name` | `name` | Adı (gösterildiği yerde "İşlev - ad"). |
| `group` | `group` | Bir grup adı. |
| `width_dp`, `height_dp` | `widthDp`, `heightDp` | Boyutu; verilmezse içeriğinin kendi boyutu, cihazın ekranına kadar. |
| `show_background` | `showBackground` | Bir arka planın üstünde çizilir: beyaz ya da `background_color`. Verilmezse hiçbir şeyin üstünde (PNG'de saydam). |
| `background_color` | `backgroundColor` | ARGB, Kotlin'in `Long`'u: `0xFF202020`. |
| `ui_mode` | `uiMode` | Android'in `Configuration.UI_MODE_*` bitleri: `UI_MODE_NIGHT_YES` koyu temayı (`is_system_in_dark_theme`), `UI_MODE_NIGHT_NO` açık temayı gösterir. |
| `font_scale` | `fontScale` | Yazı boyutu (`LocalDensity`'nin yazı ölçeği). |
| `locale` | `locale` | Bir BCP 47 etiketi (`"tr-TR"`) ya da Android'in biçimi (`"fr-rCA"`, `"b+sr+Latn"`): yapılandırmanın yerel ayarları, KompozR'ın metinleri, yerleşim yönü, kaynakların dili. |
| `device` | `device` | `Devices.PIXEL_5`, `Devices.TABLET`, bir `"id:…"` ya da bir `"spec:width=…dp,height=…dp,dpi=…"` (`parent=` ve `orientation=` ile): ekranın boyutu ve yoğunluğu. |
| `show_system_ui` | `showSystemUi` | Cihazın bütün ekranı (KompozR durum çubuğu çizmez). |
| `wallpaper` | `wallpaper` | `Wallpapers.*`: Compose'un örnek duvar kâğıtlarının dinamik renk düzeni. |
| `api_level` | `apiLevel` | Onu okuyan kod için tutulur; Android dışında API düzeyi yoktur. |

`@Preview` yinelenebilir. Compose'un çoklu önizleme açıklamaları da vardır: `#[preview_light_dark]` / `@PreviewLightDark`, `#[preview_font_scale]` / `@PreviewFontScale`, `#[preview_screen_sizes]` / `@PreviewScreenSizes`, `#[preview_dynamic_colors]` / `@PreviewDynamicColors`. Kotlin yazımında bağımsız değişkenler sabit olmalıdır: değişmezler, `Configuration.UI_MODE_*` (`or` ile birleştirilmiş), `Devices.*`, `Wallpapers.*`.

Önizlemeler `preview` kütüphanesinindir: `kompoz` paketinin `preview` özelliği (`kompoz add preview`). Rust: `#[preview]` `kompoz::preview`'dan (ayrıca `kompoz::prelude`'de) ya da `kompoz` paketini kullanmadığınız yerde `kompoz-preview` paketinden gelir. `#[kompozable]`'dan önce ya da sonra yazılabilir.

## Görmek

**Bir pencerede.** Her KompozR programı, `KOMPOZ_PREVIEW` bir önizlemeyi adlandırdığında uygulamanın yerine onu gösterir: işlevinin adıyla, `name`'iyle, "İşlev - ad" ile ya da kimliğiyle (`modül::İşlev`, bir işlevin ikinci önizlemesi için `modül::İşlev#1`, bir sağlayıcının üçüncü değeri için `modül::İşlev[2]`; birkaç önizlemeyi adlandıran bir ad ilkini gösterir):

```bash
KOMPOZ_PREVIEW=CounterPreview cargo run -p counter
kompoz preview                             # uygulamanın klasöründe: listeler; birini açmak için numarasını yazın
kompoz preview list
kompoz preview "CounterPreview - Dark"
kompoz preview render out/ --file src/counter.rs
kompoz preview -p counter                  # bulunduğunuz çalışma alanının bir paketi (ya da --manifest-path <Cargo.toml>)
```

`KOMPOZ_PREVIEW_LIST=1` programın önizlemelerini listeler; `KOMPOZ_PREVIEW_RENDER=<dizin>` onları ekransız olarak PNG'lere çizer (`KOMPOZ_PREVIEW_FILE`'ınkileri, ya da `KOMPOZ_PREVIEW`'un adlandırdığını, ya da hepsini), bir dizinle (`previews.tsv`) birlikte, ve biter. Bir PNG önizlemenin kendi boyutundadır (içeriğininki, ona göre kesilmiş, ya da istediği boyut), cihazının yoğunluğunda (cihaz yoksa bir telefonun 420 dpi'si; yerine `KOMPOZ_PREVIEW_SCALE`).

**Düzenleyicide.** kompoz-lsp bir kaynağın önizlemelerini her kaydettiğinizde paketinizin programıyla çizer: onu derler (`cargo build -p <paket> --bins`, sizin hedef dizininizde; yani derleme zaten elinizde olandır) ve `KOMPOZ_PREVIEW_RENDER` ile `target/kompoz-previews/` içine çalıştırır. Bir paketin önizlemelerini çizmek için bir programı olmalıdır; bir kitaplığın önizlemelerini onu kullanan bir program çizer.

- **VS Code**: *KompozR: Show Previews* (düzenleyicinin başlık çubuğundaki düğme) bölmeyi düzenleyicinin yanında açar. Düzenleyiciyi dosyadan dosyaya izler; bir önizlemenin adı sizi satırına götürür; *Refresh* onları yeniden çizer. `kompozr.previews.onSave` kayıtta çizmeyi kapatır.
- **RustRover ve CLion**: *KompozR Previews* araç penceresi (Tools, Show KompozR Previews), aynısı.
- **Kate**: `kompoz-lsp --kate` bir dış araç ekler, *KompozR Preview* (Tools, External Tools, KompozR): belgenin önizlemelerini çizer ve imlecin içinde olduğunu resim görüntüleyicinizde açar. Komut satırında: `kompoz-lsp --preview src/counter.rs --line 42`.

Önizlemeler çizilirken sonuncular yerinde kalır; bir derlemenin hataları ya da bir önizlemenin neden çizilemediği onların yerinde gösterilir.

## Nasıl bulunurlar

`#[preview]`, programın bağlayıcının bağladığı her paketten topladığı bir bölümüne küçük bir kayıt koyar: Linux ve Android'de `kompoz_previews` (ELF, `__start_` ile `__stop_` arasında okunur), macOS'ta `__DATA,__kompozprev`, Windows'ta `.kpzprev$a` ile `.kpzprev$z` arasındaki `.kpzprev$m`. `main`'den önce hiçbir şey çalışmaz ve hiçbir şey elle kaydedilmez. Böyle bölümleri olmayan web'de her kayıt modülden dışa aktarılır ve sayfa onları listeler. Programın kullanmadığı bir paket bağlanmaz; onun önizlemeleri de orada olmaz.
