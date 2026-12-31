# Türlü JSON: `#[derive(Serializable)]`

kotlinx.serialization'ın `@Serializable` sınıfları ve `Json` biçimi, `kompoz-json` kütüphanesinin (`json` özelliği)
sunduğu gibi: uygulamanın kendi türü JSON olarak yazılır ve geri okunur, `Json.encode_to_string(&değer)` ve
`Json.decode_from_string::<T>(metin)`, `Json { … }` gibi yapılandırılarak. Serde'den geçen bir uygulamanın kullandığı
biçimler için metni bayt bayt serde_json'ın yazdığıdır; böylece uygulama, hâlâ serde kullanan sürümleriyle konuşur.
Bunun üzerine kurulduğu öğeleri rehberin "JSON" kısmı gösterir. In English:
[json-serialization.md](../en/json-serialization.md).

```rust
use kompoz::prelude::*;

#[derive(Serializable, Debug, Clone, PartialEq)]
struct FileMeta {
    path: String,
    size: u64,
}

#[derive(Serializable, Debug, Clone, PartialEq)]
#[serial_names("snake_case")]
enum Message {
    Hello { name: String },
    FileOffer { transfer_id: String, files: Vec<FileMeta> },
    Clipboard {
        text: String,
        #[default_value]
        #[encode_default(never)]
        sensitive: bool,
    },
    Ack,
    #[default_deserializer]
    Unknown,
}

let json = Json::new(|j| {
    j.encode_defaults = true;
    j.ignore_unknown_keys = true;
});
let text = json.encode_to_string(&Message::Ack); // {"type":"ack"}
let back: Message = json.decode_from_string(&text);
let unknown: Message = json.decode_from_string(r#"{"type":"sms.send","to":"x"}"#); // Message::Unknown
```

## API

- `Json.encode_to_string(&değer)`, `encode_to_json_element(&değer)` (kotlinx'in `encodeToString(value)`,
  `encodeToJsonElement`'i): bir panik kotlinx'in `SerializationException`'ıdır; `try_encode_to_string` ve
  `try_encode_to_json_element` bir `JsonEncodingException` verir.
- `Json.decode_from_string::<T>(metin)`, `decode_from_json_element::<T>(&öğe)` (`decodeFromString<T>`,
  `decodeFromJsonElement<T>`); `try_…` olanlar bir `JsonDecodingException` verir.
- Bir öğenin kendi serileştiricisi, kotlinx'in `encodeToString(JsonElement.serializer(), e)`'si,
  `encode_to_string_with(JsonElement::serializer(), &e)`'dir (ve `decode_from_string_with`, `try_…_with`); bir öğe de
  `Serializable`'dır, `encode_to_string(&e)` onu aynı yazar.
- `Json::Default` (`Json` değeri), `Json::new(|j| …)` (`Json { … }`), `Json::with_base(&kaynak, |j| …)`
  (`Json(from) { … }`), `json.configuration()` (`JsonConfiguration`).
- `Serializable` (türetmenin uyguladığı özellik; kotlinx'in üretilen serileştiricisi), `JsonEncoder` ve `JsonDecoder`
  (bir serileştiriciye verilen: biçim, `encode`, `decode`, `decode_member`, `decode_item`, `error`, `path`),
  `SerializationException`. Başka biçimde yazılan bir tür `Serializable`'ı elle uygular (kotlinx'in kendi
  `KSerializer`'ı): `serialize` öğesini verir, `deserialize` onu bir öğeden okur.

## Bir tür neye yazılır

| Rust | kotlinx | JSON |
|---|---|---|
| adlı alanları olan yapı | sınıf | özelliklerinin bildirim sırasıyla bir nesnesi |
| tek alanlı yapı `Id(String)` | değer sınıfı | alanının değeri |
| birim yapı | object | `{}` |
| yalnız birim değişkenli enum | enum sınıfı | girdinin seri adı, bir dize |
| başka her enum, ya da `#[sealed]` | mühürlü sınıf | bir nesne: değişkenin seri adını tutan sınıf ayırıcısı (`"type"`), ardından özellikleri; `V(Inner)` değişkeninde `Inner`'ın özellikleri |
| `i8`…`i64`, `u8`…`u64`, `isize`, `usize` | `Byte`…`Long`, `UByte`…`ULong` | bir tam sayı |
| `f64`, `f32` | `Double`, `Float` | aynı geri okunan en kısa basamaklar, serde_json'ın dizdiği gibi (aşağıya bakın) |
| `bool`, `char`, `String` | `Boolean`, `Char`, `String` | `true`/`false`, tek karakterli bir dize, bir dize |
| `Option<T>` | `T?` | `null` ya da değer |
| `Vec`, `VecDeque`, `[T; N]`, `HashSet`, `BTreeSet` | `List`, `Set` | bir dizi |
| `HashMap<K, V>`, `BTreeMap<K, V>` | `Map<K, V>` | bir nesne; bir anahtar bir ilkelin metnidir (`2` → `"2"`), bir enum girdisinin adı |
| `Box`, `Rc`, `Arc` | — | değer |
| `JsonElement`, `JsonObject`, `JsonArray`, `JsonPrimitive` | aynısı | olduğu gibi |
| `PathBuf`, `IpAddr`, `SocketAddr`, … | — | metni (`"10.0.0.2:47321"`), serde'nin yazdığı gibi |

Bir değişkenin varsayılan seri adı Rust adıdır (kotlinx'inki sınıfın tam adıdır); bir alanınki Rust adı.

## Nitelikler

kotlinx'in açıklamaları:

| Nitelik | kotlinx | Nerede | Ne yapar |
|---|---|---|---|
| `#[serial_name("…")]` | `@SerialName` | alan, değişken, tür | seri adı: bir alanın anahtarı, bir değişkenin ayırıcı değeri ya da girdi adı, hatalarda türün adı |
| `#[json_names("a", "b")]` | `@JsonNames` | alan, girdi | okunduğu başka adlar (biçimin `useAlternativeNames`'i açıkken) |
| `#[transient]` | `@Transient` | alan | ne yazılır ne okunur: varsayılan değeri |
| `#[default_value]`, `#[default_value(ifade)]` | `val x: T = ifade` | alan | varsayılan değeri (yalın: `Default::default()`): eksik bir özelliğin okunduğu değer; ona eşit bir değer, biçimin `encodeDefaults`'u açık değilse yazılmaz |
| `#[default_value]` | — | yapı | her alanın varsayılanı `Self::default()`'unkidir |
| `#[encode_default]`, `#[encode_default(always)]`, `#[encode_default(never)]` | `@EncodeDefault(Mode)` | varsayılanı olan alan | `encodeDefaults` ne derse desin yazılır / varsayılanken hiç yazılmaz |
| `#[json_class_discriminator("…")]` | `@JsonClassDiscriminator` | mühürlü enum | ayırıcısının anahtarı |
| `#[json_ignore_unknown_keys]` | `@JsonIgnoreUnknownKeys` | tür | bilinmeyen anahtarları atlanır |

KompozR'ın kendi nitelikleri, kotlinx'te bunların yerine bir modül ayarı ya da bir strateji olan yerlerde:

| Nitelik | Neyin yerine | Ne yapar |
|---|---|---|
| bir türde `#[serial_names("snake_case")]` | her birinde `@SerialName`, `JsonNamingStrategy` | değişkenlerin (bir enum'un) ya da alanların (bir yapının) seri adları Rust adlarından yapılır: `lowercase`, `UPPERCASE`, `PascalCase`, `camelCase`, `snake_case`, `SCREAMING_SNAKE_CASE`, `kebab-case`, `SCREAMING-KEBAB-CASE` (serde'nin kuralları); `#[serial_name]` onu geçersiz kılar |
| bir değişkende `#[default_deserializer]` | bir modülün `polymorphicDefaultDeserializer`'ı | bilinmeyen bir alt sınıfın, eksik bir ayırıcının ya da bilinmeyen bir girdinin okunduğu değişken; bilinmeyen anahtarları atlanır |
| yalnız birim değişkenli bir enum'da `#[sealed]` | — | bir enum sınıfı değil, nesnelerden bir mühürlü sınıf (`{"type":"ack"}`) |
| bir türde `#[kotlin_floats]` | — | değerinin kayan noktalı sayıları Kotlin'in yazdığı gibi yazılır (`1.0E16`, `1.0E-5`), JVM'deki kotlinx'in yaptığı gibi: Kotlin sözdiziminin sınıflarında olan |

Varsayılan değeri olan bir alan `PartialEq`'dur (kotlinx'in üretilen kodu gibi varsayılanıyla karşılaştırılır); bir
genel parametre `Serializable` ile sınırlanır.

## Yapılandırma

`Json::new(|j| …)` kotlinx'in `JsonBuilder` özelliklerini kurar: `pretty_print`, `pretty_print_indent` (dört
boşluk), `allow_special_floating_point_values`, `encode_defaults` (false), `explicit_nulls` (true: bir null yazılır;
false: bırakılır, eksik bir null olabilir özellik de null okunur), `ignore_unknown_keys` (false), `class_discriminator`
(`"type"`), `coerce_input_values` (varsayılanı olan bir özellik, girdide null olamayan bir tür için null ya da
enum'unda olmayan bir girdi olduğunda varsayılanı okunur), `use_alternative_names` (true),
`decode_enums_case_insensitive`.

## Serde'den

Serde'nin her niteliği burada nedir, aynı metin için:

| serde | KompozR |
|---|---|
| `#[derive(Serialize, Deserialize)]` | `#[derive(Serializable)]` (iki yön) |
| `#[serde(rename = "x")]` | `#[serial_name("x")]` |
| `#[serde(rename_all = "snake_case")]` | `#[serial_names("snake_case")]` |
| `#[serde(alias = "x")]` | `#[json_names("x")]` |
| veri taşıyan bir enum'da `#[serde(tag = "type")]` | hiçbir şey: mühürlü bir enum'un ayırıcısı biçimin `"type"`'ıdır |
| `#[serde(tag = "event")]` | `#[json_class_discriminator("event")]` |
| yalnız birim değişkenli bir enum'da `#[serde(tag = "type")]` | `#[sealed]` |
| etiketsiz birim değişkenli bir enum | aynısı: bir enum sınıfı, girdinin adı |
| `#[serde(other)]` | `#[default_deserializer]` |
| bir alanda `#[serde(default)]` | `#[default_value]` ve `encode_defaults = true` bir biçim (serde onu her zaman yazar) |
| `#[serde(default = "one")]` | `#[default_value(one())]` |
| bir yapıda `#[serde(default)]` | yapıda `#[default_value]` |
| `#[serde(default, skip_serializing_if = "String::is_empty")]`, `"std::ops::Not::not"`, `"Option::is_none"`, `"Vec::is_empty"` | `#[default_value]` ve `#[encode_default(never)]`: varsayılanıyken (boş dize, `false`, `None`, boş liste) yazılmaz |
| `#[serde(skip)]` | `#[transient]` |
| `#[serde(deny_unknown_fields)]` | `ignore_unknown_keys`'siz bir biçim (kotlinx'in varsayılanı) |
| serde'nin bilinmeyen anahtarları atlaması | `ignore_unknown_keys = true` |
| eksik `Option<T>`'nin `None` okunması | alanda `#[default_value]` (kotlinx'in `= null`'u); ya da yazarken `null`'ları da bırakan `explicit_nulls = false` bir biçim |
| `serde_json::Value` | `JsonElement` |
| `serde_json::to_string` / `to_vec` | `json.encode_to_string(&v)` (`.into_bytes()`) |
| `serde_json::to_string_pretty` | `pretty_print = true` ve `pretty_print_indent = "  "` bir biçim |
| `serde_json::from_str` / `from_slice` | `json.try_decode_from_string::<T>(metin)` (önce `std::str::from_utf8`) |

Bir uygulamanın serde metni için biçimi böylece `Json::new(|j| { j.encode_defaults = true; j.ignore_unknown_keys =
true; })`'dir.

## Metin, serde_json'ınkinin yanında

`crates/libs/kompoz-json/tests/wire_compat.rs` takımı her biçimi ikisiyle de yazıp baytları karşılaştırır ve her
birinin metnini öbürüyle okur. Ayrıldıkları yerler:

- **Kayan noktalı sayılar**: aynı geri okunan en kısa basamaklarla, serde_json'ın dizdiği gibi yazılır: ilk basamağın
  üssü −5…15 içindeyken (`f32` için −6…12) düz — `1.0`, `0.1`, `123456.0`, `0.00001` —, değilse `1e+16`, `1.5e-7`;
  eşit uzaklıktaki iki aday arasında çift olan seçilir. Bu, serde_json'ın 1.0.15x'ten beri biçimleyicisidir (zmij);
  ondan önce (ryu) pozitif bir üsste `+` yoktu (`1e16`): aynı sayı, ikisince aynı okunur. Bir `Double`'dan yapılan
  bir öğe (`JsonPrimitive(1e16)`) Kotlin'in yazdığı gibi yazılır, `1.0E16`.
- **`NaN` ve sonsuzlar**: serde_json `null` yazar; kotlinx onları reddeder (`SerializationException`),
  `allow_special_floating_point_values` açık değilse (o zaman `NaN`, `Infinity`).
- **Bir `HashMap`**: girdileri kendi sırasıyla, ikisinde de (her çalışmada başka bir sıra): her seferinde aynı metin
  için bir `BTreeMap` kullanın.
- **Dizeler**: aynı kaçışlarla (`\"`, `\\`, `\b`, `\f`, `\n`, `\r`, `\t`, öbür denetim karakterleri `\u00xx`, gerisi
  olduğu gibi).
- **Okuma**: her zaman katı RFC 8259 (serde_json de öyle). Bir tam sayı türü için bir sayı, onu tam sayı bırakan bir
  üs taşıyabilir (`1e2`, kotlinx'in okuması); serde_json bunu reddeder. Bir dize sayı, bir sayı da dize olarak
  okunmaz.

## Hatalar

Türünün okuduğu olmayan bir metin, değerin yerinde bir `JsonDecodingException`'dır: bayt konumu, satırı ve sütunu,
yolu (`$.files[2].size`), nedeni (kotlinx'in sözleriyle: "Field 'nonce' is required for type with serial name
'PairNonce', but it was missing", "Encountered an unknown key 'x'", "Serializer for subclass 'square' is not found in
the polymorphic scope of 'Shape'", "Color does not contain element with name 'pink'"). Eksik bir özellik nesnesinin
yerinde, bilinmeyen bir anahtar değerinin yerinde gösterilir. Bir öğeden okunanın metinde yeri yoktur (satırı 0).

## Burada olmayanlar

- `SerializersModule`: bağlamsal serileştiriciler, açık çok biçimlilik (`polymorphic(Base::class) { subclass(…) }`):
  çok biçimlilik mühürlü bir enum'dur; varsayılan bir serileştiricinin yerine bir değişken `#[default_deserializer]`
  olur.
- `useArrayPolymorphism`, `classDiscriminatorMode`, `isLenient`, `allowComments`, `allowTrailingComma`,
  `allowStructuredMapKeys`, `namingStrategy` (yerine türün `#[serial_names]`'i), `JsonTransformingSerializer`,
  `JsonContentPolymorphicSerializer`, akışların `encodeToStream` / `decodeFromStream`'i.
- Başka biçimler (CBOR, ProtoBuf, Properties): bir `Serializable` tür JSON'ındır.
- Demetler ve birden çok alanlı demet yapıları.
- Kotlin sözdiziminin `@Serializable` sınıflarından (kotlinx'in yazdığı gibi yazılırlar: kılavuzun 14. bölümü)
  [bilinen sınırların](../../limits.tr.md#json) adını verdikleri.
